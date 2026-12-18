//! Locale-independent caseless text matching (Unicode canonical caseless match,
//! D145): NFD, full case folding, NFD. "straße" matches "STRASSE", "ς" matches
//! "Σ", and a precomposed "é" matches "e" + U+0301.

use std::cmp::Ordering;

use caseless::Caseless;
use unicode_normalization::UnicodeNormalization;

fn canonical(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().nfd().default_case_fold().nfd()
}

/// The canonical caseless form of `s`, for comparing many values against it.
pub fn fold(s: &str) -> String {
    canonical(s).collect()
}

/// Orders `text` against `folded` (which must come from [`fold`]) by their
/// canonical caseless forms. Does not allocate; plain ASCII takes a fast path.
pub fn caseless_cmp(text: &str, folded: &str) -> Ordering {
    if text.is_ascii() && folded.is_ascii() {
        return text
            .bytes()
            .map(|b| b.to_ascii_lowercase())
            .cmp(folded.bytes());
    }
    canonical(text).cmp(folded.chars())
}

/// True when `text` matches `folded`, which must come from [`fold`].
pub fn caseless_eq(text: &str, folded: &str) -> bool {
    caseless_cmp(text, folded).is_eq()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_full_case_and_normalizes() {
        assert_eq!(fold("STRASSE"), fold("straße"));
        assert_eq!(fold("ΣΟΦΟΣ"), fold("σοφος"));
        assert_eq!(fold("École"), fold("e\u{301}cole"));
    }

    #[test]
    fn caseless_eq_across_scripts() {
        assert!(caseless_eq("ПРИВЕТ", &fold("привет")));
        assert!(caseless_eq("straße", &fold("STRASSE")));
        assert!(caseless_eq("你好", &fold("你好")));
        assert!(caseless_eq("Hello", &fold("hELLO")));
        assert!(!caseless_eq("Hello", &fold("Help")));
        assert!(!caseless_eq("мир", &fold("мира")));
    }

    #[test]
    fn caseless_cmp_orders_by_folded_text() {
        assert_eq!(caseless_cmp("Banana", &fold("apple")), Ordering::Greater);
        assert_eq!(caseless_cmp("apple", &fold("BANANA")), Ordering::Less);
        assert_eq!(caseless_cmp("СТРАХ", &fold("страсть")), Ordering::Greater);
        assert_eq!(caseless_cmp("straße", &fold("STRASSE")), Ordering::Equal);
    }

    #[test]
    fn non_ascii_text_can_fold_to_ascii() {
        // KELVIN SIGN folds to "k"; the ligature "ﬁ" folds to "fi".
        assert!(caseless_eq("\u{212A}", &fold("k")));
        assert!(caseless_eq("\u{FB01}x", &fold("FIX")));
    }
}
