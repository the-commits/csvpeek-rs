#![allow(dead_code, unused_imports)]

use assert_cmd::Command;
use std::fs;
use std::path::Path;
use std::time::Duration;

#[path = "../../src/test_lock.rs"]
mod lock;
pub use lock::lock;

/// No run may hang: a run that takes longer than this fails.
pub const TIMEOUT: Duration = Duration::from_secs(60);

/// Rows of (script name, word, uppercase form) covering many writing systems.
/// The uppercase form is used by case-insensitivity tests; scripts without
/// case repeat the word.
pub const SCRIPTS: &[(&str, &str, &str)] = &[
    ("Chinese", "你好世界", "你好世界"),
    ("Japanese", "こんにちは", "こんにちは"),
    ("Korean", "안녕하세요", "안녕하세요"),
    ("Cyrillic", "привет", "ПРИВЕТ"),
    ("Greek", "γειά", "ΓΕΙΆ"),
    ("Arabic", "مرحبا", "مرحبا"),
    ("Hebrew", "שלום", "שלום"),
    ("Thai", "สวัสดี", "สวัสดี"),
    ("Devanagari", "नमस्ते", "नमस्ते"),
    ("Swedish", "åäö", "ÅÄÖ"),
    ("German", "straße", "STRASSE"),
    ("Emoji", "🎵🚀👍🏽", "🎵🚀👍🏽"),
    ("Combining", "e\u{301}cole", "E\u{301}COLE"),
];

/// CSV text with header `Script,Word` and one row per entry in SCRIPTS.
pub fn scripts_csv() -> String {
    let mut s = String::from("Script,Word\n");
    for (name, word, _) in SCRIPTS {
        s.push_str(&format!("{name},{word}\n"));
    }
    s
}

pub fn write(dir: &Path, name: &str, contents: impl AsRef<[u8]>) {
    fs::write(dir.join(name), contents).expect("write test file");
}

/// Text with paths as this system writes them: `./a.csv` is `.\a.csv` on Windows.
pub fn native(text: &str) -> String {
    text.replace('/', std::path::MAIN_SEPARATOR_STR)
}

pub fn bin() -> Command {
    let mut cmd = Command::cargo_bin(env!("CARGO_PKG_NAME")).expect("binary built");
    cmd.timeout(TIMEOUT);
    cmd
}
