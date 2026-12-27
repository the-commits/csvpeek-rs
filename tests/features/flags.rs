//! Every short flag means the same as its long form.

use crate::common::{bin, write};
use predicates::prelude::*;
use tempfile::tempdir;

#[test]
fn every_short_flag_and_its_long_form() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.csv", "A,B\n1,x\n2,y\n");
    write(dir.path(), "b.csv", "C\n3\n");
    let version = format!("{} {}\n", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
    // Short form, long form, its value, the other arguments and what stdout holds.
    type Case<'a> = (&'a str, &'a str, &'a [&'a str], &'a [&'a str], &'a str);
    let cases: [Case; 7] = [
        (
            "-f",
            "--data-file",
            &["a.csv"],
            &["--list", "--raw"],
            "1\n2\n",
        ),
        ("-d", "--directory", &["."], &["--list", "--raw"], "1\n2\n"),
        (
            "-m",
            "--main-header-file",
            &["b.csv"],
            &["--directory", ".", "--list", "--raw"],
            "3\n",
        ),
        (
            "-l",
            "--list",
            &[],
            &["--data-file", "a.csv", "--raw"],
            "1\n2\n",
        ),
        (
            "-c",
            "--columns",
            &["B"],
            &["--data-file", "a.csv", "--list", "--raw"],
            "x\ny\n",
        ),
        ("-h", "--help", &[], &[], "Usage: csvpeek-rs"),
        ("-V", "--version", &[], &[], &version),
    ];
    let mut runs = 0;
    for (short, long, value, others, expected) in cases {
        for flag in [short, long] {
            let got = bin()
                .current_dir(dir.path())
                .arg(flag)
                .args(value)
                .args(others)
                .assert()
                .success();
            let stdout = String::from_utf8(got.get_output().stdout.clone()).unwrap();
            if flag == "-h" || flag == "--help" {
                assert!(stdout.contains(expected), "{flag}: {stdout}");
            } else {
                assert_eq!(stdout, expected, "{flag}");
            }
            runs += 1;
        }
    }
    assert_eq!(runs, 14);
}

#[test]
fn an_unknown_flag_is_a_usage_error() {
    for flag in ["-x", "--nope"] {
        bin()
            .arg(flag)
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains(format!(
                "unexpected argument '{flag}'"
            )));
    }
}
