pub mod output;
pub mod run;

use std::path::PathBuf;

use clap::Parser;

use encoding_rs::Encoding;

use crate::domain::filter::{FilterCondition, Operator};

/// Parses a WHATWG encoding label such as `windows-1251`, `shift_jis` or `utf-16le`.
pub fn parse_encoding(label: &str) -> Result<&'static Encoding, String> {
    Encoding::for_label(label.trim().as_bytes()).ok_or_else(|| {
        format!(
            "Unknown encoding '{label}'. Use a WHATWG label such as utf-8, utf-16le, \
             windows-1251, iso-8859-1, shift_jis, euc-kr, gbk or big5."
        )
    })
}

pub fn parse_filter_arg(s: &str) -> Result<FilterCondition, String> {
    let (key_str_full, op, val_str_full) = if let Some((k, v)) = s.split_once("!=") {
        (k, Operator::NotEq, v)
    } else if let Some((k, v)) = s.split_once(">=") {
        (k, Operator::GtEq, v)
    } else if let Some((k, v)) = s.split_once("<=") {
        (k, Operator::LtEq, v)
    } else if let Some((k, v)) = s.split_once('=') {
        (k, Operator::Eq, v)
    } else if let Some((k, v)) = s.split_once('>') {
        (k, Operator::Gt, v)
    } else if let Some((k, v)) = s.split_once('<') {
        (k, Operator::Lt, v)
    } else {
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
    * Comparisons are case-insensitive for = and !=. For ordering operators, 
        numeric comparison is attempted first; if that fails, a lexicographical 
        string comparison is performed.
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
    author = env!("CARGO_PKG_AUTHORS"),
    version = env!("CARGO_PKG_VERSION"),
    about = env!("CARGO_PKG_DESCRIPTION"),
    long_about = LONG_ABOUT
)]
pub struct Args {
    /// Display the list (first column by default).
    #[clap(short, long, group = "mode")]
    pub list: bool,

    /// Filter the list based on COLUMN<OP>VALUE (e.g., "Age>=30", "City!=London").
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
        assert!(parse_filter_arg("Col<>Val").is_err());
        let r = parse_filter_arg("Col><Val").unwrap();
        assert_eq!(r.operator, Operator::Gt);
        assert_eq!(r.value, "<Val");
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
