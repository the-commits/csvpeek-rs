use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use csv::StringRecord;

/// Records are produced lazily, one at a time, so memory does not grow with input size.
pub type RecordIter = Box<dyn Iterator<Item = Result<StringRecord>>>;

/// A CSV input: its header row plus a lazy stream of its data records.
pub struct Source {
    pub headers: Vec<String>,
    pub records: RecordIter,
}

/// Where the loader reports progress (`info`) and problems (`warn`).
pub struct Reporter<'a> {
    pub info: &'a mut dyn Write,
    pub warn: &'a mut dyn Write,
    pub quiet: bool,
}

impl Reporter<'_> {
    fn info(&mut self, msg: std::fmt::Arguments) -> io::Result<()> {
        if self.quiet {
            return Ok(());
        }
        self.info.write_fmt(msg)?;
        self.info.write_all(b"\n")
    }

    fn warn(&mut self, msg: std::fmt::Arguments) -> io::Result<()> {
        if self.quiet {
            return Ok(());
        }
        self.warn.write_fmt(msg)?;
        self.warn.write_all(b"\n")
    }
}

/// Every input is read through one boxed reader type, so each function below has a
/// single compiled form whatever the input (file, stdin or a test buffer).
pub type Input = Box<dyn Read>;

fn csv_reader(source: Input) -> csv::Reader<Input> {
    csv::Reader::from_reader(source)
}

fn read_headers(reader: &mut csv::Reader<Input>) -> Result<Vec<String>> {
    Ok(reader.headers()?.iter().map(String::from).collect())
}

/// Builds a streaming source from any reader. Fails if there is no header row.
pub fn source_from_reader(input: Input) -> Result<Source> {
    let mut reader = csv_reader(input);
    let headers = read_headers(&mut reader)?;
    if headers.is_empty() {
        anyhow::bail!("CSV data is missing headers or is empty.");
    }
    let records = reader
        .into_records()
        .map(|r| r.map_err(anyhow::Error::from));
    Ok(Source {
        headers,
        records: Box::new(records),
    })
}

fn open(path: &Path) -> Result<fs::File> {
    fs::File::open(path).with_context(|| format!("Could not open '{}'", path.display()))
}

pub fn open_file(path: &Path) -> Result<Source> {
    source_from_reader(Box::new(open(path)?))
}

/// Reads only the header row of a file.
pub fn file_headers(path: &Path) -> Result<Vec<String>> {
    read_headers(&mut csv_reader(Box::new(open(path)?)))
}

/// Lists the CSV files of a directory in sorted order.
pub fn list_csv_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("Could not read directory '{}'", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "csv"))
        .collect();
    paths.sort();
    Ok(paths)
}

/// Streams the data records of the given files one file after another.
pub fn chain_records(paths: Vec<PathBuf>) -> RecordIter {
    Box::new(paths.into_iter().flat_map(|path| -> RecordIter {
        match open(&path) {
            Ok(file) => {
                let context = path.display().to_string();
                Box::new(csv_reader(Box::new(file)).into_records().map(move |r| {
                    r.with_context(|| format!("Could not parse a record in '{context}'"))
                }))
            }
            Err(e) => Box::new(std::iter::once(Err(e))),
        }
    }))
}

/// Opens every CSV file in a directory as one source. Only header rows are read
/// up front; records of files whose headers match the main headers are streamed.
pub fn open_directory(
    dir: &Path,
    main_header_file: Option<&str>,
    report: &mut Reporter,
) -> Result<Source> {
    let files = list_csv_files(dir)?;
    if files.is_empty() {
        anyhow::bail!("No CSV files found in directory '{}'.", dir.display());
    }
    let scanned: Vec<(PathBuf, Result<Vec<String>>)> = files
        .into_iter()
        .map(|path| {
            let headers = file_headers(&path);
            (path, headers)
        })
        .collect();

    let main_headers = match main_header_file {
        Some(name) => main_headers_from_named(dir, name, &scanned, report)?,
        None => main_headers_from_first(dir, &scanned, report)?,
    };

    let mut matching = Vec::new();
    for (path, headers) in scanned {
        report.info(format_args!("Processing file for data: {}", path.display()))?;
        match headers {
            Ok(h) if h == main_headers => matching.push(path),
            Ok(_) => report.warn(format_args!(
                "Warning: Headers in file '{}' do not match main headers. Skipping records from this file.",
                path.display()
            ))?,
            Err(e) => report.warn(format_args!(
                "Warning: Could not read or parse CSV file '{}' for records: {}. Skipping.",
                path.display(),
                e
            ))?,
        }
    }

    Ok(Source {
        headers: main_headers,
        records: chain_records(matching),
    })
}

fn main_headers_from_named(
    dir: &Path,
    name: &str,
    scanned: &[(PathBuf, Result<Vec<String>>)],
    report: &mut Reporter,
) -> Result<Vec<String>> {
    let wanted = dir.join(name);
    let Some((path, headers)) = scanned.iter().find(|(p, _)| *p == wanted) else {
        anyhow::bail!(
            "Specified main header file '{}' not found or is not a .csv file in directory '{}'.",
            name,
            dir.display()
        );
    };
    report.info(format_args!(
        "Attempting to set main headers from specified file: {}",
        path.display()
    ))?;
    match headers {
        Ok(h) if !h.is_empty() => Ok(h.clone()),
        Ok(_) => anyhow::bail!(
            "Specified main header file '{}' is empty or has no headers.",
            path.display()
        ),
        Err(e) => anyhow::bail!(
            "Failed to load headers from specified main header file '{}': {}",
            path.display(),
            e
        ),
    }
}

fn main_headers_from_first(
    dir: &Path,
    scanned: &[(PathBuf, Result<Vec<String>>)],
    report: &mut Reporter,
) -> Result<Vec<String>> {
    for (path, headers) in scanned {
        report.info(format_args!(
            "Attempting to determine main headers from: {}",
            path.display()
        ))?;
        match headers {
            Ok(h) if !h.is_empty() => return Ok(h.clone()),
            Ok(_) => report.warn(format_args!(
                "Warning: File '{}' has no headers. Trying next file for main headers.",
                path.display()
            ))?,
            Err(e) => report.warn(format_args!(
                "Warning: Could not read file '{}' to determine main headers: {}. Trying next.",
                path.display(),
                e
            ))?,
        }
    }
    anyhow::bail!(
        "Could not determine main headers from any suitable file in directory '{}'.",
        dir.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn collect(source: Source) -> Vec<Vec<String>> {
        source
            .records
            .map(|r| r.unwrap().iter().map(String::from).collect())
            .collect()
    }

    #[test]
    fn source_from_reader_streams_unicode_records() {
        let s = source_from_reader(Box::new("名前,Город\n李,Москва\n".as_bytes())).unwrap();
        assert_eq!(s.headers, vec!["名前", "Город"]);
        assert_eq!(collect(s), vec![vec!["李", "Москва"]]);
    }

    #[test]
    fn source_from_reader_rejects_empty_input() {
        assert!(source_from_reader(Box::new("".as_bytes())).is_err());
    }

    #[test]
    fn source_from_reader_reports_an_unreadable_header() {
        assert!(source_from_reader(Box::new(&b"\xff\n"[..])).is_err());
    }

    #[test]
    fn file_headers_reports_a_missing_file() {
        assert!(file_headers(Path::new("/nonexistent/x.csv")).is_err());
    }

    #[test]
    fn open_directory_reports_a_missing_directory() {
        assert!(open_dir(Path::new("/nonexistent/dir"), None).0.is_err());
    }

    #[test]
    fn mismatched_file_is_rejected_by_header_without_reading_rows() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.csv"), "A\n1\n").unwrap();
        // Rows after the header are malformed; only the header may be read.
        fs::write(dir.path().join("b.csv"), "B\n\"unterminated\n").unwrap();
        let (mut info, mut warn) = (Vec::new(), Vec::new());
        let mut report = Reporter {
            info: &mut info,
            warn: &mut warn,
            quiet: false,
        };
        let s = open_directory(dir.path(), None, &mut report).unwrap();
        assert_eq!(collect(s), vec![vec!["1"]]);
        let warn = String::from_utf8(warn).unwrap();
        assert!(warn.contains("b.csv' do not match main headers"), "{warn}");
    }

    fn open_dir(dir: &Path, main: Option<&str>) -> (Result<Source>, String, String) {
        let (mut info, mut warn) = (Vec::new(), Vec::new());
        let mut report = Reporter {
            info: &mut info,
            warn: &mut warn,
            quiet: false,
        };
        let result = open_directory(dir, main, &mut report);
        (
            result,
            String::from_utf8(info).unwrap(),
            String::from_utf8(warn).unwrap(),
        )
    }

    #[test]
    fn directory_without_csv_files_is_an_error() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("notes.txt"), "x").unwrap();
        let err = open_dir(dir.path(), None).0.err().unwrap();
        assert!(err.to_string().contains("No CSV files found"));
    }

    #[test]
    fn missing_directory_is_an_error() {
        assert!(list_csv_files(Path::new("/nonexistent/dir")).is_err());
    }

    #[test]
    fn named_main_header_file_sets_the_headers() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.csv"), "A\n1\n").unwrap();
        fs::write(dir.path().join("b.csv"), "Б\n2\n").unwrap();
        let (result, info, warn) = open_dir(dir.path(), Some("b.csv"));
        let source = result.unwrap();
        assert_eq!(source.headers, vec!["Б"]);
        assert_eq!(collect(source), vec![vec!["2"]]);
        assert!(info.contains("Attempting to set main headers from specified file:"));
        assert!(warn.contains("a.csv' do not match main headers"));
    }

    #[test]
    fn named_main_header_file_errors() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.csv"), "A\n1\n").unwrap();
        fs::write(dir.path().join("empty.csv"), "").unwrap();
        fs::write(dir.path().join("bad.csv"), b"\xff\n").unwrap();
        let message = |name| format!("{:#}", open_dir(dir.path(), Some(name)).0.err().unwrap());
        assert!(message("missing.csv").contains("not found or is not a .csv file"));
        assert!(message("empty.csv").contains("is empty or has no headers"));
        assert!(message("bad.csv").contains("Failed to load headers"));
    }

    #[test]
    fn first_usable_file_sets_the_headers_and_bad_files_are_reported() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("0_empty.csv"), "").unwrap();
        fs::write(dir.path().join("1_bad.csv"), b"\xff\n").unwrap();
        fs::write(dir.path().join("2_good.csv"), "Ω\nα\n").unwrap();
        let (result, info, warn) = open_dir(dir.path(), None);
        let source = result.unwrap();
        assert_eq!(source.headers, vec!["Ω"]);
        assert_eq!(collect(source), vec![vec!["α"]]);
        assert!(info.contains("Attempting to determine main headers from:"));
        assert!(warn.contains("0_empty.csv' has no headers"));
        assert!(warn.contains("Could not read file"));
        assert!(warn.contains("1_bad.csv' for records"));
    }

    #[test]
    fn directory_with_only_unusable_files_is_an_error() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("empty.csv"), "").unwrap();
        let err = open_dir(dir.path(), None).0.err().unwrap();
        assert!(err.to_string().contains("Could not determine main headers"));
    }

    #[test]
    fn chain_records_reports_a_file_that_vanished() {
        let mut records = chain_records(vec![PathBuf::from("/nonexistent/gone.csv")]);
        assert!(format!("{:#}", records.next().unwrap().unwrap_err()).contains("Could not open"));
        assert!(records.next().is_none());
    }

    #[test]
    fn chain_records_names_the_file_of_a_malformed_record() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("x.csv");
        fs::write(&path, "A\n1,2\n").unwrap();
        let err = chain_records(vec![path]).next().unwrap().unwrap_err();
        assert!(format!("{err:#}").contains("Could not parse a record in"));
    }

    #[test]
    fn every_report_line_passes_write_errors_up() {
        use crate::test_support::FailOn;
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("0_empty.csv"), "").unwrap();
        fs::write(dir.path().join("1_bad.csv"), b"\xff\n").unwrap();
        fs::write(dir.path().join("2_good.csv"), "A\n1\n").unwrap();
        fs::write(dir.path().join("3_other.csv"), "B\n1\n").unwrap();
        let cases: [(&'static str, Option<&str>); 7] = [
            ("Attempting to determine", None),
            ("has no headers", None),
            ("to determine main headers:", None),
            ("Processing file", None),
            ("do not match", None),
            ("for records", None),
            ("Attempting to set", Some("2_good.csv")),
        ];
        for (needle, main) in cases {
            let (mut info, mut warn) = (FailOn::new(needle), FailOn::new(needle));
            let mut report = Reporter {
                info: &mut info,
                warn: &mut warn,
                quiet: false,
            };
            let result = open_directory(dir.path(), main, &mut report);
            assert!(result.is_err(), "{needle}");
        }
    }

    #[test]
    fn quiet_reporter_writes_nothing_to_info() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.csv"), "A\n1\n").unwrap();
        let (mut info, mut warn) = (Vec::new(), Vec::new());
        let mut report = Reporter {
            info: &mut info,
            warn: &mut warn,
            quiet: true,
        };
        open_directory(dir.path(), None, &mut report).unwrap();
        report.warn(format_args!("hidden")).unwrap();
        assert!(info.is_empty());
        assert!(warn.is_empty());
    }
}
