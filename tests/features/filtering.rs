//! Filter semantics across scripts, numbers and operator parsing.

use crate::common::{bin, scripts_csv, write, SCRIPTS};
use predicates::prelude::*;
use std::cmp::Ordering;
use tempfile::tempdir;
use unicode_normalization::UnicodeNormalization;

fn list_raw(csv: &str, args: &[&str]) -> assert_cmd::assert::Assert {
    let dir = tempdir().unwrap();
    write(dir.path(), "d.csv", csv);
    bin()
        .current_dir(dir.path())
        .args(["-f", "d.csv", "--list", "--raw"])
        .args(args)
        .assert()
}

#[test]
fn equality_is_case_insensitive_in_every_script() {
    for (name, word, upper) in SCRIPTS {
        list_raw(
            &scripts_csv(),
            &["-c", "Script", "--filter", &format!("Word={upper}")],
        )
        .success()
        .stdout(format!("{name}\n"));
        let lower_hit = list_raw(
            &scripts_csv(),
            &["-c", "Word", "--filter", &format!("Word={word}")],
        );
        lower_hit.success().stdout(format!("{word}\n"));
    }
}

#[test]
fn inequality_is_case_insensitive_in_every_script() {
    for (name, _, upper) in SCRIPTS {
        let expected: String = SCRIPTS
            .iter()
            .filter(|(n, _, _)| n != name)
            .map(|(n, _, _)| format!("{n}\n"))
            .collect();
        list_raw(
            &scripts_csv(),
            &["-c", "Script", "--filter", &format!("Word!={upper}")],
        )
        .success()
        .stdout(expected);
    }
}

#[test]
fn column_names_match_case_insensitively_in_any_script() {
    let csv = "Låt,Название,Ονομα,Straße\nA,B,C,D\n";
    list_raw(csv, &["-c", "LÅT,НАЗВАНИЕ,ΟΝΟΜΑ,STRASSE"])
        .success()
        .stdout("A\tB\tC\tD\n");
}

#[test]
fn precomposed_and_combining_accents_are_equal() {
    let csv = "Word\nécole\ne\u{301}cole\nother\n";
    list_raw(csv, &["--filter", "Word=E\u{301}COLE"])
        .success()
        .stdout("école\ne\u{301}cole\n");
}

#[test]
fn numeric_filter_skips_non_numeric_cells() {
    let csv = "T,Year\nA,1991\nB,N/A\nC,\nD,1980\nE,unknown\n";
    list_raw(csv, &["-c", "T", "--filter", "Year>=1990"])
        .success()
        .stdout("A\n");
    list_raw(csv, &["-c", "T", "--filter", "Year<1990"])
        .success()
        .stdout("D\n");
}

#[test]
fn nan_and_infinity_are_words_not_numbers() {
    let csv = "Name,Score\nNan,1\nBob,NaN\nAnn,inf\n";
    list_raw(csv, &["-c", "Name", "--filter", "Name=nan"])
        .success()
        .stdout("Nan\n");
    list_raw(csv, &["-c", "Name", "--filter", "Score!=NaN"])
        .success()
        .stdout("Nan\nAnn\n");
    list_raw(csv, &["-c", "Name", "--filter", "Score>=0"])
        .success()
        .stdout("Nan\n");
}

#[test]
fn text_filter_still_compares_text() {
    let csv = "W\napple\nbanana\ncherry\n";
    list_raw(csv, &["--filter", "W>banana"])
        .success()
        .stdout("cherry\n");
}

#[test]
fn large_integer_ids_compare_exactly() {
    let csv = "ID\n9007199254740992\n9007199254740993\n-170141183460469231731687303715884105728\n";
    list_raw(csv, &["--filter", "ID>9007199254740992"])
        .success()
        .stdout("9007199254740993\n");
    list_raw(csv, &["--filter", "ID<0"])
        .success()
        .stdout("-170141183460469231731687303715884105728\n");
}

#[test]
fn integers_and_decimals_compare_together() {
    let csv = "N\n1\n1.5\n2\n";
    list_raw(csv, &["--filter", "N>1.2"])
        .success()
        .stdout("1.5\n2\n");
}

#[test]
fn operators_inside_the_value_belong_to_the_value() {
    let csv = "Expr,Note\na>=b,x!=y\nc,z<=w\n";
    list_raw(csv, &["-c", "Note", "--filter", "Expr=a>=b"])
        .success()
        .stdout("x!=y\n");
    list_raw(csv, &["-c", "Expr", "--filter", "Note=z<=w"])
        .success()
        .stdout("c\n");
    list_raw(csv, &["-c", "Expr", "--filter", "Note!=x!=y"])
        .success()
        .stdout("c\n");
}

#[test]
fn angle_bracket_not_equal_is_rejected_with_a_hint() {
    list_raw("A\n1\n", &["--filter", "A<>1"])
        .code(2)
        .stderr(predicate::str::contains("use != for 'not equal'"));
}

// ---------------------------------------------------------------------------
// Matrix: every operator x every kind of filter value x every kind of cell.
// The expected rows come from `reference`, an independent statement of the rules.

const CELLS: [&str; 20] = [
    "a,b",
    "say \"hi\"",
    "two\nlines",
    "e\u{301}cole",
    "Öl",
    "zebra",
    "1990",
    "2001",
    "9007199254740993",
    "1.5",
    "-3",
    "N/A",
    "",
    "apple",
    "Banana",
    "ПРИВЕТ",
    "straße",
    "NaN",
    "inf",
    "-Infinity",
];
const VALUES: [&str; 12] = [
    "",
    "école",
    "öl",
    "2000",
    "9007199254740992",
    "1.5",
    "banana",
    "привет",
    "STRASSE",
    "N/A",
    "nan",
    "Inf",
];
/// One row per cell, numbered. Every cell is quoted, so it may hold any character.
fn cells_csv() -> String {
    let mut csv = String::from("V,Id\n");
    for (id, cell) in CELLS.iter().enumerate() {
        csv.push_str(&format!("\"{}\",{id}\n", cell.replace('"', "\"\"")));
    }
    csv
}

const OPERATORS: [&str; 6] = ["=", "!=", "<", ">", "<=", ">="];

/// A numeral: an optional sign, digits with at most one decimal point, then an
/// optional exponent. Words such as "NaN" or "inf" are text, not numbers.
fn numeral(text: &str) -> bool {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
    let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    let digits = mantissa.replacen('.', "", 1);
    [digits.as_str(), exponent]
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// A number as its digits: `0.DIGITS` times ten to the power `scale`, without zeros at
/// either end. Zero has no digits. No machine number is involved, so nothing is rounded.
struct Decimal {
    negative: bool,
    scale: i64,
    digits: String,
}

fn number(text: &str) -> Option<Decimal> {
    if !numeral(text) {
        return None;
    }
    let unsigned = text.trim_start_matches(['+', '-']);
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let all = format!("{whole}{fraction}");
    let digits = all.trim_start_matches('0');
    let leading_zeros = (all.len() - digits.len()) as i64;
    Some(Decimal {
        negative: text.starts_with('-') && !digits.is_empty(),
        scale: whole.len() as i64 + exponent.parse::<i64>().unwrap() - leading_zeros,
        digits: digits.trim_end_matches('0').to_string(),
    })
}

fn order(a: &Decimal, b: &Decimal) -> Ordering {
    let size = |n: &Decimal| (!n.digits.is_empty()).then(|| (n.scale, n.digits.clone()));
    match (a.negative, b.negative) {
        (false, false) => size(a).cmp(&size(b)),
        (true, true) => size(b).cmp(&size(a)),
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
    }
}

/// The filter rules, stated independently of the implementation: a numeric
/// value orders numbers only; a text value orders by case-folded text.
fn reference(cell: &str, op: &str, value: &str) -> bool {
    let ordering = match number(value) {
        Some(wanted) => number(cell).map(|have| order(&have, &wanted)),
        None => {
            let folded = |text: &str| caseless::default_case_fold_str(&text.nfd().to_string());
            Some(folded(cell).cmp(&folded(value)))
        }
    };
    match op {
        "=" => ordering.is_some_and(|o| o.is_eq()),
        "!=" => !ordering.is_some_and(|o| o.is_eq()),
        "<" => ordering.is_some_and(|o| o.is_lt()),
        ">" => ordering.is_some_and(|o| o.is_gt()),
        "<=" => ordering.is_some_and(|o| o.is_le()),
        _ => ordering.is_some_and(|o| o.is_ge()),
    }
}

#[test]
fn every_operator_with_every_value_and_cell_kind() {
    let csv = cells_csv();
    let mut runs = 0;
    for op in OPERATORS {
        for value in VALUES {
            let expected: String = CELLS
                .iter()
                .enumerate()
                .filter(|(_, cell)| reference(cell, op, value))
                .map(|(id, _)| format!("{id}\n"))
                .collect();
            let filter = format!("V{op}{value}");
            let got = list_raw(&csv, &["-c", "Id", "--filter", &filter]).success();
            let stdout = String::from_utf8(got.get_output().stdout.clone()).unwrap();
            assert_eq!(stdout, expected, "--filter {filter}");
            runs += 1;
        }
    }
    assert_eq!(runs, 72);
}

#[test]
fn filter_without_operator_or_column_is_a_usage_error() {
    for bad in ["Year", "=1990", ">=", "A!b"] {
        list_raw("A\n1\n", &["--filter", bad])
            .code(2)
            .stderr(predicate::str::contains("Invalid filter"));
    }
}

/// Rows (by Id) that pass `--filter V{op}{value}`.
fn passing(csv: &str, op: &str, value: &str) -> std::collections::BTreeSet<usize> {
    let filter = format!("V{op}{value}");
    let got = list_raw(csv, &["-c", "Id", "--filter", &filter]).success();
    String::from_utf8(got.get_output().stdout.clone())
        .unwrap()
        .lines()
        .map(|id| id.parse().unwrap())
        .collect()
}

#[test]
fn operators_are_mutually_consistent_for_every_value_and_cell() {
    // Properties that hold whatever the comparison rules are:
    // `=` is exactly `<=` and `>=`, `!=` is exactly not `=`, `<` and `>` never overlap.
    let csv = cells_csv();
    let all: std::collections::BTreeSet<usize> = (0..CELLS.len()).collect();
    let mut runs = 0;
    for value in VALUES.iter().chain(["-3e0", "BANANA", "Привет"].iter()) {
        let [eq, ne, lt, gt, le, ge] =
            ["=", "!=", "<", ">", "<=", ">="].map(|op| passing(&csv, op, value));
        let le_and_ge: std::collections::BTreeSet<usize> = le.intersection(&ge).copied().collect();
        assert_eq!(eq, le_and_ge, "'=' vs '<=' and '>=' for {value}");
        assert_eq!(
            ne,
            all.difference(&eq).copied().collect(),
            "'!=' vs not '=' for {value}"
        );
        assert!(lt.is_disjoint(&gt), "'<' and '>' overlap for {value}");
        assert!(
            lt.is_disjoint(&eq) && gt.is_disjoint(&eq),
            "strict vs '=' for {value}"
        );
        runs += 1;
    }
    assert_eq!(runs, 15);
}

#[test]
fn numeric_equality_ignores_number_formatting() {
    let csv = "V,Id\n1990,0\n1990.0,1\n+1990,2\n1991,3\n";
    list_raw(csv, &["-c", "Id", "--filter", "V=1990"])
        .success()
        .stdout("0\n1\n2\n");
}

#[test]
fn text_ordering_ignores_letter_case_in_any_script() {
    let csv = "V,Id\nBanana,0\napple,1\nСТРАСТЬ,2\nстрах,3\n";
    list_raw(csv, &["-c", "Id", "--filter", "V>=banana"])
        .success()
        .stdout("0\n2\n3\n");
    list_raw(csv, &["-c", "Id", "--filter", "V<страсть"])
        .success()
        .stdout("0\n1\n");
}

/// The oracle itself, checked against orders that are plain to see.
#[test]
fn the_number_oracle_orders_known_numbers() {
    let ascending = [
        "-20",
        "-3",
        "-0.5",
        "0",
        "0.05",
        "0.5",
        "1",
        "1.5",
        "10",
        "1e3",
        "9007199254740993",
    ];
    for (i, a) in ascending.iter().enumerate() {
        for (j, b) in ascending.iter().enumerate() {
            let got = order(&number(a).unwrap(), &number(b).unwrap());
            assert_eq!(got, i.cmp(&j), "{a} and {b}");
        }
    }
    for (a, b) in [
        ("0", "-0.0"),
        ("1990", "+1990.00"),
        ("0.5", "5e-1"),
        ("007", "7"),
    ] {
        assert!(
            order(&number(a).unwrap(), &number(b).unwrap()).is_eq(),
            "{a} and {b}"
        );
    }
    for word in ["", "NaN", "inf", "1e", "a1", "1.2.3", "--1"] {
        assert!(number(word).is_none(), "{word}");
    }
}

/// Text orders written down by hand, so that they do not depend on any library.
/// An accented letter sorts with its base letter, not after z.
#[test]
fn text_order_of_accented_words() {
    let csv = "V\nzebra\nÖl\nål\noak\népée\nedge\nПар\n";
    for (filter, expected) in [
        ("V<öl", "ål\noak\népée\nedge\n"),
        ("V>=öl", "zebra\nÖl\nПар\n"),
        ("V>edge", "zebra\nÖl\noak\népée\nПар\n"),
        ("V<=ÅL", "ål\n"),
        ("V=", ""),
    ] {
        list_raw(csv, &["--filter", filter])
            .success()
            .stdout(expected);
    }
}
