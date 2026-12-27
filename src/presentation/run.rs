use std::ffi::OsString;
use std::io::{self, BufWriter, Read, Write};

use anyhow::Result;
use clap::{CommandFactory, Parser};
use csv::StringRecord;

use crate::application::{self, ValidatedFilter};
use crate::domain::data::Schema;
use crate::infrastructure::{self, ReadOptions, RecordIter, Reporter, SkipKind, Skipped, Source};
use crate::presentation::output::{escape_field, push_fields};
use crate::presentation::Args;

/// Everything the program reads and writes besides files.
pub struct Streams<'a> {
    pub stdin: Box<dyn Read + Send>,
    /// On a terminal, stdin is read only when `-f -` asks for it.
    pub stdin_is_terminal: bool,
    /// Buffered by [`run`], which also flushes it.
    pub stdout: &'a mut dyn Write,
    pub stdout_is_terminal: bool,
    pub stderr: &'a mut dyn Write,
    /// Decides the random row: the same seed and input give the same row.
    pub seed: u64,
}

/// Runs the program and returns its exit code. The first argument is the name of the
/// program, as in [`std::env::args_os`].
///
/// ```
/// let mut stdout = Vec::new();
/// let code = csvpeek_rs::run(
///     ["csvpeek-rs", "--list", "--raw"].map(Into::into).to_vec(),
///     csvpeek_rs::Streams {
///         stdin: Box::new("City\nOslo\nRome\n".as_bytes()),
///         stdin_is_terminal: false,
///         stdout: &mut stdout,
///         stdout_is_terminal: false,
///         stderr: &mut std::io::stderr(),
///         seed: 0,
///     },
/// );
/// assert_eq!((code, stdout.as_slice()), (0, "Oslo\nRome\n".as_bytes()));
/// ```
pub fn run(args: Vec<OsString>, streams: Streams) -> u8 {
    let err = streams.stderr;
    let mut out = BufWriter::new(streams.stdout);
    let result = match Args::try_parse_from(args) {
        Ok(args) => {
            let (stdin, terminal) = (streams.stdin, streams.stdin_is_terminal);
            execute(&args, stdin, terminal, streams.seed, &mut out, err)
        }
        Err(usage) if usage.use_stderr() => {
            let _ = write!(err, "{usage}");
            return USAGE_ERROR;
        }
        // --help and --version
        Err(text) => write!(out, "{text}").map(|()| 0).map_err(Into::into),
    };
    // Flush before reporting: buffered output must not be lost on any exit path.
    let flushed = out.flush();
    exit_code(result, flushed, err)
}

/// The exit code of a command line that cannot be understood, the same as clap's.
const USAGE_ERROR: u8 = 2;

/// Runs parsed arguments. Errors are returned to the caller, which reports them.
fn execute(
    args: &Args,
    stdin: Box<dyn Read>,
    stdin_is_terminal: bool,
    seed: u64,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    let err: &mut dyn Write = &mut Stderr(err);
    let quiet = args.raw || args.headers;
    let options = ReadOptions {
        encoding: args.encoding,
    };
    let source = match load_source(args, options, stdin, stdin_is_terminal, quiet, out, err)? {
        Some(source) => source,
        None => {
            writeln!(out, "{}", Args::command().render_help())?;
            // Help goes to stdout and the error to stderr; keep them in order.
            out.flush()?;
            writeln!(
                err,
                "\nError: No input source specified. Please use -f <file>, -d <directory>, or pipe data to stdin."
            )?;
            return Ok(1);
        }
    };

    // Input lost before the first record (an unreadable directory file) counts in
    // every mode, --headers too: the headers may come from an incomplete vote.
    let mut skips = Skips::default();
    for skip in &source.skipped {
        skips.note(skip, err);
    }

    if args.headers {
        // One header per line, escaped like fields so a line is always one header.
        for header in &source.headers {
            writeln!(out, "{}", escape_field(header))?;
        }
        return skips.finish(err);
    }

    let schema = Schema::new(source.headers);
    let columns = application::resolve_display_columns(&schema, &args.columns)?;
    let filters = args.filter.as_deref().unwrap_or_default();
    let validated = application::validate_filters(&schema, filters)?;
    let source_name = application::format_source_name(&args.directory, &args.data_file);

    let records = report_skipped(source.records, err, &mut skips);
    if args.list {
        list(args, records, &columns, &validated, &source_name, out)?;
    } else {
        random(args, records, &columns, &source_name, seed, out)?;
    }
    skips.finish(err)
}

/// Stderr that reports its own closed pipe as an ordinary write error. Only a
/// closed stdout is a normal end (`| head`, exit 0); when stderr is lost, the exit
/// code is the last channel left to report errors and skipped input.
struct Stderr<'a>(&'a mut dyn Write);

impl Write for Stderr<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf).map_err(not_a_closed_stdout)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush().map_err(not_a_closed_stdout)
    }
}

fn not_a_closed_stdout(error: io::Error) -> io::Error {
    match error.kind() {
        io::ErrorKind::BrokenPipe => io::Error::other(format!("stderr: {error}")),
        _ => error,
    }
}

/// How much input was skipped, by kind.
#[derive(Default)]
struct Skips {
    files: usize,
    records: usize,
}

impl Skips {
    /// Warns about one skipped item on `err` and counts it.
    fn note(&mut self, skip: &Skipped, err: &mut dyn Write) {
        match skip.kind {
            SkipKind::File => self.files += 1,
            SkipKind::Record => self.records += 1,
        }
        let _ = writeln!(err, "Warning: {skip}");
    }

    /// Writes one summary line per kind of skipped input and returns the exit
    /// code: 1 when anything was skipped, so scripts notice.
    fn finish(&self, err: &mut dyn Write) -> Result<u8> {
        for (count, what) in [
            (self.files, "unreadable file(s)"),
            (self.records, "malformed record(s)"),
        ] {
            if count > 0 {
                writeln!(
                    err,
                    "Error: {count} {what} skipped; the output is incomplete."
                )?;
            }
        }
        Ok(if self.files + self.records > 0 { 1 } else { 0 })
    }
}

type Records<'a> = Box<dyn Iterator<Item = Result<StringRecord>> + 'a>;

/// Removes skipped input from the stream, warning about each item on `err` and
/// counting it. Any other error passes through and stops the run.
fn report_skipped<'a>(
    records: RecordIter,
    err: &'a mut dyn Write,
    skips: &'a mut Skips,
) -> Records<'a> {
    Box::new(records.filter_map(move |record| match record {
        Err(e) => match e.downcast::<Skipped>() {
            Ok(skip) => {
                skips.note(&skip, err);
                None
            }
            Err(other) => Some(Err(other)),
        },
        ok => Some(ok),
    }))
}

fn load_source(
    args: &Args,
    options: ReadOptions,
    stdin: Box<dyn Read>,
    stdin_is_terminal: bool,
    quiet: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Option<Source>> {
    if let Some(dir) = &args.directory {
        let mut report = Reporter {
            info: out,
            warn: err,
            quiet,
        };
        return infrastructure::open_directory(
            dir,
            args.main_header_file.as_deref(),
            options,
            &mut report,
        )
        .map(Some);
    }
    if let Some(path) = &args.data_file {
        if path.to_string_lossy() == "-" {
            if !quiet && stdin_is_terminal {
                writeln!(out, "Reading CSV data from stdin (specified by '-f -')...")?;
                // Stdout is buffered: show the prompt before blocking on the terminal.
                out.flush()?;
            }
            return infrastructure::source_from_reader(stdin, "stdin", options).map(Some);
        }
        if !quiet {
            writeln!(out, "Reading CSV file: {}", path.display())?;
        }
        return infrastructure::open_file(path, options).map(Some);
    }
    if stdin_is_terminal {
        return Ok(None);
    }
    if !quiet {
        writeln!(
            out,
            "No input file specified, reading CSV data from piped stdin..."
        )?;
    }
    infrastructure::source_from_reader(stdin, "stdin", options).map(Some)
}

fn list(
    args: &Args,
    records: Records<'_>,
    columns: &application::ResolvedColumns,
    validated: &[ValidatedFilter<'_>],
    source_name: &str,
    out: &mut dyn Write,
) -> Result<()> {
    if args.raw {
        let mut line = String::new();
        for record in records {
            let record = record?;
            if application::matches_all(&record, validated) {
                line.clear();
                push_fields(&mut line, &record, &columns.indices, "");
                line.push('\n');
                out.write_all(line.as_bytes())?;
            }
        }
        return Ok(());
    }

    // The entry count is printed before the entries, so the formatted matches are
    // buffered. Memory grows with the output, not with the input.
    let mut seen = 0usize;
    let mut matched = 0usize;
    let mut body = String::new();
    for record in records {
        let record = record?;
        seen += 1;
        if application::matches_all(&record, validated) {
            matched += 1;
            body.push_str(&matched.to_string());
            body.push_str(". ");
            push_fields(&mut body, &record, &columns.indices, "[N/A]");
            body.push('\n');
        }
    }

    if seen == 0 {
        writeln!(out, "No data rows found.")?;
    } else if matched == 0 {
        writeln!(out, "No entries matched your filter.")?;
    } else {
        let mut title = format!(
            "List from {} (displaying column(s): {})",
            source_name,
            columns.names.join(", ")
        );
        if let Some(filters) = args.filter.as_deref().filter(|f| !f.is_empty()) {
            title.push_str(" filtered where ");
            title.push_str(&application::format_filter_descriptions(filters));
        }
        writeln!(out, "{title}\nNumber of entries: {matched}")?;
        out.write_all(body.as_bytes())?;
    }
    Ok(())
}

fn random(
    args: &Args,
    records: Records<'_>,
    columns: &application::ResolvedColumns,
    source_name: &str,
    seed: u64,
    out: &mut dyn Write,
) -> Result<()> {
    let mut failure = None;
    let valid = records.map_while(|r| match r {
        Ok(record) => Some(record),
        Err(e) => {
            failure = Some(e);
            None
        }
    });
    let picked: Option<StringRecord> = application::pick_random(valid, seed);
    if let Some(e) = failure {
        return Err(e);
    }

    let Some(record) = picked else {
        if !args.raw {
            writeln!(out, "No data rows found.")?;
        }
        return Ok(());
    };
    let mut line = if args.raw {
        String::new()
    } else {
        format!(
            "Random entry (from column(s) '{}' in {}): ",
            columns.names.join(", "),
            source_name
        )
    };
    let missing = if args.raw { "" } else { "[N/A]" };
    push_fields(&mut line, &record, &columns.indices, missing);
    line.push('\n');
    out.write_all(line.as_bytes())?;
    Ok(())
}

/// Turns the outcome of `run` and of the final stdout flush into an exit code,
/// reporting errors on `err`. A closed output pipe is a normal end (exit 0).
fn exit_code(result: Result<u8>, flushed: io::Result<()>, err: &mut dyn Write) -> u8 {
    let code = match result {
        Ok(code) => code,
        Err(e) if is_broken_pipe(&e) => 0,
        Err(e) => {
            let _ = writeln!(err, "Error: {e:#}");
            1
        }
    };
    match flushed {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe && code == 0 => {
            let _ = writeln!(err, "Error: {e}");
            1
        }
        _ => code,
    }
}

/// True when the error, or anything it wraps, is a closed output pipe.
fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FailOn;
    use clap::Parser;

    fn run_with(argv: &[&str]) -> (Result<u8>, String, String) {
        run_stdin(argv, "", true)
    }

    fn run_stdin(argv: &[&str], stdin: &str, terminal: bool) -> (Result<u8>, String, String) {
        let args = Args::try_parse_from(std::iter::once("csvpeek-rs").chain(argv.iter().copied()))
            .unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let input = Box::new(io::Cursor::new(stdin.to_string()));
        let code = execute(&args, input, terminal, 0, &mut out, &mut err);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    /// A stream that cannot take a single byte.
    struct FullDisk;

    impl Write for FullDisk {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::StorageFull))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    const SONGS: &str = "Title,År\nHey Jude,1968\n夜に駆ける,2019\n";

    #[test]
    fn headers_mode_prints_one_header_per_line() {
        let (code, out, _) = run_stdin(&["-f", "-", "--headers"], SONGS, false);
        assert_eq!(code.unwrap(), 0);
        assert_eq!(out, "Title\nÅr\n");
    }

    #[test]
    fn explicit_stdin_on_terminal_announces_itself() {
        let (code, out, _) = run_stdin(&["-f", "-", "--list"], SONGS, true);
        assert_eq!(code.unwrap(), 0);
        assert!(out.starts_with("Reading CSV data from stdin (specified by '-f -')...\n"));
    }

    /// Stdout that remembers whether it has been flushed.
    struct Screen {
        flushed: std::rc::Rc<std::cell::Cell<bool>>,
        written: Vec<u8>,
    }

    impl Write for Screen {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flushed.set(true);
            Ok(())
        }
    }

    /// A terminal user who only starts typing once the prompt is on screen.
    struct Typist {
        prompt_shown: std::rc::Rc<std::cell::Cell<bool>>,
        input: io::Cursor<&'static [u8]>,
    }

    impl Read for Typist {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            assert!(
                self.prompt_shown.get(),
                "stdin read before the prompt was shown"
            );
            self.input.read(buf)
        }
    }

    #[test]
    fn explicit_stdin_prompt_is_shown_before_waiting_for_input() {
        let flushed = std::rc::Rc::new(std::cell::Cell::new(false));
        let mut out = Screen {
            flushed: flushed.clone(),
            written: Vec::new(),
        };
        let stdin = Box::new(Typist {
            prompt_shown: flushed,
            input: io::Cursor::new(b"A\n1\n"),
        });
        let args = Args::try_parse_from(["csvpeek-rs", "-f", "-", "--list"]).unwrap();
        let code = execute(&args, stdin, true, 0, &mut out, &mut Vec::new());
        assert_eq!(code.unwrap(), 0);
        assert!(String::from_utf8(out.written)
            .unwrap()
            .starts_with("Reading CSV data from stdin (specified by '-f -')...\n"));
    }

    #[test]
    fn failed_flush_of_the_stdin_prompt_is_passed_up() {
        let args = Args::try_parse_from(["csvpeek-rs", "-f", "-", "--list"]).unwrap();
        let (mut out, mut err) = (FailOn::failing_flush(), Vec::new());
        let input = Box::new(io::Cursor::new("A\n1\n".to_string()));
        assert!(execute(&args, input, true, 0, &mut out, &mut err).is_err());
    }

    #[test]
    fn piped_stdin_without_flags_is_read() {
        let (code, out, _) = run_stdin(&["--list", "-c", "År"], SONGS, false);
        assert_eq!(code.unwrap(), 0);
        assert!(out.starts_with("No input file specified, reading CSV data from piped stdin...\n"));
        assert!(out.contains(
            "List from stdin (displaying column(s): År)\nNumber of entries: 2\n1. 1968\n2. 2019\n"
        ));
    }

    #[test]
    fn list_reports_no_rows_and_no_matches() {
        let (_, out, _) = run_stdin(&["--list"], "Title\n", false);
        assert!(out.ends_with("No data rows found.\n"));
        let (_, out, _) = run_stdin(&["--list", "--filter", "År>3000"], SONGS, false);
        assert!(out.ends_with("No entries matched your filter.\n"));
    }

    #[test]
    fn list_title_describes_the_filters() {
        let (_, out, _) = run_stdin(
            &["--list", "--filter", "År>2000", "--filter", "Title!=x"],
            SONGS,
            false,
        );
        assert!(out.contains(
            "filtered where År > '2000' AND Title != 'x'\nNumber of entries: 1\n1. 夜に駆ける\n"
        ));
    }

    #[test]
    fn random_mode_describes_the_pick() {
        let (code, out, _) = run_stdin(&["-c", "Title,År"], "Title,År\nHey Jude,1968\n", false);
        assert_eq!(code.unwrap(), 0);
        assert!(
            out.ends_with("Random entry (from column(s) 'Title, År' in stdin): Hey Jude\t1968\n")
        );
    }

    #[test]
    fn random_mode_with_no_rows() {
        let (_, out, _) = run_stdin(&[], "Title\n", false);
        assert!(out.ends_with("No data rows found.\n"));
        let (_, out, _) = run_stdin(&["--raw"], "Title\n", false);
        assert_eq!(out, "");
    }

    #[test]
    fn malformed_records_are_skipped_with_exit_1_in_every_mode() {
        let bad = "A\n1\n2,3\n";
        for argv in [&["--list"][..], &["--list", "--raw"], &[]] {
            let (code, out, err) = run_stdin(argv, bad, false);
            assert_eq!(code.unwrap(), 1, "{argv:?}");
            assert!(out.contains('1'), "{argv:?}: {out}");
            assert!(err.contains("Warning: Skipping malformed record in 'stdin' at line 3"));
            assert!(
                err.ends_with("Error: 1 malformed record(s) skipped; the output is incomplete.\n")
            );
        }
    }

    #[test]
    fn read_errors_stop_the_run_in_every_mode() {
        for argv in [&["--list"][..], &["--list", "--raw"], &[]] {
            let args =
                Args::try_parse_from(std::iter::once("csvpeek-rs").chain(argv.iter().copied()))
                    .unwrap();
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let input = crate::test_support::broken_after("Header,Second\n");
            let result = execute(&args, input, false, 0, &mut out, &mut err);
            assert!(
                format!("{:#}", result.unwrap_err()).contains("disk gone"),
                "{argv:?}"
            );
        }
    }

    #[test]
    fn failed_skip_summary_is_passed_up() {
        let result = run_failing(&["--list"], "A\n1\n2,3\n", false, "malformed record(s)");
        assert!(result.is_err());
    }

    #[test]
    fn unreadable_directory_file_is_counted_and_exits_1() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.csv"), "A\n1\n").unwrap();
        let locked = dir.path().join("b.csv");
        std::fs::write(&locked, "A\n2\n").unwrap();
        // False for the superuser, who can read the file: then nothing is lost.
        let lost = crate::test_support::lock(&locked);
        let path = dir.path().to_str().unwrap();
        // The lost file counts whether records are read or only the headers.
        for (mode, shown) in [(&["--list", "--raw"][..], "1\n"), (&["--headers"], "A\n")] {
            let mut argv = vec!["csvpeek-rs", "-d", path];
            argv.extend_from_slice(mode);
            let args = Args::try_parse_from(argv).unwrap();
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = execute(&args, Box::new(io::empty()), false, 0, &mut out, &mut err).unwrap();
            let err = String::from_utf8(err).unwrap();
            assert_eq!(code, u8::from(lost), "{mode:?}");
            assert!(out.starts_with(shown.as_bytes()), "{mode:?}");
            let warning = "Warning: Could not read CSV file '";
            assert_eq!(err.contains(warning), lost, "{err}");
            let summary = "Error: 1 unreadable file(s) skipped; the output is incomplete.\n";
            assert_eq!(err.ends_with(summary), lost, "{err}");
        }
        let failed = run_failing(&["-d", path, "--list"], "", false, "unreadable file(s)");
        assert_eq!(failed.is_err(), lost);
    }

    #[test]
    fn directory_input_is_read_through_run() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.csv"), SONGS).unwrap();
        let path = dir.path().to_str().unwrap();
        let (code, out, _) = run_with(&["-d", path, "--list", "--raw", "-c", "År"]);
        assert_eq!(code.unwrap(), 0);
        assert_eq!(out, "1968\n2019\n");
    }

    #[test]
    fn file_input_in_raw_mode_filters_rows_quietly() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.csv");
        std::fs::write(&path, SONGS).unwrap();
        let path = path.to_str().unwrap();
        let (code, out, _) = run_with(&["-f", path, "--list", "--raw", "--filter", "År<2000"]);
        assert_eq!(code.unwrap(), 0);
        assert_eq!(out, "Hey Jude\n");
    }

    #[test]
    fn unknown_columns_are_errors() {
        let (code, _, _) = run_stdin(&["-c", "Nope"], SONGS, false);
        assert!(code.unwrap_err().to_string().contains("'Nope' not found"));
        let (code, _, _) = run_stdin(&["--list", "--filter", "Nope=1"], SONGS, false);
        assert!(code.unwrap_err().to_string().contains("'Nope' not found"));
    }

    #[test]
    fn missing_file_is_an_error() {
        let (code, _, _) = run_with(&["-f", "/nonexistent/x.csv"]);
        assert!(format!("{:#}", code.unwrap_err()).contains("Could not open"));
    }

    fn run_failing(argv: &[&str], stdin: &str, terminal: bool, needle: &'static str) -> Result<u8> {
        let args = Args::try_parse_from(std::iter::once("csvpeek-rs").chain(argv.iter().copied()))
            .unwrap();
        let (mut out, mut err) = (FailOn::new(needle), FailOn::new(needle));
        let input = Box::new(io::Cursor::new(stdin.to_string()));
        execute(&args, input, terminal, 0, &mut out, &mut err)
    }

    #[test]
    fn every_output_line_passes_write_errors_up() {
        const ONE: &str = "Title,År\nHey Jude,1968\n";
        let cases: [(&[&str], &str, bool, &'static str); 15] = [
            (&[], "", true, "Usage"),
            (&[], "", true, "No input source"),
            (&["-f", "-"], ONE, true, "Reading CSV data"),
            (&[], ONE, false, "No input file specified"),
            (&["-f", "-", "--headers"], ONE, false, "Title"),
            (&["--list", "--raw"], ONE, false, "Hey"),
            (&["--list", "--filter", "År>5000"], ONE, false, "No entries"),
            (&["--list"], "T\n", false, "No data"),
            (&["--list", "--filter", "År>1"], ONE, false, "List from"),
            (
                &["--list", "--filter", "År>1"],
                ONE,
                false,
                "filtered where",
            ),
            (&["--list"], ONE, false, "Number of entries"),
            (&[], ONE, false, "Random entry"),
            (&[], "T\n", false, "No data"),
            (&["--raw"], ONE, false, "Hey"),
            (&["--list"], ONE, false, "1. Hey"),
        ];
        for (argv, stdin, terminal, needle) in cases {
            let result = run_failing(argv, stdin, terminal, needle);
            assert!(result.is_err(), "{needle} {argv:?}");
        }
    }

    #[test]
    fn failed_flush_after_help_is_passed_up() {
        let args = Args::try_parse_from(["csvpeek-rs"]).unwrap();
        let (mut out, mut err) = (FailOn::failing_flush(), Vec::new());
        let input = Box::new(io::Cursor::new(String::new()));
        assert!(execute(&args, input, true, 0, &mut out, &mut err).is_err());
    }

    #[test]
    fn failed_reading_file_announcement_is_passed_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.csv");
        std::fs::write(&path, "A\n1\n").unwrap();
        let path = path.to_str().unwrap();
        assert!(run_failing(&["-f", path], "", false, "Reading CSV file").is_err());
    }

    #[test]
    fn no_input_on_terminal_prints_help_and_exits_1() {
        let (code, out, err) = run_with(&[]);
        assert_eq!(code.unwrap(), 1);
        assert!(out.contains("Usage:"));
        assert!(err.contains("No input source specified"));
    }

    fn code_for(result: Result<u8>, flushed: io::Result<()>) -> (u8, String) {
        let mut err = Vec::new();
        let code = exit_code(result, flushed, &mut err);
        (code, String::from_utf8(err).unwrap())
    }

    fn pipe() -> io::Error {
        io::Error::from(io::ErrorKind::BrokenPipe)
    }

    #[test]
    fn exit_code_passes_through_success_and_run_codes() {
        assert_eq!(code_for(Ok(0), Ok(())), (0, String::new()));
        assert_eq!(code_for(Ok(1), Ok(())), (1, String::new()));
    }

    #[test]
    fn exit_code_reports_errors_with_their_cause_chain() {
        let e = anyhow::anyhow!("inner").context("outer");
        assert_eq!(
            code_for(Err(e), Ok(())),
            (1, "Error: outer: inner\n".into())
        );
    }

    #[test]
    fn stderr_adapter_renames_only_a_closed_pipe() {
        let mut pipe = FailOn::failing_flush();
        let mut stderr = Stderr(&mut pipe);
        stderr.write_all(b"kept").unwrap();
        let flush = stderr.flush().unwrap_err();
        assert_eq!(flush.kind(), io::ErrorKind::Other);
        assert!(flush.to_string().starts_with("stderr: "), "{flush}");
        assert_eq!(pipe.written, b"kept");

        let mut full = FullDisk;
        let mut stderr = Stderr(&mut full);
        let error = stderr.write_all(b"x").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        stderr.flush().unwrap();
    }

    #[test]
    fn closed_stderr_is_not_a_normal_end() {
        // A closed stdout ends the run normally; a closed stderr must not.
        let cases: [(&[&str], &str, bool, &'static str); 3] = [
            (
                &["--list", "--raw"],
                "A\n1\n2,3\n",
                false,
                "malformed record(s)",
            ),
            (&[], "", true, "No input source"),
            (&["-f", "-", "--headers"], "A\n", false, "never written"),
        ];
        for (argv, stdin, terminal, needle) in cases {
            let args =
                Args::try_parse_from(std::iter::once("csvpeek-rs").chain(argv.iter().copied()))
                    .unwrap();
            let (mut out, mut err) = (Vec::new(), FailOn::new(needle));
            let input = Box::new(io::Cursor::new(stdin.to_string()));
            let result = execute(&args, input, terminal, 0, &mut out, &mut err);
            let expected = if needle == "never written" { 0 } else { 1 };
            assert_eq!(
                exit_code(result, Ok(()), &mut Vec::new()),
                expected,
                "{needle}"
            );
        }
    }

    #[test]
    fn exit_code_treats_broken_pipe_as_success() {
        assert_eq!(
            code_for(Err(pipe().into()), Err(pipe())),
            (0, String::new())
        );
        assert_eq!(code_for(Ok(0), Err(pipe())), (0, String::new()));
    }

    #[test]
    fn exit_code_reports_a_failed_flush() {
        let disk_full = io::Error::other("disk full");
        assert_eq!(
            code_for(Ok(0), Err(disk_full)),
            (1, "Error: disk full\n".into())
        );
        let disk_full = io::Error::other("disk full");
        assert_eq!(code_for(Ok(1), Err(disk_full)), (1, String::new()));
    }

    #[test]
    fn broken_pipe_is_detected_through_context() {
        let e = anyhow::Error::from(io::Error::from(io::ErrorKind::BrokenPipe)).context("writing");
        assert!(is_broken_pipe(&e));
        assert!(!is_broken_pipe(&anyhow::anyhow!("other")));
    }

    /// The whole program, from its arguments to its exit code.
    fn program(
        argv: &[&str],
        stdin: &'static str,
        seed: u64,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> u8 {
        let args = std::iter::once("csvpeek-rs").chain(argv.iter().copied());
        run(
            args.map(OsString::from).collect(),
            Streams {
                stdin: Box::new(stdin.as_bytes()),
                stdin_is_terminal: false,
                stdout: out,
                stdout_is_terminal: false,
                stderr: err,
                seed,
            },
        )
    }

    #[test]
    fn help_and_version_go_to_stdout_and_usage_errors_to_stderr() {
        let version = concat!("csvpeek-rs ", env!("CARGO_PKG_VERSION"), "\n");
        for (argv, code, stdout, stderr) in [
            (&["--version"][..], 0, version, ""),
            (&["--help"], 0, "Usage: csvpeek-rs", ""),
            (&["--nope"], 2, "", "unexpected argument '--nope'"),
            (&["--list", "--raw"], 0, "1\n", ""),
        ] {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            assert_eq!(
                program(argv, "A\n1\n", 0, &mut out, &mut err),
                code,
                "{argv:?}"
            );
            let (out, err) = (
                String::from_utf8(out).unwrap(),
                String::from_utf8(err).unwrap(),
            );
            assert!(
                out.contains(stdout) && err.contains(stderr),
                "{argv:?}: {out}{err}"
            );
            assert_eq!(
                (out.is_empty(), err.is_empty()),
                (stdout.is_empty(), stderr.is_empty())
            );
        }
    }

    #[test]
    fn a_failed_write_is_reported_whatever_was_written() {
        for argv in [&["--help"][..], &["--list", "--raw"]] {
            let (mut out, mut err) = (FullDisk, Vec::new());
            assert_eq!(
                program(argv, "A\n1\n", 0, &mut out, &mut err),
                1,
                "{argv:?}"
            );
            let err = String::from_utf8(err).unwrap();
            assert!(err.starts_with("Error: "), "{argv:?}: {err}");
            // A closed pipe is a normal end.
            let mut out = FailOn::new("");
            assert_eq!(
                program(argv, "A\n1\n", 0, &mut out, &mut Vec::new()),
                0,
                "{argv:?}"
            );
        }
        // The exit code of a usage error does not depend on whether it can be shown.
        assert_eq!(
            program(&["--nope"], "", 0, &mut Vec::new(), &mut FailOn::new("")),
            2
        );
    }

    #[test]
    fn the_seed_decides_the_random_row_and_every_row_is_as_likely() {
        const ROWS: usize = 4;
        const SEEDS: u64 = 1000;
        let mut hits = [0u32; ROWS];
        for seed in 0..SEEDS {
            let pick = || {
                let mut out = Vec::new();
                program(
                    &["--raw"],
                    "N\n0\n1\n2\n3\n",
                    seed,
                    &mut out,
                    &mut Vec::new(),
                );
                String::from_utf8(out).unwrap()
            };
            let row = pick();
            assert_eq!(row, pick(), "seed {seed}");
            hits[row.trim().parse::<usize>().unwrap()] += 1;
        }
        // 250 are expected of each; six standard deviations are 82.
        assert!(hits.iter().all(|n| (168..=332).contains(n)), "{hits:?}");
    }
}
