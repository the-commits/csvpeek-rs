//! Command lines that worked before 0.2.0 keep their output, messages and exit codes.
//!
//! Matrix: output x `--filter` x `--columns` x source. `changed_since_0_1_1` marks the
//! cases where the published 0.1.1 answers differently; CHANGELOG.md describes them.
//! To check the marks, install 0.1.1 and point `CSVPEEK_RS_0_1_1` at its binary:
//! every unmarked case must then pass with it, and every marked one must not.

use crate::common::{bin, native, write, TIMEOUT};
use tempfile::tempdir;

const PUBLISHED: &str = "CSVPEEK_RS_0_1_1";
const HEADER: &str = "Title,Year,Genre\n";
const ROWS: [&str; 3] = [
    "Hey Jude,1968,Rock\n",
    "Thriller,1982,Pop\n",
    "Bad,1987,Pop\n",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Output {
    Random,
    RandomRaw,
    Numbered,
    RawList,
    Headers,
}

/// Arguments, what the title says about them, and the rows they select.
type Filter = (&'static [&'static str], &'static str, &'static [usize]);
/// Arguments, the names in the title, and what each row shows.
type Columns = (&'static [&'static str], &'static str, [&'static str; 3]);
/// Arguments, whether data comes on stdin, the first lines, and the name in the title.
type Source = (&'static [&'static str], bool, &'static str, &'static str);

const OUTPUTS: [(Output, &[&str]); 5] = [
    (Output::Random, &[]),
    (Output::RandomRaw, &["--raw"]),
    (Output::Numbered, &["--list"]),
    (Output::RawList, &["--list", "--raw"]),
    (Output::Headers, &["--headers"]),
];
const FILTERS: [Filter; 5] = [
    (&[], "", &[0, 1, 2]),
    (&["--filter"], "", &[0, 1, 2]),
    (
        &["--filter", "Genre=Rock"],
        " filtered where Genre = 'Rock'",
        &[0],
    ),
    (
        &["--filter", "Genre=Pop", "Year>1985"],
        " filtered where Genre = 'Pop' AND Year > '1985'",
        &[2],
    ),
    (
        &["--filter", "Genre=Jazz"],
        " filtered where Genre = 'Jazz'",
        &[],
    ),
];
const COLUMNS: [Columns; 3] = [
    (&[], "Title", ["Hey Jude", "Thriller", "Bad"]),
    (&["-c", "Year"], "Year", ["1968", "1982", "1987"]),
    (
        &["-c", "Year,Title"],
        "Year, Title",
        ["1968\tHey Jude", "1982\tThriller", "1987\tBad"],
    ),
];
const SOURCES: [Source; 4] = [
    (
        &["-f", "d.csv"],
        false,
        "Reading CSV file: d.csv\n",
        "file 'd.csv'",
    ),
    (&["-f", "-"], true, "", "stdin"),
    (
        &[],
        true,
        "No input file specified, reading CSV data from piped stdin...\n",
        "stdin",
    ),
    (
        &["-d", "dir"],
        false,
        "Main headers: Title, Year, Genre\nProcessing file for data: dir/a.csv\n\
         Processing file for data: dir/b.csv\n",
        "directory 'dir'",
    ),
];

#[derive(Debug)]
enum Expect {
    /// Exit code 0, nothing on stderr and one of these on stdout.
    Prints(Vec<String>),
    /// Exit code 2, nothing on stdout and this in the message.
    Usage(&'static str),
}

fn expect(output: Output, filter: Filter, columns: Columns, source: Source) -> Expect {
    let (filter_args, conditions, hits) = filter;
    let (column_args, names, shown) = columns;
    let (_, _, intro, place) = source;
    let intro = native(intro);
    let filtered = !filter_args.is_empty();
    let random = |before: String| {
        Expect::Prints(shown.iter().map(|row| format!("{before}{row}\n")).collect())
    };
    match output {
        Output::Headers if filtered || !column_args.is_empty() => {
            Expect::Usage("cannot be used with")
        }
        Output::Headers => Expect::Prints(vec!["Title\nYear\nGenre\n".into()]),
        Output::Random | Output::RandomRaw if filtered => {
            Expect::Usage("required arguments were not provided")
        }
        Output::RandomRaw => random(String::new()),
        Output::Random => random(format!(
            "{intro}Random entry (from column(s) '{names}' in {place}): "
        )),
        Output::RawList => Expect::Prints(vec![hits
            .iter()
            .map(|&i| format!("{}\n", shown[i]))
            .collect()]),
        Output::Numbered if hits.is_empty() => {
            Expect::Prints(vec![format!("{intro}No entries matched your filter.\n")])
        }
        Output::Numbered => {
            let mut text = format!(
                "{intro}List from {place} (displaying column(s): {names}){conditions}\n\
                 Number of entries: {}\n",
                hits.len()
            );
            for (n, &i) in hits.iter().enumerate() {
                text.push_str(&format!("{}. {}\n", n + 1, shown[i]));
            }
            Expect::Prints(vec![text])
        }
    }
}

/// 0.1.1 named the file that the main headers came from, not the headers.
fn changed_since_0_1_1(output: Output, source: Source, expected: &Expect) -> bool {
    source.0.contains(&"-d")
        && matches!(output, Output::Random | Output::Numbered)
        && matches!(expected, Expect::Prints(_))
}

#[test]
fn every_old_command_line_keeps_its_answer() {
    let published = std::env::var_os(PUBLISHED);
    let dir = tempdir().unwrap();
    let data = format!("{HEADER}{}", ROWS.concat());
    write(dir.path(), "d.csv", &data);
    std::fs::create_dir(dir.path().join("dir")).unwrap();
    write(
        &dir.path().join("dir"),
        "a.csv",
        format!("{HEADER}{}", ROWS[0]),
    );
    write(
        &dir.path().join("dir"),
        "b.csv",
        format!("{HEADER}{}", ROWS[1..].concat()),
    );

    let (mut runs, mut marked) = (0, 0);
    for (output, output_args) in OUTPUTS {
        for filter in FILTERS {
            for columns in COLUMNS {
                for source in SOURCES {
                    let mut cmd = match &published {
                        Some(path) => assert_cmd::Command::new(path),
                        None => bin(),
                    };
                    cmd.timeout(TIMEOUT)
                        .current_dir(dir.path())
                        .args(source.0)
                        .args(filter.0)
                        .args(output_args)
                        .args(columns.0);
                    if source.1 {
                        cmd.write_stdin(data.clone());
                    }
                    let got = cmd.output().unwrap();
                    let stdout = String::from_utf8(got.stdout).unwrap();
                    let stderr = String::from_utf8(got.stderr).unwrap();
                    let code = got.status.code();

                    let expected = expect(output, filter, columns, source);
                    let same = match &expected {
                        Expect::Prints(choices) => {
                            choices.contains(&stdout) && stderr.is_empty() && code == Some(0)
                        }
                        Expect::Usage(text) => {
                            stdout.is_empty() && stderr.contains(text) && code == Some(2)
                        }
                    };
                    let changed = changed_since_0_1_1(output, source, &expected);
                    assert_eq!(
                        same,
                        published.is_none() || !changed,
                        "{:?} {:?} {output:?} {:?}\nexpected {expected:?}\n\
                         got {code:?}\n{stdout}\n{stderr}",
                        source.0,
                        filter.0,
                        columns.0
                    );
                    runs += 1;
                    marked += usize::from(changed);
                }
            }
        }
    }
    assert_eq!((runs, marked), (300, 18));
}
