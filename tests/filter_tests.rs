//! Filter semantics across scripts, numbers and operator parsing.
mod common;

use common::{bin, scripts_csv, write, SCRIPTS};
use predicates::prelude::*;
use tempfile::tempdir;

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
