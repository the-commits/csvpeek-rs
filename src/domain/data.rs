/// The column layout of a CSV source. Records are streamed separately.
#[derive(Debug, Clone, PartialEq)]
pub struct Schema {
    pub headers: Vec<String>,
}

impl Schema {
    pub fn new(headers: Vec<String>) -> Self {
        Schema { headers }
    }

    /// Position of the header that matches `name` caselessly, in any script.
    pub fn column_index(&self, name: &str) -> Option<usize> {
        let folded = crate::domain::text::fold(name);
        self.headers
            .iter()
            .position(|h| crate::domain::text::caseless_eq(h, &folded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> Schema {
        Schema::new(vec!["Name".to_string(), "Age".to_string()])
    }

    #[test]
    fn test_schema_new() {
        assert_eq!(schema().headers, vec!["Name", "Age"]);
    }

    #[test]
    fn test_column_index_case_insensitive() {
        let s = schema();
        assert_eq!(s.column_index("name"), Some(0));
        assert_eq!(s.column_index("AGE"), Some(1));
        assert_eq!(s.column_index("Unknown"), None);
    }

    #[test]
    fn test_column_index_in_any_script() {
        let s = Schema::new(vec!["Låt".into(), "Straße".into(), "Ονομα".into()]);
        assert_eq!(s.column_index("LÅT"), Some(0));
        assert_eq!(s.column_index("STRASSE"), Some(1));
        assert_eq!(s.column_index("ΟΝΟΜΑ"), Some(2));
    }
}
