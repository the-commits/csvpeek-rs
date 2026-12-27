use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use csv::{ByteRecord, StringRecord};
use encoding_rs::Encoding;
use encoding_rs_io::DecodeReaderBytesBuilder;

/// Records are produced lazily, one at a time, so memory does not grow with input size.
pub type RecordIter = Box<dyn Iterator<Item = Result<StringRecord>>>;

/// Every input is read through one boxed reader type, so each function below has a
/// single compiled form whatever the input (file, stdin or a test buffer).
pub type Input = Box<dyn Read>;

/// A CSV input: its header row plus a lazy stream of its data records.
pub struct Source {
    pub headers: Vec<String>,
    /// Input already lost before the first record is read, such as a directory
    /// file that could not be opened. The caller reports it in every mode.
    pub skipped: Vec<Skipped>,
    pub records: RecordIter,
}

/// How input bytes become text. `None` detects a UTF-8 or UTF-16 byte order mark
/// and otherwise reads UTF-8, replacing invalid bytes with U+FFFD.
#[derive(Clone, Copy, Default)]
pub struct ReadOptions {
    pub encoding: Option<&'static Encoding>,
}

/// What was skipped: one malformed record, or a whole file that could not be read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SkipKind {
    Record,
    File,
}

/// Input that could not be used and was skipped. Carried in `Source::skipped`, or
/// inside the record stream's error, so the caller can warn, count it and keep going.
#[derive(Debug)]
pub struct Skipped {
    pub kind: SkipKind,
    pub message: String,
}

impl Skipped {
    fn error(kind: SkipKind, message: String) -> anyhow::Error {
        anyhow::Error::new(Skipped { kind, message })
    }

    fn unreadable_file(path: &Path, cause: &anyhow::Error) -> Skipped {
        Skipped {
            kind: SkipKind::File,
            message: format!(
                "Could not read CSV file '{}': {cause:#}. Skipping.",
                path.display()
            ),
        }
    }
}

impl fmt::Display for Skipped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Skipped {}

/// Where the loader reports progress (`info`, silenced by `quiet`) and problems
/// (`warn`, always written: it goes to stderr and never mixes with piped data).
pub struct Reporter<'a> {
    pub info: &'a mut dyn Write,
    pub warn: &'a mut dyn Write,
    pub quiet: bool,
}

impl Reporter<'_> {
    fn info(&mut self, msg: fmt::Arguments) -> io::Result<()> {
        if self.quiet {
            return Ok(());
        }
        self.info.write_fmt(msg)?;
        self.info.write_all(b"\n")
    }

    fn warn(&mut self, msg: fmt::Arguments) -> io::Result<()> {
        self.warn.write_fmt(msg)?;
        self.warn.write_all(b"\n")
    }
}

/// Wraps raw input in a streaming decoder that yields UTF-8.
fn decode(input: Input, options: ReadOptions) -> Input {
    Box::new(
        DecodeReaderBytesBuilder::new()
            .encoding(options.encoding)
            .bom_override(true)
            .strip_bom(true)
            .build(input),
    )
}

fn csv_reader(source: Input, options: ReadOptions) -> csv::Reader<Input> {
    csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(decode(source, options))
}

fn lossy(record: &ByteRecord) -> Vec<String> {
    record
        .iter()
        .map(|field| String::from_utf8_lossy(field).into_owned())
        .collect()
}

fn read_headers(reader: &mut csv::Reader<Input>) -> Result<Vec<String>> {
    Ok(lossy(reader.byte_headers()?))
}

/// Turns a record error into a skippable one when only that record is bad.
fn record_error(error: csv::Error, label: &str) -> anyhow::Error {
    if let csv::ErrorKind::UnequalLengths {
        pos,
        expected_len,
        len,
    } = error.kind()
    {
        let line = pos.as_ref().map_or(0, |p| p.line());
        return Skipped::error(
            SkipKind::Record,
            format!(
                "Skipping malformed record in '{label}' at line {line}: found {len} field(s), expected {expected_len}."
            ),
        );
    }
    anyhow::Error::new(error).context(format!("Could not read a record in '{label}'"))
}

/// Streams the records of a reader, decoding each one lossily.
fn records(reader: csv::Reader<Input>, label: String) -> RecordIter {
    Box::new(reader.into_byte_records().map(move |r| match r {
        Ok(record) => Ok(StringRecord::from_byte_record_lossy(record)),
        Err(e) => Err(record_error(e, &label)),
    }))
}

/// Builds a streaming source from any reader. Fails if there is no header row.
pub fn source_from_reader(input: Input, label: &str, options: ReadOptions) -> Result<Source> {
    let mut reader = csv_reader(input, options);
    let headers = read_headers(&mut reader)?;
    if headers.is_empty() {
        anyhow::bail!("CSV data is missing headers or is empty.");
    }
    Ok(Source {
        headers,
        skipped: Vec::new(),
        records: records(reader, label.to_string()),
    })
}

fn open(path: &Path) -> Result<fs::File> {
    fs::File::open(path).with_context(|| format!("Could not open '{}'", path.display()))
}

pub fn open_file(path: &Path, options: ReadOptions) -> Result<Source> {
    source_from_reader(Box::new(open(path)?), &path.display().to_string(), options)
}

/// Reads only the header row of a file.
pub fn file_headers(path: &Path, options: ReadOptions) -> Result<Vec<String>> {
    read_headers(&mut csv_reader(Box::new(open(path)?), options))
}

/// True for a `.csv` extension in any letter case.
fn is_csv(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
}

/// Lists the CSV files of a directory in sorted order.
pub fn list_csv_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("Could not read directory '{}'", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_csv(path))
        .collect();
    paths.sort();
    Ok(paths)
}

/// Streams the data records of the given files one file after another.
pub fn chain_records(paths: Vec<PathBuf>, options: ReadOptions) -> RecordIter {
    Box::new(paths.into_iter().flat_map(move |path| -> RecordIter {
        match open(&path) {
            Ok(file) => records(
                csv_reader(Box::new(file), options),
                path.display().to_string(),
            ),
            // A file that went away after the header scan is lost data too.
            Err(e) => Box::new(std::iter::once(Err(anyhow::Error::new(
                Skipped::unreadable_file(&path, &e),
            )))),
        }
    }))
}

type Scanned = Vec<(PathBuf, Result<Vec<String>>)>;

/// The header row shared by the most files; a tie goes to the file that sorts first.
pub fn majority_headers(scanned: &Scanned) -> Option<Vec<String>> {
    let mut groups: HashMap<&Vec<String>, (usize, usize)> = HashMap::new();
    for (index, (_, headers)) in scanned.iter().enumerate() {
        if let Some(h) = headers.as_ref().ok().filter(|h| !h.is_empty()) {
            groups.entry(h).or_insert((0, index)).0 += 1;
        }
    }
    groups
        .into_iter()
        .max_by_key(|(_, (count, first))| (*count, std::cmp::Reverse(*first)))
        .map(|(headers, _)| headers.clone())
}

/// Opens every CSV file in a directory as one source. Only header rows are read
/// up front; records of files whose headers match the main headers are streamed.
/// The main headers come from `main_header_file`, or else are the ones most files share.
pub fn open_directory(
    dir: &Path,
    main_header_file: Option<&str>,
    options: ReadOptions,
    report: &mut Reporter,
) -> Result<Source> {
    let files = list_csv_files(dir)?;
    if files.is_empty() {
        anyhow::bail!("No CSV files found in directory '{}'.", dir.display());
    }
    let scanned: Scanned = files
        .into_iter()
        .map(|path| {
            let headers = file_headers(&path, options);
            (path, headers)
        })
        .collect();

    let main_headers = match main_header_file {
        Some(name) => main_headers_from_named(dir, name, &scanned, report)?,
        None => majority_headers(&scanned).with_context(|| {
            format!(
                "Could not determine main headers from any suitable file in directory '{}'.",
                dir.display()
            )
        })?,
    };
    report.info(format_args!("Main headers: {}", main_headers.join(", ")))?;

    let mut matching = Vec::new();
    let mut unreadable = Vec::new();
    for (path, headers) in scanned {
        report.info(format_args!("Processing file for data: {}", path.display()))?;
        match headers {
            Ok(h) if h == main_headers => matching.push(path),
            Ok(h) if h.is_empty() => report.warn(format_args!(
                "Warning: File '{}' is empty or has no headers. Skipping.",
                path.display()
            ))?,
            Ok(_) => report.warn(format_args!(
                "Warning: Headers in file '{}' do not match main headers. Skipping records from this file.",
                path.display()
            ))?,
            // Lost data: the caller warns about it and exits 1, in every mode.
            Err(e) => unreadable.push(Skipped::unreadable_file(&path, &e)),
        }
    }

    Ok(Source {
        headers: main_headers,
        skipped: unreadable,
        records: chain_records(matching, options),
    })
}

fn main_headers_from_named(
    dir: &Path,
    name: &str,
    scanned: &Scanned,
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
            "Failed to load headers from specified main header file '{}': {e:#}",
            path.display()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{lock, FailOn};
    use tempfile::tempdir;

    const AUTO: ReadOptions = ReadOptions { encoding: None };

    fn collect(source: Source) -> Vec<Vec<String>> {
        source
            .records
            .map(|r| r.unwrap().iter().map(String::from).collect())
            .collect()
    }

    fn from_bytes(bytes: &'static [u8]) -> Result<Source> {
        source_from_reader(Box::new(bytes), "test", AUTO)
    }

    /// A file without read permission. False if it can be read anyway (superuser).
    fn unreadable(dir: &Path, name: &str) -> bool {
        let path = dir.join(name);
        fs::write(&path, "A\n1\n").unwrap();
        lock(&path)
    }

    fn open_dir(dir: &Path, main: Option<&str>) -> (Result<Source>, String, String) {
        let (mut info, mut warn) = (Vec::new(), Vec::new());
        let mut report = Reporter {
            info: &mut info,
            warn: &mut warn,
            quiet: false,
        };
        let result = open_directory(dir, main, AUTO, &mut report);
        (
            result,
            String::from_utf8(info).unwrap(),
            String::from_utf8(warn).unwrap(),
        )
    }

    #[test]
    fn source_from_reader_streams_trimmed_unicode_records() {
        let s = from_bytes(" 名前 , Город\n李,  Москва \n".as_bytes()).unwrap();
        assert_eq!(s.headers, vec!["名前", "Город"]);
        assert_eq!(collect(s), vec![vec!["李", "Москва"]]);
    }

    #[test]
    fn source_from_reader_reports_a_header_read_error() {
        let input = crate::test_support::broken_after("");
        assert!(source_from_reader(input, "t", AUTO).is_err());
    }

    #[test]
    fn source_from_reader_rejects_empty_input() {
        assert!(from_bytes(b"").is_err());
    }

    #[test]
    fn invalid_utf8_is_decoded_lossily_in_headers_and_records() {
        let s = from_bytes(b"N\xffme\nJ\xe5n\n").unwrap();
        assert_eq!(s.headers, vec!["N\u{FFFD}me"]);
        assert_eq!(collect(s), vec![vec!["J\u{FFFD}n"]]);
    }

    #[test]
    fn explicit_encoding_is_applied() {
        let options = ReadOptions {
            encoding: Encoding::for_label(b"koi8-r"),
        };
        let s = source_from_reader(Box::new(&b"\xe7\xcf\xd2\xcf\xc4\n"[..]), "t", options).unwrap();
        assert_eq!(s.headers, vec!["Город"]);
    }

    #[test]
    fn unequal_record_is_skippable_and_names_its_line() {
        let mut records = from_bytes(b"A\n1\n2,3\n4\n").unwrap().records;
        assert!(records.next().unwrap().is_ok());
        let err = records.next().unwrap().unwrap_err();
        let skip = err.downcast_ref::<Skipped>().unwrap();
        assert_eq!(
            skip.to_string(),
            "Skipping malformed record in 'test' at line 3: found 2 field(s), expected 1."
        );
        assert_eq!(records.next().unwrap().unwrap().get(0), Some("4"));
    }

    #[test]
    fn other_record_errors_are_fatal_and_name_the_source() {
        let input = crate::test_support::broken_after("Header,Second\n");
        let mut records = source_from_reader(input, "src", AUTO).unwrap().records;
        let err = records.next().unwrap().unwrap_err();
        assert!(err.downcast_ref::<Skipped>().is_none());
        assert!(format!("{err:#}").contains("Could not read a record in 'src'"));
    }

    #[test]
    fn file_headers_reports_a_missing_file() {
        assert!(file_headers(Path::new("/nonexistent/x.csv"), AUTO).is_err());
    }

    #[test]
    fn csv_extension_matches_any_case() {
        assert!(is_csv(Path::new("a.CSV")));
        assert!(is_csv(Path::new("a.cSv")));
        assert!(!is_csv(Path::new("a.tsv")));
        assert!(!is_csv(Path::new("csv")));
    }

    #[test]
    fn majority_headers_prefers_the_largest_group_then_the_first_file() {
        let h =
            |v: &[&str]| -> Result<Vec<String>> { Ok(v.iter().map(|s| s.to_string()).collect()) };
        let p = PathBuf::from;
        let scanned: Scanned = vec![
            (p("0"), h(&["Note"])),
            (p("1"), h(&["A"])),
            (p("2"), Err(anyhow::anyhow!("bad"))),
            (p("3"), h(&[])),
            (p("4"), h(&["A"])),
        ];
        assert_eq!(majority_headers(&scanned), Some(vec!["A".to_string()]));
        let tie: Scanned = vec![(p("0"), h(&["X"])), (p("1"), h(&["Y"]))];
        assert_eq!(majority_headers(&tie), Some(vec!["X".to_string()]));
        assert_eq!(majority_headers(&vec![(p("0"), h(&[]))]), None);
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
        assert!(open_dir(Path::new("/nonexistent/dir"), None).0.is_err());
    }

    #[test]
    fn directory_reports_every_kind_of_skipped_file() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("0_empty.csv"), "").unwrap();
        let locked = unreadable(dir.path(), "1_locked.csv");
        fs::write(dir.path().join("2_good.csv"), "Ω\nα\n").unwrap();
        fs::write(dir.path().join("3_good.csv"), "Ω\nβ\n").unwrap();
        fs::write(dir.path().join("4_other.csv"), "Z\nz\n").unwrap();
        // Mismatched rows are never read, so a broken body cannot fail the run.
        fs::write(dir.path().join("5_other.csv"), "Q\n\"unterminated\n").unwrap();
        let (result, info, warn) = open_dir(dir.path(), None);
        let source = result.unwrap();
        assert_eq!(source.headers, vec!["Ω"]);
        // The unreadable file is handed over as lost data before any record is read.
        let lost: Vec<_> = source.skipped.iter().map(|s| s.kind).collect();
        assert_eq!(lost, vec![SkipKind::File; usize::from(locked)]);
        let messages: String = source.skipped.iter().map(|s| s.message.as_str()).collect();
        assert_eq!(messages.contains("1_locked.csv'"), locked, "{messages}");
        let rows: Vec<String> = source.records.map(|r| r.unwrap()[0].to_string()).collect();
        assert_eq!(rows, ["α", "β"]);
        assert!(info.contains("Main headers: Ω"));
        assert!(info.contains("Processing file for data:"));
        assert!(warn.contains("0_empty.csv' is empty or has no headers"));
        assert_eq!(warn.contains("1_locked.csv'"), !locked);
        assert!(warn.contains("4_other.csv' do not match main headers"));
        assert!(warn.contains("5_other.csv' do not match main headers"));
    }

    #[test]
    fn directory_with_only_unusable_files_is_an_error() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("empty.csv"), "").unwrap();
        let err = open_dir(dir.path(), None).0.err().unwrap();
        assert!(err.to_string().contains("Could not determine main headers"));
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
        let locked = unreadable(dir.path(), "locked.csv");
        let error = |name| open_dir(dir.path(), Some(name)).0.err();
        let message = |name| error(name).map(|e| format!("{e:#}")).unwrap_or_default();
        assert!(message("missing.csv").contains("not found or is not a .csv file"));
        assert!(message("empty.csv").contains("is empty or has no headers"));
        let refused = message("locked.csv");
        assert_eq!(refused.contains("Failed to load headers"), locked);
        // The operating system's reason survives, not only the outer context.
        assert_eq!(refused.contains("(os error 13)"), locked, "{refused}");
    }

    #[test]
    fn chain_records_reports_a_file_that_vanished() {
        let mut records = chain_records(vec![PathBuf::from("/nonexistent/gone.csv")], AUTO);
        assert!(format!("{:#}", records.next().unwrap().unwrap_err()).contains("Could not open"));
        assert!(records.next().is_none());
    }

    #[test]
    fn every_report_line_passes_write_errors_up() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("0_empty.csv"), "").unwrap();
        unreadable(dir.path(), "1_locked.csv");
        fs::write(dir.path().join("2_good.csv"), "A\n1\n").unwrap();
        fs::write(dir.path().join("3_other.csv"), "B\n1\n").unwrap();
        let cases: [(&'static str, Option<&str>); 5] = [
            ("Main headers", None),
            ("Processing file", None),
            ("is empty", None),
            ("do not match", None),
            ("Attempting to set", Some("2_good.csv")),
        ];
        for (needle, main) in cases {
            let (mut info, mut warn) = (FailOn::new(needle), FailOn::new(needle));
            let mut report = Reporter {
                info: &mut info,
                warn: &mut warn,
                quiet: false,
            };
            let result = open_directory(dir.path(), main, AUTO, &mut report);
            assert!(result.is_err(), "{needle}");
        }
    }

    #[test]
    fn quiet_reporter_hides_info_but_not_warnings() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.csv"), "A\n1\n").unwrap();
        fs::write(dir.path().join("b.csv"), "B\n1\n").unwrap();
        let (mut info, mut warn) = (Vec::new(), Vec::new());
        let mut report = Reporter {
            info: &mut info,
            warn: &mut warn,
            quiet: true,
        };
        open_directory(dir.path(), None, AUTO, &mut report).unwrap();
        assert!(info.is_empty());
        assert!(String::from_utf8(warn)
            .unwrap()
            .contains("b.csv' do not match"));
    }
}
