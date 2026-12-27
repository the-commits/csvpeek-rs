//! The guide and the README: every example is run and must print what is shown.
//!
//! A `console` block holds commands after `$ ` and, below each, its output: standard
//! output, then standard error, then `? N` if the exit code N is not 0. `[..]` stands for
//! any text within a line. Commands run in a copy of `docs/examples`.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const GUIDE: &str = "docs/src";

fn root(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// The README and every page of the guide, with their text.
fn pages() -> Vec<(PathBuf, String)> {
    let mut paths = vec![root("README.md")];
    paths.extend(
        fs::read_dir(root(GUIDE))
            .unwrap()
            .map(|file| file.unwrap().path()),
    );
    paths.sort();
    let read = |path: PathBuf| (path.clone(), fs::read_to_string(path).unwrap());
    paths.into_iter().map(read).collect()
}

/// The code blocks of a page: the word after the fence, and the lines inside.
fn blocks(text: &str) -> Vec<(&str, Vec<&str>)> {
    let mut found: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        match line.strip_prefix("```") {
            Some(info) if !inside => {
                found.push((info, Vec::new()));
                inside = true;
            }
            Some(_) => inside = false,
            None if inside => found.last_mut().unwrap().1.push(line),
            None => {}
        }
    }
    assert!(!inside, "a code block is not closed");
    found
}

#[test]
fn every_block_with_a_command_is_tested() {
    let mut untested = 0;
    for (path, text) in pages() {
        for (info, lines) in blocks(&text) {
            let command = lines.iter().any(|line| {
                ["$ ", "csvpeek-rs ", "cargo "]
                    .iter()
                    .any(|start| line.starts_with(start))
            });
            if info == "sh,ignore" {
                untested += 1;
                let install = lines.iter().all(|line| line.starts_with("cargo install"));
                assert!(install, "{}: {lines:?}", path.display());
            } else {
                assert_eq!(command, info == "console", "{}: {lines:?}", path.display());
            }
        }
    }
    assert_eq!(untested, 2);
}

/// Whether a line is as shown, where `[..]` in the shown line is any text.
#[cfg(unix)]
fn matches(shown: &str, line: &str) -> bool {
    match shown.split_once("[..]") {
        Some((start, end)) => {
            line.len() >= start.len() + end.len() && line.starts_with(start) && line.ends_with(end)
        }
        None => shown == line,
    }
}

#[cfg(unix)]
#[test]
fn every_example_prints_what_is_shown() {
    use std::process::{Command, Stdio};

    let dir = tempfile::tempdir().unwrap();
    for folder in ["", "collection"] {
        fs::create_dir_all(dir.path().join(folder)).unwrap();
        for file in fs::read_dir(root("docs/examples").join(folder)).unwrap() {
            let file = file.unwrap();
            if file.path().is_file() {
                fs::copy(file.path(), dir.path().join(folder).join(file.file_name())).unwrap();
            }
        }
    }
    let program = Path::new(env!("CARGO_BIN_EXE_csvpeek-rs"))
        .parent()
        .unwrap();
    let path = format!("{}:{}", program.display(), std::env::var("PATH").unwrap());

    let mut runs = 0;
    for (page, text) in pages() {
        for (_, lines) in blocks(&text)
            .into_iter()
            .filter(|(info, _)| *info == "console")
        {
            let text = format!("\n{}", lines.join("\n"));
            for example in text.split("\n$ ").skip(1) {
                let (command, shown) = example.split_once('\n').unwrap_or((example, ""));
                let got = Command::new("sh")
                    .args(["-c", command])
                    .current_dir(dir.path())
                    .env("PATH", &path)
                    .stdin(Stdio::null())
                    .output()
                    .unwrap();
                let mut printed = String::from_utf8(got.stdout).unwrap();
                printed.push_str(&String::from_utf8(got.stderr).unwrap());
                let code = got.status.code().unwrap();
                if code != 0 {
                    printed.push_str(&format!("? {code}\n"));
                }
                let shown: Vec<&str> = shown.trim_end().lines().collect();
                let printed: Vec<&str> = printed.trim_end().lines().collect();
                let same = shown.len() == printed.len()
                    && shown.iter().zip(&printed).all(|(s, p)| matches(s, p));
                let printed = printed.join("\n");
                assert!(same, "{}: {command}\n{printed}", page.display());
                runs += 1;
            }
        }
    }
    assert_eq!(runs, 26);
}

#[test]
fn every_link_between_pages_leads_somewhere() {
    let summary = fs::read_to_string(root(GUIDE).join("SUMMARY.md")).unwrap();
    let mut checked = 0;
    for (path, text) in pages() {
        let name = path.file_name().unwrap().to_str().unwrap();
        if name != "SUMMARY.md" && name != "README.md" {
            let listed = summary.contains(&format!("({name})"));
            assert!(listed, "SUMMARY.md lacks {name}");
        }
        for link in text.split("](").skip(1) {
            let target = link.split(')').next().unwrap();
            if target.starts_with("https://") || target.starts_with("api/") {
                continue;
            }
            let (file, anchor) = target.split_once('#').unwrap_or((target, ""));
            let there = fs::read_to_string(path.with_file_name(file))
                .unwrap_or_else(|e| panic!("{name}: {target}: {e}"));
            let headings = there.lines().filter(|line| line.starts_with('#'));
            let found = headings
                .map(|line| {
                    line.trim_start_matches(['#', ' '])
                        .to_lowercase()
                        .replace(' ', "-")
                })
                .any(|slug| slug == anchor);
            assert!(
                anchor.is_empty() || found,
                "{name}: no heading for {target}"
            );
            checked += 1;
        }
    }
    assert!(checked > 10, "{checked}");
}

#[test]
fn the_reference_names_every_flag_of_the_help() {
    let help = common::bin().arg("--help").output().unwrap().stdout;
    let help = String::from_utf8(help).unwrap();
    let flags: BTreeSet<&str> = help
        .lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with('-'))
        .flat_map(|line| line.split([' ', ',']))
        .filter(|word| word.starts_with("--"))
        .collect();
    assert!(
        flags.contains("--filter") && flags.contains("--version"),
        "{flags:?}"
    );
    let page = fs::read_to_string(root(GUIDE).join("options.md")).unwrap();
    for flag in flags {
        assert!(
            page.contains(&format!("`{flag}")),
            "options.md lacks {flag}"
        );
    }
}

#[test]
fn readme_and_rules_stay_short() {
    for (name, most) in [("README.md", 80), ("CLAUDE.md", 200)] {
        let lines = fs::read_to_string(root(name)).unwrap().lines().count();
        assert!(lines <= most, "{name} has {lines} lines, at most {most}");
    }
}
