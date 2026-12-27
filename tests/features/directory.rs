//! Directory and input robustness: no data may be dropped silently.

use crate::common::{bin, lock, native, write};
use predicates::prelude::*;
use std::io::{BufRead, BufReader, Read};
use std::process::Stdio;
use tempfile::tempdir;

#[test]
fn malformed_row_is_skipped_with_a_warning_and_exit_1() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.csv", "A\n1\n");
    write(dir.path(), "v.csv", "A\n5\n6,7\n8\n");
    bin()
        .current_dir(dir.path())
        .args(["-d", ".", "--list", "--raw"])
        .assert()
        .code(1)
        .stdout("1\n5\n8\n")
        .stderr(
            predicate::str::contains(native(
                "Warning: Skipping malformed record in './v.csv' at line 3",
            ))
            .and(predicate::str::contains("1 malformed record(s) skipped")),
        );
}

#[test]
fn malformed_row_in_single_file_keeps_later_rows() {
    let dir = tempdir().unwrap();
    write(dir.path(), "x.csv", "Город\nМосква\n\"a\",\"b\"\nКиев\n");
    bin()
        .current_dir(dir.path())
        .args(["-f", "x.csv", "--list"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "Number of entries: 2\n1. Москва\n2. Киев\n",
        ))
        .stderr(predicate::str::contains("at line 3"));
}

#[test]
fn malformed_row_in_random_mode_is_reported() {
    let dir = tempdir().unwrap();
    write(dir.path(), "x.csv", "A\n1\n2,3\n");
    bin()
        .current_dir(dir.path())
        .args(["-f", "x.csv", "--raw"])
        .assert()
        .code(1)
        .stdout("1\n")
        .stderr(predicate::str::contains("1 malformed record(s) skipped"));
}

#[test]
fn uppercase_csv_extensions_are_included() {
    let dir = tempdir().unwrap();
    write(dir.path(), "x.csv", "A\n1\n");
    write(dir.path(), "Y.CSV", "A\n2\n");
    write(dir.path(), "z.Csv", "A\n3\n");
    write(dir.path(), "notes.txt", "A\n4\n");
    bin()
        .current_dir(dir.path())
        .args(["-d", ".", "--list", "--raw"])
        .assert()
        .success()
        .stdout("2\n1\n3\n");
}

#[test]
fn most_common_headers_win_over_a_stray_first_file() {
    let dir = tempdir().unwrap();
    write(dir.path(), "00_readme.csv", "Note\nsummary\n");
    write(dir.path(), "data1.csv", "A\n1\n");
    write(dir.path(), "data2.csv", "A\n2\n");
    write(dir.path(), "data3.csv", "A\n3\n");
    bin()
        .current_dir(dir.path())
        .args(["-d", ".", "--list", "--raw"])
        .assert()
        .success()
        .stdout("1\n2\n3\n")
        .stderr(predicate::str::contains(native(
            "Warning: Headers in file './00_readme.csv' do not match main headers",
        )));
}

#[test]
fn header_tie_is_broken_by_sort_order() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.csv", "X\nx\n");
    write(dir.path(), "b.csv", "Y\ny\n");
    bin()
        .current_dir(dir.path())
        .args(["-d", ".", "--list", "--raw"])
        .assert()
        .success()
        .stdout("x\n");
}

#[test]
fn main_header_file_overrides_the_majority() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.csv", "A\n1\n");
    write(dir.path(), "b.csv", "A\n2\n");
    write(dir.path(), "c.csv", "C\n3\n");
    bin()
        .current_dir(dir.path())
        .args(["-d", ".", "-m", "c.csv", "--list", "--raw"])
        .assert()
        .success()
        .stdout("3\n");
}

#[test]
fn file_and_directory_together_are_rejected() {
    let dir = tempdir().unwrap();
    write(dir.path(), "n.csv", "A\n1\n");
    bin()
        .current_dir(dir.path())
        .args(["-f", "n.csv", "-d", ".", "--list"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn spaces_around_fields_and_column_names_are_ignored() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "s.csv",
        "Title, Genre ,年\nA, Rock ,2001\nB,Rock,2002\n C ,Pop, 2003\n",
    );
    bin()
        .current_dir(dir.path())
        .args([
            "-f",
            "s.csv",
            "--list",
            "--raw",
            "-c",
            "Title, 年",
            "--filter",
            "Genre=Rock",
        ])
        .assert()
        .success()
        .stdout("A\t2001\nB\t2002\n");
}

// ---------------------------------------------------------------------------
// Matrix: extension case of the data files x position of a stray file with other
// headers x --main-header-file choice x a malformed row in the second data file x
// an unreadable file x output mode.

#[derive(Clone, Copy, Debug)]
enum Main {
    Majority,
    DataFile,
    StrayFile,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Output {
    Random,
    RandomRaw,
    Numbered,
    RawList,
    Headers,
}

#[test]
fn every_directory_layout_combination() {
    let probe = tempdir().unwrap();
    write(probe.path(), "probe", "");
    let can_lock = lock(&probe.path().join("probe"));
    let mut runs = 0;
    for ext in ["csv", "CSV", "Csv"] {
        for stray in ["00_stray.csv", "zz_stray.csv"] {
            for main in [Main::Majority, Main::DataFile, Main::StrayFile] {
                for malformed in [false, true] {
                    for locked in [false, true] {
                        for output in [
                            Output::Random,
                            Output::RandomRaw,
                            Output::Numbered,
                            Output::RawList,
                            Output::Headers,
                        ] {
                            // The superuser can read every file.
                            if locked && !can_lock {
                                continue;
                            }
                            directory_case(ext, stray, main, malformed, locked, output);
                            runs += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(runs, if can_lock { 360 } else { 180 });
}

fn directory_case(
    ext: &str,
    stray: &str,
    main: Main,
    malformed: bool,
    locked: bool,
    output: Output,
) {
    let dir = tempdir().unwrap();
    let (d1, d2) = (format!("d1.{ext}"), format!("d2.{ext}"));
    write(dir.path(), &d1, "A,B\nα,1\nβ,2\n");
    let body = if malformed {
        "A,B\nγ,3\n9,9,9\nδ,4\n"
    } else {
        "A,B\nγ,3\nδ,4\n"
    };
    write(dir.path(), &d2, body);
    write(dir.path(), stray, "Z\nz\n");
    let mut files = vec![d1.as_str(), d2.as_str(), stray];
    if locked {
        write(dir.path(), "c_locked.csv", "A,B\nlost,0\n");
        lock(&dir.path().join("c_locked.csv"));
        files.push("c_locked.csv");
    }
    files.sort();

    let main_file = match main {
        Main::Majority => None,
        Main::DataFile => Some(d1.as_str()),
        Main::StrayFile => Some(stray),
    };
    let mut cmd = bin();
    cmd.current_dir(dir.path()).args(["-d", "."]);
    match output {
        Output::Random => &mut cmd,
        Output::RandomRaw => cmd.arg("--raw"),
        Output::Numbered => cmd.arg("--list"),
        Output::RawList => cmd.args(["--list", "--raw"]),
        Output::Headers => cmd.arg("--headers"),
    };
    if let Some(name) = main_file {
        cmd.args(["-m", name]);
    }
    let out = cmd.output().unwrap();
    let (stdout, stderr) = (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    );
    let at =
        format!("{ext}/{stray}/{main:?}/malformed={malformed}/locked={locked}/output={output:?}");
    let skipped = |name: &str| {
        format!("Warning: Headers in file './{name}' do not match main headers. Skipping records from this file.\n")
    };

    // What the main headers select: the stray file alone, or the two data files.
    let (mismatched, headers, rows): (String, &[&str], &[&str]) = match main {
        Main::StrayFile => (skipped(&d1) + &skipped(&d2), &["Z"], &["z"]),
        _ => (skipped(stray), &["A", "B"], &["α", "β", "γ", "δ"]),
    };

    // The progress lines name the chosen headers and every file, in sorted order.
    let mut progress = String::new();
    if let Some(name) = main_file {
        progress.push_str(&format!(
            "Attempting to set main headers from specified file: ./{name}\n"
        ));
    }
    progress.push_str(&format!("Main headers: {}\n", headers.join(", ")));
    for name in files {
        progress.push_str(&format!("Processing file for data: ./{name}\n"));
    }
    let progress = native(&progress);
    let random = |before: &str| -> Vec<String> {
        rows.iter().map(|row| format!("{before}{row}\n")).collect()
    };
    let choices = match output {
        Output::Random => random(&format!(
            "{progress}Random entry (from column(s) '{}' in directory '.'): ",
            headers[0]
        )),
        Output::RandomRaw => random(""),
        Output::RawList => vec![random("").concat()],
        Output::Headers => vec![format!("{}\n", headers.join("\n"))],
        Output::Numbered => {
            let mut text = format!(
                "{progress}List from directory '.' (displaying column(s): {})\n\
                 Number of entries: {}\n",
                headers[0],
                rows.len()
            );
            for (n, row) in rows.iter().enumerate() {
                text.push_str(&format!("{}. {row}\n", n + 1));
            }
            vec![text]
        }
    };
    assert!(
        choices.contains(&stdout),
        "{at}: {stdout}\nnot in {choices:#?}"
    );

    // Order on stderr: header mismatches found while scanning, then each unreadable
    // file, then each malformed record as the stream reaches it, then one summary
    // line per kind. An unreadable file is lost data in every mode, --headers too.
    // The malformed row is only met when the records of the data files are read.
    let bad_record = malformed && output != Output::Headers && !matches!(main, Main::StrayFile);
    let mut expected = mismatched;
    if locked {
        expected.push_str(
            "Warning: Could not read CSV file './c_locked.csv': Could not open './c_locked.csv': \
             Permission denied (os error 13). Skipping.\n",
        );
    }
    if bad_record {
        expected.push_str(&format!(
            "Warning: Skipping malformed record in './{d2}' at line 3: found 3 field(s), expected 2.\n"
        ));
    }
    if locked {
        expected.push_str("Error: 1 unreadable file(s) skipped; the output is incomplete.\n");
    }
    if bad_record {
        expected.push_str("Error: 1 malformed record(s) skipped; the output is incomplete.\n");
    }
    assert_eq!(stderr, native(&expected), "{at}");
    assert_eq!(
        out.status.code(),
        Some(if bad_record || locked { 1 } else { 0 }),
        "{at}"
    );
}

/// The header rows are read first and the records later, so a file can go away in
/// between. The first file is larger than the pipe, so the program waits there until
/// this test has removed the second one.
#[test]
fn a_file_that_vanishes_after_the_header_scan_is_lost_data() {
    const LINES: usize = 200_000;
    let dir = tempdir().unwrap();
    write(dir.path(), "a.csv", format!("A\n{}", "row\n".repeat(LINES)));
    write(dir.path(), "b.csv", "A\nlost\n");
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_csvpeek-rs"))
        .current_dir(dir.path())
        .args(["-d", ".", "--list", "--raw"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut text = String::new();
    stdout.read_line(&mut text).unwrap();
    std::fs::remove_file(dir.path().join("b.csv")).unwrap();
    stdout.read_to_string(&mut text).unwrap();
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(text == "row\n".repeat(LINES), "{} bytes", text.len());
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.starts_with(&native(
            "Warning: Could not read CSV file './b.csv': Could not open './b.csv'"
        )),
        "{stderr}"
    );
    assert!(
        stderr.ends_with("Error: 1 unreadable file(s) skipped; the output is incomplete.\n"),
        "{stderr}"
    );
}

#[test]
fn missing_main_header_file_is_an_error() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.csv", "A\n1\n");
    bin()
        .current_dir(dir.path())
        .args(["-d", ".", "-m", "nope.csv", "--list"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "Specified main header file 'nope.csv' not found",
        ));
}
