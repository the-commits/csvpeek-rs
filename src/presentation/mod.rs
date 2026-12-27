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

const LONG_ABOUT: &str =
    "csvpeek-rs: Quickly Inspect and Process Your CSV Data from the Command Line

`csvpeek-rs` is a fast and flexible command-line utility, written in Rust, 
designed to make peeking into and processing CSV (Comma-Separated Values) 
files effortless directly from your terminal. Whether you need a quick 
glance at a large CSV, extract specific information, or prepare data for 
further command-line processing, `csvpeek-rs` offers a streamlined experience.

Core Functionalities:

* Versatile Data Input:
    * Process individual CSV files using the -f <file> flag.
    * Read data directly from stdin by specifying -f - or by piping 
        output from other commands.
    * Aggregate data from all .csv files (any letter case) within a 
        directory using the -d <directory> flag. Files whose headers 
        match the main headers are merged; the main headers are the ones 
        most files share (ties go to the file that sorts first), or 
        those of --main-header-file. Other files are skipped with a 
        warning on stderr.
    * Any character encoding: a UTF-8 or UTF-16 byte order mark is 
        detected, other encodings are chosen with --encoding (e.g. 
        windows-1251, iso-8859-1, shift_jis, euc-kr, gbk, big5). Invalid 
        bytes are shown as U+FFFD instead of failing the run.
    * Spaces around fields and header names are ignored.
    * A malformed record (wrong number of fields) is skipped with a 
        warning naming its file and line; the remaining records are 
        still processed, and the exit code is 1 so scripts notice.
    * If no input is specified and stdin is a terminal, `csvpeek-rs` 
        provides helpful usage instructions and exits.

* Flexible Data Display & Extraction:
    * List Mode (--list): Display rows from your CSV data. By default, 
        it shows the first column, but you can specify any column(s) using 
        --columns \"Column Name\" (or -c \"Col1,Col2\").
    * Random Row Selection: If no mode (like --list) is specified, 
        `csvpeek-rs` will pick and display a single random row (from the 
        chosen display column(s)), perfect for sampling data.
    * Customizable Display Column(s) (--columns): Choose exactly 
        which column's data you want to see for both listing and random selection.

* Powerful Filtering:
    * Precisely filter rows using the --filter \"COLUMN<OP>VALUE\" syntax 
        (e.g., \"Age>=30\", \"City!=London\"). OP can be =, !=, >, <, >=, <=. 
        This can be repeated for multiple AND-conditions.
    * A text value ignores letter case in every script, for = and != and
        for ordering too (Unicode case folding and normalization:
        'straße' = 'STRASSE', and a precomposed 'é' equals 'e' plus a
        combining accent). Column names given to -c and --filter match
        the same way.
    * When the filter value is a number, every operator compares numbers
        (integers exactly, so large IDs work; 1990.0 = 1990). A cell that
        is not a number passes only !=. NaN and inf are words, not numbers.
    * The first operator in the filter splits it, so later operator 
        characters belong to the value: 'Expr=a>=b'. Use != for 
        'not equal' (<> is rejected).
    * Allows you to quickly drill down to the data you need.

* Unix-Friendly Output:
    * Raw Mode (--raw): Output only the data values, one record per line, 
        without any headers, numbering, or informational messages. 
        Fields are tab-separated; tabs, newlines and carriage returns 
        inside a field are written as \\t, \\n and \\r so every record 
        stays on one line. Errors still go to stderr. This makes it ideal 
        for piping into grep, sort, awk, head, or for use in scripts.
    * Output is streamed: large inputs are not held in memory, and a 
        closed pipe (e.g. `| head`) ends the program cleanly.

`csvpeek-rs` aims to be a simple yet powerful addition to your command-line 
data toolkit, combining the performance of Rust with a user-friendly 
interface for common CSV operations.";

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
    /// Display the list (first column by default).
    #[clap(short, long, group = "mode")]
    pub list: bool,

    /// Filter the list based on COLUMN<OP>VALUE (e.g., "Age>=30", "City!=London").
    /// Text compares caselessly in any script; a numeric VALUE compares numbers,
    /// and a cell that is not a number then passes only !=.
    /// OP can be =, !=, >, <, >=, <=. Can be repeated for multiple AND conditions.
    /// Used with --list.
    #[clap(long, value_parser = parse_filter_arg, requires = "list", num_args = 0..)]
    pub filter: Option<Vec<FilterCondition>>,

    /// Path to a single CSV data file. Use "-" to read from stdin.
    /// If neither -f nor -d is given, an attempt to read from stdin (if piped) or show help.
    #[clap(long, short = 'f')]
    pub data_file: Option<PathBuf>,

    /// Path to a directory whose .csv files (any letter case) are merged.
    /// Files are combined when their headers match the main headers: those shared
    /// by most files, or those of --main-header-file. Cannot be used with -f.
    #[clap(long, short = 'd', conflicts_with = "data_file")]
    pub directory: Option<PathBuf>,

    /// Specify a file within the input directory (used with -d/--directory)
    /// to define the main headers against which other files will be compared.
    #[clap(
        long = "main-header-file",
        short = 'm',
        value_name = "FILENAME",
        requires = "directory"
    )]
    pub main_header_file: Option<String>,

    /// Specify column(s) to display. Use comma-separated values or repeat the flag.
    /// Defaults to the first column if not specified.
    #[clap(long = "columns", short = 'c', value_delimiter = ',')]
    pub columns: Option<Vec<String>>,

    /// Output raw data values only, one record per line (for piping).
    /// Tabs and newlines inside fields are escaped as \t and \n; errors still go to stderr.
    #[clap(long)]
    pub raw: bool,

    /// Character encoding of the input, as a WHATWG label (e.g. windows-1251,
    /// iso-8859-1, shift_jis, euc-kr, gbk, big5, utf-16le). Default: detect a
    /// UTF-8 or UTF-16 byte order mark, otherwise UTF-8 with invalid bytes shown as U+FFFD.
    #[clap(long, value_name = "LABEL", value_parser = parse_encoding)]
    pub encoding: Option<&'static Encoding>,

    /// Display only the header row from the CSV data and exit.
    /// Cannot be used with --list, --filter, --columns, or --raw.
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
