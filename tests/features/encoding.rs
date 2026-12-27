//! Every character encoding of the WHATWG Encoding Standard (as implemented by
//! encoding_rs) is round-tripped through the CLI: a CSV is written in that
//! encoding, read back with `--encoding`, and must come out as the original text.

use crate::common::{bin, write, SCRIPTS};
use encoding_rs::Encoding;
use tempfile::tempdir;

/// Single-byte encodings: the test covers every character of their upper half.
const SINGLE_BYTE: &[&str] = &[
    "IBM866",
    "ISO-8859-2",
    "ISO-8859-3",
    "ISO-8859-4",
    "ISO-8859-5",
    "ISO-8859-6",
    "ISO-8859-7",
    "ISO-8859-8",
    "ISO-8859-8-I",
    "ISO-8859-10",
    "ISO-8859-13",
    "ISO-8859-14",
    "ISO-8859-15",
    "ISO-8859-16",
    "KOI8-R",
    "KOI8-U",
    "macintosh",
    "windows-874",
    "windows-1250",
    "windows-1251",
    "windows-1252",
    "windows-1253",
    "windows-1254",
    "windows-1255",
    "windows-1256",
    "windows-1257",
    "windows-1258",
    "x-mac-cyrillic",
    "x-user-defined",
];

/// Multibyte legacy encodings: the test covers every fixture word they can encode.
const MULTI_BYTE: &[&str] = &[
    "Big5",
    "EUC-JP",
    "ISO-2022-JP",
    "Shift_JIS",
    "EUC-KR",
    "GBK",
    "gb18030",
];

fn encoding(label: &str) -> &'static Encoding {
    Encoding::for_label(label.as_bytes()).unwrap_or_else(|| panic!("unknown label {label}"))
}

/// Characters a CSV cell can hold unchanged: no delimiters, quotes, controls or spaces.
fn usable(c: char) -> bool {
    !c.is_control() && !c.is_whitespace() && !matches!(c, ',' | '"' | '\u{FFFD}')
}

/// Every usable character in the upper half (0x80..=0xFF) of a single-byte encoding.
fn upper_half(enc: &'static Encoding) -> Vec<String> {
    let bytes: Vec<u8> = (0x80..=0xFF).collect();
    let (text, _) = enc.decode_without_bom_handling(&bytes);
    text.chars()
        .filter(|c| usable(*c))
        .map(String::from)
        .collect()
}

/// Every fixture word the encoding can represent without loss.
fn encodable_words(enc: &'static Encoding) -> Vec<String> {
    SCRIPTS
        .iter()
        .map(|(_, word, _)| word.to_string())
        .filter(|w| !enc.encode(w).2)
        .collect()
}

/// Writes `cells` as a two-column CSV in `enc`. The second header is built from
/// the first cell so column lookup is exercised with non-ASCII names too.
fn round_trip(label: &str, cells: Vec<String>) {
    let enc = encoding(label);
    assert!(
        cells.iter().any(|c| !c.is_ascii()),
        "{label}: no non-ASCII sample to test"
    );
    let name: String = cells.iter().find(|c| !c.is_ascii()).unwrap().clone();
    let mut csv = format!("Text,{name}\n");
    for (i, cell) in cells.iter().enumerate() {
        csv.push_str(&format!("{cell},{i}\n"));
    }
    let (bytes, _, unmappable) = enc.encode(&csv);
    assert!(!unmappable, "{label}: fixture not encodable");

    let dir = tempdir().unwrap();
    write(dir.path(), "data.csv", &bytes);
    let expected: String = cells
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{c}\t{i}\n"))
        .collect();
    bin()
        .current_dir(dir.path())
        .args(["-f", "data.csv", "--encoding", label, "--list", "--raw"])
        .args(["-c", &format!("Text,{name}")])
        .assert()
        .success()
        .stdout(expected);
}

#[test]
fn every_single_byte_encoding_round_trips_its_whole_upper_half() {
    let mut runs = 0;
    for label in SINGLE_BYTE {
        round_trip(label, upper_half(encoding(label)));
        runs += 1;
    }
    assert_eq!(runs, SINGLE_BYTE.len());
}

/// The fixture lists must name every WHATWG encoding except `replacement`,
/// which only exists to reject dangerous labels.
#[test]
fn the_fixture_covers_every_whatwg_encoding() {
    let utf: [&str; 3] = ["utf-8", "utf-16le", "utf-16be"];
    let names: std::collections::BTreeSet<&str> = SINGLE_BYTE
        .iter()
        .chain(MULTI_BYTE)
        .chain(utf.iter())
        .map(|label| encoding(label).name())
        .collect();
    assert_eq!(
        names.len(),
        SINGLE_BYTE.len() + MULTI_BYTE.len() + utf.len(),
        "duplicate label"
    );
    assert_eq!(names.len(), 39, "{names:?}");
    assert!(!names.contains("replacement"));
}

#[test]
fn every_multibyte_encoding_round_trips_the_words_it_can_encode() {
    let mut runs = 0;
    for label in MULTI_BYTE {
        round_trip(label, encodable_words(encoding(label)));
        runs += 1;
    }
    assert_eq!(runs, MULTI_BYTE.len());
}

fn utf16(text: &str, big_endian: bool, bom: bool) -> Vec<u8> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if bom {
        units.insert(0, 0xFEFF);
    }
    units
        .iter()
        .flat_map(|u| {
            if big_endian {
                u.to_be_bytes()
            } else {
                u.to_le_bytes()
            }
        })
        .collect()
}

fn all_words_csv() -> (String, String) {
    let mut csv = String::from("Word\n");
    let mut expected = String::new();
    for (_, word, _) in SCRIPTS {
        csv.push_str(&format!("{word}\n"));
        expected.push_str(&format!("{word}\n"));
    }
    (csv, expected)
}

fn run_raw(bytes: &[u8], extra: &[&str]) -> assert_cmd::assert::Assert {
    let dir = tempdir().unwrap();
    write(dir.path(), "data.csv", bytes);
    bin()
        .current_dir(dir.path())
        .args(["-f", "data.csv", "--list", "--raw"])
        .args(extra)
        .assert()
}

#[test]
fn utf16_round_trips_every_script_with_and_without_bom() {
    let (csv, expected) = all_words_csv();
    let mut runs = 0;
    for (big_endian, label) in [(false, "UTF-16LE"), (true, "UTF-16BE")] {
        for bom in [true, false] {
            let extra: &[&str] = if bom { &[] } else { &["--encoding", label] };
            run_raw(&utf16(&csv, big_endian, bom), extra)
                .success()
                .stdout(expected.clone());
            runs += 1;
        }
    }
    assert_eq!(runs, 4);
}

#[test]
fn utf8_round_trips_every_script_with_and_without_bom() {
    let (csv, expected) = all_words_csv();
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend_from_slice(csv.as_bytes());
    run_raw(&with_bom, &[]).success().stdout(expected.clone());
    run_raw(csv.as_bytes(), &[])
        .success()
        .stdout(expected.clone());
    run_raw(csv.as_bytes(), &["--encoding", "utf-8"])
        .success()
        .stdout(expected);
}

#[test]
fn utf8_bom_does_not_end_up_in_the_first_header() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice("Название,Год\nМосква,1147\n".as_bytes());
    run_raw(&bytes, &["-c", "Название"])
        .success()
        .stdout("Москва\n");
}

#[test]
fn invalid_utf8_is_replaced_instead_of_failing() {
    // "Jån" in Latin-1, read without --encoding: the row survives with U+FFFD.
    run_raw(b"Name\nJ\xe5n\nBob\n", &[])
        .success()
        .stdout("J\u{FFFD}n\nBob\n");
}

#[test]
fn latin1_with_the_right_encoding_is_decoded() {
    run_raw(b"Name\nJ\xe5n\n", &["--encoding", "latin1"])
        .success()
        .stdout("Jån\n");
}

#[test]
fn unknown_encoding_label_is_rejected() {
    run_raw(b"A\n1\n", &["--encoding", "klingon-1"])
        .code(2)
        .stderr(predicates::str::contains("Unknown encoding 'klingon-1'"));
}

/// Labels the WHATWG standard maps to the "replacement" encoding, which decodes
/// any input to a single U+FFFD: reading with them would lose every byte.
const REPLACEMENT_LABELS: [&str; 6] = [
    "replacement",
    "csiso2022kr",
    "hz-gb-2312",
    "iso-2022-cn",
    "iso-2022-cn-ext",
    "ISO-2022-KR",
];

#[test]
fn replacement_encoding_labels_are_rejected() {
    let mut runs = 0;
    for label in REPLACEMENT_LABELS {
        assert_eq!(encoding(label), encoding_rs::REPLACEMENT, "{label}");
        run_raw(b"A\n1\n", &["--encoding", label])
            .code(2)
            .stdout("")
            .stderr(predicates::str::contains(format!(
                "Unsupported encoding '{label}'"
            )));
        runs += 1;
    }
    assert_eq!(runs, REPLACEMENT_LABELS.len());
}

#[test]
fn stdin_honours_the_encoding() {
    let (bytes, _, _) = encoding("windows-1251").encode("Город\nМосква\n");
    bin()
        .args(["--list", "--raw", "--encoding", "windows-1251"])
        .write_stdin(bytes.into_owned())
        .assert()
        .success()
        .stdout("Москва\n");
}
