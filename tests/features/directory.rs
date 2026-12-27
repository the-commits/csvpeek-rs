//! Directory and input robustness: no data may be dropped silently.

use crate::common::{bin, write};
use predicates::prelude::*;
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
            predicate::str::contains("Warning: Skipping malformed record in './v.csv' at line 3")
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
        .stderr(predicate::str::contains(
            "Warning: Headers in file './00_readme.csv' do not match main headers",
        ));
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
// an unreadable file x output mode (records with --list --raw, or --headers).

#[derive(Clone, Copy, Debug)]
enum Main {
    Majority,
    DataFile,
    StrayFile,
}

#[test]
fn every_directory_layout_combination() {
    let mut runs = 0;
    for ext in ["csv", "CSV", "Csv"] {
        for stray in ["00_stray.csv", "zz_stray.csv"] {
            for main in [Main::Majority, Main::DataFile, Main::StrayFile] {
                for malformed in [false, true] {
                    for locked in [false, true] {
                        for headers in [false, true] {
                            directory_case(ext, stray, main, malformed, locked, headers);
                            runs += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(runs, 3 * 2 * 3 * 2 * 2 * 2);
}

fn directory_case(
    ext: &str,
    stray: &str,
    main: Main,
    malformed: bool,
    locked: bool,
    headers: bool,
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
    if locked {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.path().join("c_locked.csv");
        std::fs::write(&path, "A,B\nlost,0\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    }

    let mut cmd = bin();
    cmd.current_dir(dir.path()).args(["-d", "."]);
    if headers {
        cmd.arg("--headers");
    } else {
        cmd.args(["--list", "--raw"]);
    }
    match main {
        Main::Majority => &mut cmd,
        Main::DataFile => cmd.args(["-m", &d1]),
        Main::StrayFile => cmd.args(["-m", stray]),
    };
    let out = cmd.output().unwrap();
    let (stdout, stderr) = (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    );
    let at =
        format!("{ext}/{stray}/{main:?}/malformed={malformed}/locked={locked}/headers={headers}");
    let lost_file = if locked {
        "Warning: Could not read CSV file './c_locked.csv': Could not open './c_locked.csv': \
         Permission denied (os error 13). Skipping.\n"
    } else {
        ""
    };
    let files_summary = if locked {
        "Error: 1 unreadable file(s) skipped; the output is incomplete.\n"
    } else {
        ""
    };
    let skipped = |name: &str| {
        format!("Warning: Headers in file './{name}' do not match main headers. Skipping records from this file.\n")
    };

    // What the main headers select: the stray file alone, or the two data files.
    let (mismatched, header_rows, data_rows) = match main {
        Main::StrayFile => (format!("{}{}", skipped(&d1), skipped(&d2)), "Z\n", "z\n"),
        _ => (skipped(stray), "A\nB\n", "α\nβ\nγ\nδ\n"),
    };
    // The malformed row is only met when the records of the data files are read.
    let bad_record = malformed && !headers && !matches!(main, Main::StrayFile);

    // Order on stderr: header mismatches found while scanning, then each unreadable
    // file, then each malformed record as the stream reaches it, then one summary
    // line per kind. An unreadable file is lost data in every mode, --headers too.
    assert_eq!(
        stdout,
        if headers { header_rows } else { data_rows },
        "{at}"
    );
    let mut expected = mismatched;
    expected.push_str(lost_file);
    if bad_record {
        expected.push_str(&format!(
            "Warning: Skipping malformed record in './{d2}' at line 3: found 3 field(s), expected 2.\n"
        ));
    }
    expected.push_str(files_summary);
    if bad_record {
        expected.push_str("Error: 1 malformed record(s) skipped; the output is incomplete.\n");
    }
    assert_eq!(stderr, expected, "{at}");
    assert_eq!(
        out.status.code(),
        Some(if bad_record || locked { 1 } else { 0 }),
        "{at}"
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
