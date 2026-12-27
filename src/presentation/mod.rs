pub mod output;
pub mod run;

use std::path::PathBuf;

use clap::Parser;

use encoding_rs::Encoding;

use crate::domain::filter::{FilterCondition, Operator};

/// Parses a WHATWG encoding label such as `windows-1251`, `shift_jis` or `utf-16le`.
/// Labels of the `replacement` encoding (e.g. `iso-2022-kr`) are refused: it
/// decodes any input to a single U+FFFD, so every byte would be lost.
pub fn parse_encoding(label: &str) -> Result<&'static Encoding, String> {
    match Encoding::for_label(label.trim().as_bytes()) {
        Some(encoding) if encoding == encoding_rs::REPLACEMENT => Err(format!(
            "Unsupported encoding '{label}': it maps to the WHATWG 'replacement' \
             encoding, which turns the whole input into one U+FFFD."
        )),
        Some(encoding) => Ok(encoding),
        None => Err(format!(
            "Unknown encoding '{label}'. Use a WHATWG label such as utf-8, utf-16le, \
             windows-1251, iso-8859-1, shift_jis, euc-kr, gbk or big5."
        )),
    }
}

/// Finds the first operator from the left, so operator characters later in the
/// value stay part of the value (`Expr=a>=b` is `Expr` = `a>=b`). At that
/// position a two-character operator wins over its one-character prefix.
fn split_operator(s: &str) -> Result<Option<(&str, Operator, &str)>, String> {
    const OPERATORS: [(&str, Operator); 6] = [
        ("!=", Operator::NotEq),
        (">=", Operator::GtEq),
        ("<=", Operator::LtEq),
        ("=", Operator::Eq),
        (">", Operator::Gt),
        ("<", Operator::Lt),
    ];
    for (pos, _) in s.match_indices(['!', '<', '>', '=']) {
        let rest = &s[pos..];
        if rest.starts_with("<>") {
            return Err(format!(
                "Invalid filter '{s}': '<>' is not an operator; use != for 'not equal'."
            ));
        }
        if let Some((token, op)) = OPERATORS.iter().find(|(t, _)| rest.starts_with(t)) {
            return Ok(Some((&s[..pos], *op, &rest[token.len()..])));
        }
    }
    Ok(None)
}

pub fn parse_filter_arg(s: &str) -> Result<FilterCondition, String> {
    let Some((key_str_full, op, val_str_full)) = split_operator(s)? else {
        return Err(format!(
            "Invalid filter format: Operator (e.g., =, !=, >, <, >=, <=) missing or unrecognized in '{}'. Expected COLUMN<OP>VALUE.", s
        ));
    };

    let key = key_str_full.trim().to_string();

    if key.is_empty() {
        return Err(format!(
            "Invalid filter format: Column name cannot be empty in '{}'. Expected COLUMN<OP>VALUE.",
            s
        ));
    }

    if key.chars().any(|c| "<>=!".contains(c)) {
        return Err(format!(
            "Invalid filter format: Column name '{}' is malformed (contains operator characters) in filter string '{}'.", key, s
        ));
    }

    Ok(FilterCondition::new(
        key,
        op,
        val_str_full.trim().to_string(),
    ))
}

const LONG_ABOUT: &str = "\
List, filter and sample CSV data from files, directories and standard input.

The first row is always the header. Without --list, one random row is shown.

  csvpeek-rs -f songs.csv --list --filter 'Year>=1990' -c Title,Year
  csvpeek-rs -d collection --list --raw | sort
  csvpeek-rs -f songs.csv --headers

Filters
  Write them in single quotes: the shell would take > as a file to write to.
  When the value is a number, every operator compares numbers (1990.0 = 1990).
  A cell that is not a number passes only !=. NaN and inf are words, not numbers.
  Any other value is compared as text, ignoring letter case in every script,
  for ordering too. The first operator splits the filter: Expr=a>=b looks for
  a>=b.

Input
  A UTF-8 or UTF-16 byte order mark is recognised. Bytes that are invalid in the
  encoding are shown as U+FFFD. Spaces around cells and column names are ignored.
  In a directory, files are read whose header is the one that most files share;
  a tie goes to the file that sorts first. The others are skipped with a warning.

Exit codes
  0  success, also when nothing matched or the reader closed the pipe early
  1  an error, or input was skipped: a row with the wrong number of cells, or a
     file in a directory that cannot be read
  2  the command line cannot be understood

Guide: https://the-commits.github.io/csvpeek-rs/";

#[derive(Parser, Debug)]
#[clap(
    name = env!("CARGO_PKG_NAME"),
    // The same in every message, also where the file is called csvpeek-rs.exe.
    bin_name = env!("CARGO_PKG_NAME"),
    version = env!("CARGO_PKG_VERSION"),
    about = env!("CARGO_PKG_DESCRIPTION"),
    long_about = LONG_ABOUT
)]
pub struct Args {
    /// List the rows instead of showing one random row
    #[clap(short, long, group = "mode")]
    pub list: bool,

    /// List only rows that match, e.g. 'Year>=1990'. Repeat for AND
    ///
    /// The operators are =, !=, <, <=, > and >=. Needs --list.
    #[clap(long, value_parser = parse_filter_arg, requires = "list", num_args = 0.., value_name = "CONDITION")]
    pub filter: Option<Vec<FilterCondition>>,

    /// Read this file; - is standard input
    ///
    /// Without -f and -d, piped standard input is read.
    #[clap(long, short = 'f', value_name = "FILE")]
    pub data_file: Option<PathBuf>,

    /// Read all .csv files of a directory that have the same header
    #[clap(long, short = 'd', conflicts_with = "data_file")]
    pub directory: Option<PathBuf>,

    /// The file in the directory whose header decides
    #[clap(
        long = "main-header-file",
        short = 'm',
        value_name = "FILENAME",
        requires = "directory"
    )]
    pub main_header_file: Option<String>,

    /// The columns to show, separated by commas [default: the first]
    #[clap(
        long = "columns",
        short = 'c',
        value_delimiter = ',',
        value_name = "NAMES"
    )]
    pub columns: Option<Vec<String>>,

    /// Only data: one row per line, cells separated by tabs
    ///
    /// Tabs and line breaks inside cells are written as \t, \n and \r. Warnings and
    /// errors still go to standard error.
    #[clap(long)]
    pub raw: bool,

    /// The encoding of the input, e.g. windows-1252 or shift_jis [default: utf-8]
    ///
    /// Any label of the WHATWG standard. A byte order mark wins.
    #[clap(long, value_name = "LABEL", value_parser = parse_encoding)]
    pub encoding: Option<&'static Encoding>,

    /// Show only the column names, one per line
    #[clap(long, conflicts_with_all = ["list", "filter", "columns", "raw"])]
    pub headers: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_filter_arg_valid_ops() {
        let r = parse_filter_arg("Col=Val").unwrap();
        assert_eq!(r.column, "Col");
        assert_eq!(r.operator, Operator::Eq);
        assert_eq!(r.value, "Val");

        let r = parse_filter_arg("Col!=Val").unwrap();
        assert_eq!(r.column, "Col");
        assert_eq!(r.operator, Operator::NotEq);

        let r = parse_filter_arg("Col>Val").unwrap();
        assert_eq!(r.operator, Operator::Gt);

        let r = parse_filter_arg("Col<Val").unwrap();
        assert_eq!(r.operator, Operator::Lt);

        let r = parse_filter_arg("Col>=Val").unwrap();
        assert_eq!(r.operator, Operator::GtEq);

        let r = parse_filter_arg("Col<=Val").unwrap();
        assert_eq!(r.operator, Operator::LtEq);

        let r = parse_filter_arg("  Col  >=  Val  ").unwrap();
        assert_eq!(r.column, "Col");
        assert_eq!(r.operator, Operator::GtEq);
        assert_eq!(r.value, "Val");
    }

    #[test]
    fn test_parse_filter_arg_invalid_ops_or_format() {
        assert!(parse_filter_arg("ColVal").is_err());
        assert!(parse_filter_arg("Col<>Val")
            .unwrap_err()
            .contains("use != for 'not equal'"));
        let r = parse_filter_arg("Col><Val").unwrap();
        assert_eq!(r.operator, Operator::Gt);
        assert_eq!(r.value, "<Val");
    }

    #[test]
    fn test_parse_filter_arg_takes_the_first_operator() {
        let r = parse_filter_arg("Expr=a>=b").unwrap();
        assert_eq!(
            (r.column.as_str(), r.operator, r.value.as_str()),
            ("Expr", Operator::Eq, "a>=b")
        );
        let r = parse_filter_arg("Note!=x!=y").unwrap();
        assert_eq!((r.operator, r.value.as_str()), (Operator::NotEq, "x!=y"));
        let r = parse_filter_arg("Цена<=100").unwrap();
        assert_eq!((r.column.as_str(), r.operator), ("Цена", Operator::LtEq));
    }

    #[test]
    fn test_parse_filter_arg_lone_bang_is_not_an_operator() {
        assert!(parse_filter_arg("A!b=1")
            .unwrap_err()
            .contains("is malformed"));
        assert!(parse_filter_arg("A!b")
            .unwrap_err()
            .contains("missing or unrecognized"));
    }

    #[test]
    fn test_parse_filter_arg_empty_key_error() {
        assert!(parse_filter_arg("=Value")
            .unwrap_err()
            .contains("Column name cannot be empty"));
        assert!(parse_filter_arg(">=Value")
            .unwrap_err()
            .contains("Column name cannot be empty"));
    }

    #[test]
    fn test_help_describes_the_filter_rules_the_code_applies() {
        use clap::CommandFactory;
        let help = Args::command().render_long_help().to_string();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for rule in [
            "every operator compares numbers",
            "1990.0 = 1990",
            "A cell that is not a number passes only !=",
            "NaN and inf are words, not numbers",
            "for ordering too",
        ] {
            assert!(help.contains(rule), "--help lacks: {rule}");
        }
        assert!(!help.contains("Otherwise the comparison is by text"));
    }

    #[test]
    fn test_parse_encoding_rejects_labels_of_the_replacement_encoding() {
        for label in ["replacement", "ISO-2022-KR", " hz-gb-2312 "] {
            assert!(
                parse_encoding(label)
                    .unwrap_err()
                    .contains(&format!("Unsupported encoding '{label}'")),
                "{label}"
            );
        }
    }

    #[test]
    fn test_parse_encoding_accepts_labels_and_rejects_unknown_ones() {
        assert_eq!(parse_encoding(" Shift_JIS ").unwrap().name(), "Shift_JIS");
        assert_eq!(parse_encoding("latin1").unwrap().name(), "windows-1252");
        assert!(parse_encoding("klingon-1")
            .unwrap_err()
            .contains("Unknown encoding 'klingon-1'"));
    }

    #[test]
    fn test_parse_filter_arg_empty_value_is_ok() {
        let r = parse_filter_arg("Col=").unwrap();
        assert_eq!(r.column, "Col");
        assert_eq!(r.operator, Operator::Eq);
        assert_eq!(r.value, "");

        let r = parse_filter_arg("Col>=").unwrap();
        assert_eq!(r.column, "Col");
        assert_eq!(r.operator, Operator::GtEq);
        assert_eq!(r.value, "");
    }
}
