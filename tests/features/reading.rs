//! Feature: reading CSV data and showing it.
//!
//! Matrix: source (file, `-f -`, piped stdin, directory) x encoding (UTF-8,
//! UTF-8 with BOM, UTF-16LE with BOM, windows-1251) x mode (numbered list, raw
//! list, numbered random, raw random, headers) x columns (default, caseless
//! single, spaced multi, unknown) x filter (none, caseless equality, numeric,
//! both). Every combination runs the binary and is checked against `expect`,
//! including the invalid ones (usage errors, unknown column).

use crate::common::{bin, SCRIPTS};
use encoding_rs::Encoding;
use std::fs;
use tempfile::tempdir;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    File,
    StdinExplicit,
    StdinPiped,
    Directory,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Enc {
    Utf8,
    Utf8Bom,
    Utf16LeBom,
    Windows1251,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    ListNumbered,
    ListRaw,
    RandomNumbered,
    RandomRaw,
    Headers,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Columns {
    Default,
    SingleCaseless,
    MultiSpaced,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Filter {
    None,
    CaselessEq,
    Numeric,
    Both,
}

const MODES: [Mode; 5] = [
    Mode::ListNumbered,
    Mode::ListRaw,
    Mode::RandomNumbered,
    Mode::RandomRaw,
    Mode::Headers,
];
const COLUMNS: [Columns; 4] = [
    Columns::Default,
    Columns::SingleCaseless,
    Columns::MultiSpaced,
    Columns::Unknown,
];
const FILTERS: [Filter; 4] = [
    Filter::None,
    Filter::CaselessEq,
    Filter::Numeric,
    Filter::Both,
];
const YEAR_FROM: u32 = 1996;
const HEADERS: [&str; 3] = ["Script", "Word", "Year"];

type Row = [String; 3];

/// Extra Cyrillic rows so single-byte Cyrillic encodings get a real data set.
const CYRILLIC: [(&str, &str, &str); 4] = [
    ("Russian", "Москва", "МОСКВА"),
    ("Bulgarian", "София", "СОФИЯ"),
    ("Ukrainian", "Київ", "КИЇВ"),
    ("Serbian", "Београд", "БЕОГРАД"),
];

/// The data rows this encoding can represent: (script, word, year).
fn rows(enc: Enc) -> Vec<Row> {
    SCRIPTS
        .iter()
        .chain(CYRILLIC.iter())
        .enumerate()
        .map(|(i, (script, word, _))| {
            [
                script.to_string(),
                word.to_string(),
                (1990 + i as u32).to_string(),
            ]
        })
        .filter(|row| enc != Enc::Windows1251 || !windows_1251().encode(&row.join(",")).2)
        .collect()
}

fn windows_1251() -> &'static Encoding {
    Encoding::for_label(b"windows-1251").unwrap()
}

fn csv_text(rows: &[Row]) -> String {
    let mut text = format!("{}\n", HEADERS.join(","));
    for row in rows {
        text.push_str(&format!("{}\n", row.join(",")));
    }
    text
}

fn encode(enc: Enc, text: &str) -> Vec<u8> {
    match enc {
        Enc::Utf8 => text.as_bytes().to_vec(),
        Enc::Utf8Bom => [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat(),
        Enc::Utf16LeBom => std::iter::once(0xFEFF)
            .chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect(),
        Enc::Windows1251 => windows_1251().encode(text).0.into_owned(),
    }
}

struct Case {
    source: Source,
    enc: Enc,
    mode: Mode,
    columns: Columns,
    filter: Filter,
}

struct Outcome {
    code: i32,
    stdout: String,
    stderr: String,
}

/// What the binary must print for one combination.
enum Expect {
    /// Exit code, exact stdout, exact stderr.
    Exact(i32, String, String),
    /// Exit 0, stdout is `prefix` plus exactly one of `choices`, exact stderr.
    OneOf(String, Vec<String>, String),
    /// Usage error: exit 2 and stderr containing the text.
    Usage(&'static str),
}

const STRAY_WARNING: &str =
    "Warning: Headers in file './00_notes.csv' do not match main headers. Skipping records from this file.\n";

fn expect(case: &Case, rows: &[Row]) -> Expect {
    let filtered = case.filter != Filter::None;
    if case.mode == Mode::Headers && (case.columns != Columns::Default || filtered) {
        return Expect::Usage("cannot be used with");
    }
    if matches!(case.mode, Mode::RandomNumbered | Mode::RandomRaw) && filtered {
        return Expect::Usage("required arguments were not provided");
    }

    let raw = matches!(case.mode, Mode::ListRaw | Mode::RandomRaw);
    let quiet = raw || case.mode == Mode::Headers;
    let warnings = if case.source == Source::Directory {
        STRAY_WARNING
    } else {
        ""
    };
    let prefix = if quiet {
        String::new()
    } else {
        match case.source {
            Source::File => "Reading CSV file: data.csv\n".to_string(),
            Source::StdinExplicit => String::new(),
            Source::StdinPiped => {
                "No input file specified, reading CSV data from piped stdin...\n".to_string()
            }
            Source::Directory => "Main headers: Script, Word, Year\n\
                Processing file for data: ./00_notes.csv\n\
                Processing file for data: ./part1.csv\n\
                Processing file for data: ./part2.CSV\n"
                .to_string(),
        }
    };

    if case.mode == Mode::Headers {
        return Expect::Exact(0, "Script\nWord\nYear\n".into(), warnings.into());
    }

    let (names, indices): (Vec<&str>, Vec<usize>) = match case.columns {
        Columns::Default => (vec!["Script"], vec![0]),
        Columns::SingleCaseless => (vec!["Word"], vec![1]),
        Columns::MultiSpaced => (vec!["Year", "Script"], vec![2, 0]),
        Columns::Unknown => {
            let error = "Error: Specified display column 'Nope' not found in CSV headers: [\"Script\", \"Word\", \"Year\"]\n";
            return Expect::Exact(1, prefix, format!("{warnings}{error}"));
        }
    };
    let fields = |row: &Row| {
        indices
            .iter()
            .map(|&i| row[i].as_str())
            .collect::<Vec<_>>()
            .join("\t")
    };
    let source_name = match case.source {
        Source::File => "file 'data.csv'",
        Source::Directory => "directory '.'",
        _ => "stdin",
    };

    match case.mode {
        Mode::RandomRaw => Expect::OneOf(
            String::new(),
            rows.iter().map(|r| format!("{}\n", fields(r))).collect(),
            warnings.into(),
        ),
        Mode::RandomNumbered => Expect::OneOf(
            prefix,
            rows.iter()
                .map(|r| {
                    format!(
                        "Random entry (from column(s) '{}' in {source_name}): {}\n",
                        names.join(", "),
                        fields(r)
                    )
                })
                .collect(),
            warnings.into(),
        ),
        _ => {
            let wanted_word = |r: &Row| r[1] == "привет";
            let recent = |r: &Row| r[2].parse::<u32>().unwrap() >= YEAR_FROM;
            let matched: Vec<&Row> = rows
                .iter()
                .filter(|r| match case.filter {
                    Filter::None => true,
                    Filter::CaselessEq => wanted_word(r),
                    Filter::Numeric => recent(r),
                    Filter::Both => wanted_word(r) && recent(r),
                })
                .collect();
            if case.mode == Mode::ListRaw {
                let out: String = matched.iter().map(|r| format!("{}\n", fields(r))).collect();
                return Expect::Exact(0, out, warnings.into());
            }
            if matched.is_empty() {
                return Expect::Exact(
                    0,
                    format!("{prefix}No entries matched your filter.\n"),
                    warnings.into(),
                );
            }
            let description = match case.filter {
                Filter::None => String::new(),
                Filter::CaselessEq => " filtered where word = 'ПРИВЕТ'".into(),
                Filter::Numeric => format!(" filtered where Year >= '{YEAR_FROM}'"),
                Filter::Both => {
                    format!(" filtered where word = 'ПРИВЕТ' AND Year >= '{YEAR_FROM}'")
                }
            };
            let mut out = format!(
                "{prefix}List from {source_name} (displaying column(s): {}){description}\nNumber of entries: {}\n",
                names.join(", "),
                matched.len()
            );
            for (n, row) in matched.iter().enumerate() {
                out.push_str(&format!("{}. {}\n", n + 1, fields(row)));
            }
            Expect::Exact(0, out, warnings.into())
        }
    }
}

fn run(case: &Case, rows: &[Row]) -> Outcome {
    let dir = tempdir().unwrap();
    let mut cmd = bin();
    cmd.current_dir(dir.path());
    let data = encode(case.enc, &csv_text(rows));
    match case.source {
        Source::File => {
            fs::write(dir.path().join("data.csv"), &data).unwrap();
            cmd.args(["-f", "data.csv"]);
        }
        Source::StdinExplicit => {
            cmd.args(["-f", "-"]).write_stdin(data);
        }
        Source::StdinPiped => {
            cmd.write_stdin(data);
        }
        Source::Directory => {
            let half = rows.len() / 2;
            fs::write(
                dir.path().join("00_notes.csv"),
                encode(case.enc, "Note\nx\n"),
            )
            .unwrap();
            fs::write(
                dir.path().join("part1.csv"),
                encode(case.enc, &csv_text(&rows[..half])),
            )
            .unwrap();
            fs::write(
                dir.path().join("part2.CSV"),
                encode(case.enc, &csv_text(&rows[half..])),
            )
            .unwrap();
            cmd.args(["-d", "."]);
        }
    }
    if case.enc == Enc::Windows1251 {
        cmd.args(["--encoding", "windows-1251"]);
    }
    match case.mode {
        Mode::ListNumbered => cmd.arg("--list"),
        Mode::ListRaw => cmd.args(["--list", "--raw"]),
        Mode::RandomNumbered => &mut cmd,
        Mode::RandomRaw => cmd.arg("--raw"),
        Mode::Headers => cmd.arg("--headers"),
    };
    match case.columns {
        Columns::Default => &mut cmd,
        Columns::SingleCaseless => cmd.args(["-c", "WORD"]),
        Columns::MultiSpaced => cmd.args(["-c", " year , Script "]),
        Columns::Unknown => cmd.args(["-c", "Nope"]),
    };
    let year = format!("Year>={YEAR_FROM}");
    match case.filter {
        Filter::None => &mut cmd,
        Filter::CaselessEq => cmd.args(["--filter", "word=ПРИВЕТ"]),
        Filter::Numeric => cmd.args(["--filter", &year]),
        Filter::Both => cmd.args(["--filter", "word=ПРИВЕТ", "--filter", &year]),
    };
    let output = cmd.output().unwrap();
    Outcome {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

fn check(case: &Case, rows: &[Row]) {
    let got = run(case, rows);
    let at = format!(
        "{:?}/{:?}/{:?}/{:?}/{:?}",
        case.source, case.enc, case.mode, case.columns, case.filter
    );
    match expect(case, rows) {
        Expect::Exact(code, stdout, stderr) => {
            assert_eq!(got.stdout, stdout, "stdout at {at}");
            assert_eq!(got.stderr, stderr, "stderr at {at}");
            assert_eq!(got.code, code, "exit code at {at}");
        }
        Expect::OneOf(prefix, choices, stderr) => {
            let picked = got
                .stdout
                .strip_prefix(&prefix)
                .unwrap_or_else(|| panic!("prefix at {at}: {}", got.stdout));
            assert!(
                choices.iter().any(|c| c == picked),
                "pick {picked:?} at {at}"
            );
            assert_eq!(got.stderr, stderr, "stderr at {at}");
            assert_eq!(got.code, 0, "exit code at {at}");
        }
        Expect::Usage(text) => {
            assert_eq!(got.code, 2, "exit code at {at}");
            assert!(got.stderr.contains(text), "stderr at {at}: {}", got.stderr);
            assert_eq!(got.stdout, "", "stdout at {at}");
        }
    }
}

/// Runs every mode x columns x filter combination for one source and encoding.
fn matrix(source: Source, enc: Enc) {
    let rows = rows(enc);
    assert!(rows.len() >= 4, "{enc:?}: too few rows to test");
    assert!(
        rows.iter().any(|r| r[1] == "привет"),
        "{enc:?}: Cyrillic row missing"
    );
    let mut runs = 0;
    for mode in MODES {
        for columns in COLUMNS {
            for filter in FILTERS {
                check(
                    &Case {
                        source,
                        enc,
                        mode,
                        columns,
                        filter,
                    },
                    &rows,
                );
                runs += 1;
            }
        }
    }
    assert_eq!(runs, MODES.len() * COLUMNS.len() * FILTERS.len());
}

macro_rules! matrix_tests {
    ($($name:ident: $source:ident, $enc:ident;)*) => {
        $(#[test] fn $name() { matrix(Source::$source, Enc::$enc); })*
    };
}

matrix_tests! {
    file_utf8: File, Utf8;
    file_utf8_bom: File, Utf8Bom;
    file_utf16le_bom: File, Utf16LeBom;
    file_windows_1251: File, Windows1251;
    stdin_explicit_utf8: StdinExplicit, Utf8;
    stdin_explicit_utf8_bom: StdinExplicit, Utf8Bom;
    stdin_explicit_utf16le_bom: StdinExplicit, Utf16LeBom;
    stdin_explicit_windows_1251: StdinExplicit, Windows1251;
    stdin_piped_utf8: StdinPiped, Utf8;
    stdin_piped_utf8_bom: StdinPiped, Utf8Bom;
    stdin_piped_utf16le_bom: StdinPiped, Utf16LeBom;
    stdin_piped_windows_1251: StdinPiped, Windows1251;
    directory_utf8: Directory, Utf8;
    directory_utf8_bom: Directory, Utf8Bom;
    directory_utf16le_bom: Directory, Utf16LeBom;
    directory_windows_1251: Directory, Windows1251;
}

#[test]
fn missing_input_file_is_an_error() {
    let dir = tempdir().unwrap();
    bin()
        .current_dir(dir.path())
        .args(["-f", "absent.csv", "--list"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("Could not open 'absent.csv'"));
}
