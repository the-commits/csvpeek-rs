use crate::common::{bin, scripts_csv, write, SCRIPTS};
use predicates::prelude::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use tempfile::tempdir;

#[test]
fn raw_output_passes_every_script_through_unchanged() {
    let dir = tempdir().unwrap();
    write(dir.path(), "s.csv", scripts_csv());
    let expected: String = SCRIPTS
        .iter()
        .map(|(name, word, _)| format!("{word}\t{name}\n"))
        .collect();
    bin()
        .current_dir(dir.path())
        .args(["-f", "s.csv", "--list", "-c", "Word,Script", "--raw"])
        .assert()
        .success()
        .stdout(expected)
        .stderr("");
}

#[test]
fn numbered_output_passes_every_script_through_unchanged() {
    let dir = tempdir().unwrap();
    write(dir.path(), "s.csv", scripts_csv());
    let mut assert = bin()
        .current_dir(dir.path())
        .args(["-f", "s.csv", "--list", "-c", "Word"])
        .assert()
        .success();
    for (i, (_, word, _)) in SCRIPTS.iter().enumerate() {
        assert = assert.stdout(predicate::str::contains(format!("{}. {word}\n", i + 1)));
    }
}

#[test]
fn raw_output_escapes_tabs_and_newlines_inside_fields() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "t.csv",
        "A,B\n\"a\tb\",\"line1\nline2\rend\"\n\"中\t文\",\"привет\nмир\"\n",
    );
    bin()
        .current_dir(dir.path())
        .args(["-f", "t.csv", "--list", "-c", "A,B", "--raw"])
        .assert()
        .success()
        .stdout("a\\tb\tline1\\nline2\\rend\n中\\t文\tпривет\\nмир\n");
}

#[test]
fn raw_mode_reports_unknown_column_on_stderr() {
    let dir = tempdir().unwrap();
    write(dir.path(), "s.csv", scripts_csv());
    bin()
        .current_dir(dir.path())
        .args(["-f", "s.csv", "--list", "-c", "Nope", "--raw"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains(
            "Specified display column 'Nope' not found",
        ));
}

#[test]
fn raw_mode_reports_unknown_filter_column_on_stderr() {
    let dir = tempdir().unwrap();
    write(dir.path(), "s.csv", scripts_csv());
    bin()
        .current_dir(dir.path())
        .args(["-f", "s.csv", "--list", "--filter", "Nope=x", "--raw"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("Filter column 'Nope' not found"));
}

fn assert_survives_closed_pipe(extra_args: &[&str]) {
    let dir = tempdir().unwrap();
    let mut big = String::from("N,Word\n");
    for i in 0..200_000 {
        big.push_str(&format!("{i},привет你好\n"));
    }
    write(dir.path(), "big.csv", big);

    let mut child = Command::new(env!("CARGO_BIN_EXE_csvpeek-rs"))
        .current_dir(dir.path())
        .args(["-f", "big.csv", "--list"])
        .args(extra_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut first)
        .unwrap();
    assert!(!first.is_empty());
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "status {:?}, stderr {stderr}",
        output.status
    );
    assert!(!stderr.contains("panicked"), "stderr: {stderr}");
}

#[test]
fn closed_pipe_in_raw_mode_exits_cleanly() {
    assert_survives_closed_pipe(&["--raw"]);
}

#[test]
fn closed_pipe_in_numbered_mode_exits_cleanly() {
    assert_survives_closed_pipe(&[]);
}

#[test]
fn random_mode_streams_and_picks_a_real_row() {
    let dir = tempdir().unwrap();
    write(dir.path(), "s.csv", scripts_csv());
    for _ in 0..10 {
        let out = bin()
            .current_dir(dir.path())
            .args(["-f", "s.csv", "-c", "Word", "--raw"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let picked = String::from_utf8(out.stdout).unwrap();
        let picked = picked.trim_end_matches('\n');
        assert!(
            SCRIPTS.iter().any(|(_, w, _)| *w == picked),
            "picked {picked:?}"
        );
    }
}

#[test]
fn stdin_with_unicode_round_trips() {
    let mut cmd = bin();
    cmd.args(["--list", "-c", "Word", "--raw"]);
    cmd.write_stdin(scripts_csv());
    let expected: String = SCRIPTS.iter().map(|(_, w, _)| format!("{w}\n")).collect();
    cmd.assert().success().stdout(expected);
    let _ = std::io::stdout().flush();
}

// ---------------------------------------------------------------------------
// Matrix: every kind of field content x every output mode.

const FIELDS: [(&str, &str); 8] = [
    ("padded", "  padded  "),
    ("plain", "abc"),
    ("tab", "a\tb"),
    ("newline", "a\nb"),
    ("carriage return", "a\rb"),
    ("backslash", "C:\\data\\x"),
    ("multi-script", "你好 мир γειά"),
    ("emoji", "🎵👍🏽"),
];

/// What a field shows as: surrounding whitespace is trimmed, even inside quotes
/// (`csv::Trim::All`, a deliberate choice), then tab, newline and CR are escaped.
fn escaped(value: &str) -> String {
    value
        .trim()
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

#[test]
fn every_field_kind_in_every_output_mode() {
    let mut runs = 0;
    for (kind, value) in FIELDS {
        let dir = tempdir().unwrap();
        let quoted = value.replace('"', "\"\"");
        write(
            dir.path(),
            "f.csv",
            format!("Kind,Value\n{kind},\"{quoted}\"\n"),
        );
        let shown = escaped(value);
        let modes: [(&[&str], String); 4] = [
            (&["--list", "--raw"], format!("{kind}\t{shown}\n")),
            (&["--raw"], format!("{kind}\t{shown}\n")),
            (
                &["--list"],
                format!(
                    "Reading CSV file: f.csv\nList from file 'f.csv' (displaying column(s): Kind, Value)\n\
                     Number of entries: 1\n1. {kind}\t{shown}\n"
                ),
            ),
            (
                &[],
                format!(
                    "Reading CSV file: f.csv\nRandom entry (from column(s) 'Kind, Value' in file 'f.csv'): {kind}\t{shown}\n"
                ),
            ),
        ];
        for (args, expected) in modes {
            bin()
                .current_dir(dir.path())
                .args(["-f", "f.csv", "-c", "Kind,Value"])
                .args(args)
                .assert()
                .success()
                .stdout(expected)
                .stderr("");
            runs += 1;
        }
    }
    assert_eq!(runs, FIELDS.len() * 4);
}

#[test]
fn whitespace_around_fields_is_trimmed_even_inside_quotes() {
    let dir = tempdir().unwrap();
    write(dir.path(), "f.csv", "A,B\n  bare  ,\"  quoted  \"\n");
    bin()
        .current_dir(dir.path())
        .args(["-f", "f.csv", "-c", "A,B", "--list", "--raw"])
        .assert()
        .success()
        .stdout("bare\tquoted\n");
}

#[test]
fn headers_with_raw_is_a_usage_error() {
    let dir = tempdir().unwrap();
    write(dir.path(), "f.csv", "A\n1\n");
    bin()
        .current_dir(dir.path())
        .args(["-f", "f.csv", "--headers", "--raw"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
}
