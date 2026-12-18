//! Directory and input robustness: no data may be dropped silently.
mod common;

use common::{bin, write};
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
