use std::borrow::Cow;

use csv::StringRecord;

/// Escapes tab, newline and carriage return as `\t`, `\n`, `\r` so one record
/// stays on one line and fields stay tab-separated. Backslashes are left as-is.
pub fn escape_field(value: &str) -> Cow<'_, str> {
    if !value.contains(['\t', '\n', '\r']) {
        return Cow::Borrowed(value);
    }
    let mut escaped = String::with_capacity(value.len() + 4);
    for c in value.chars() {
        match c {
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            other => escaped.push(other),
        }
    }
    Cow::Owned(escaped)
}

/// Appends the selected fields of a record to `line`, tab-separated and escaped.
/// A field missing from the record is written as `missing`.
pub fn push_fields(line: &mut String, record: &StringRecord, indices: &[usize], missing: &str) {
    for (n, &idx) in indices.iter().enumerate() {
        if n > 0 {
            line.push('\t');
        }
        line.push_str(&record.get(idx).map_or(Cow::Borrowed(missing), escape_field));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_field_returns_plain_text_without_copying() {
        let plain = "你好 мир";
        assert_eq!(escape_field(plain).as_ptr(), plain.as_ptr());
    }

    #[test]
    fn escape_field_escapes_control_characters_in_any_script() {
        assert_eq!(escape_field("中\t文\nпри\rвет"), "中\\t文\\nпри\\rвет");
    }

    #[test]
    fn escape_field_keeps_backslashes() {
        assert_eq!(escape_field("C:\\data\\x.csv"), "C:\\data\\x.csv");
    }

    #[test]
    fn push_fields_joins_with_tabs_and_marks_missing() {
        let rec = StringRecord::from(vec!["a", "β\tγ"]);
        let mut line = String::from(">");
        push_fields(&mut line, &rec, &[1, 0, 5], "[N/A]");
        assert_eq!(line, ">β\\tγ\ta\t[N/A]");
    }
}
