use csv::StringRecord;

#[derive(Debug, Clone)]
pub struct Dataset {
    pub headers: Vec<String>,
    pub records: Vec<StringRecord>,
}

impl Dataset {
    pub fn new(headers: Vec<String>, records: Vec<StringRecord>) -> Self {
        Dataset { headers, records }
    }

    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.headers
            .iter()
            .position(|h| h.eq_ignore_ascii_case(name))
    }

    pub fn headers_match(&self, other: &[String]) -> bool {
        self.headers == other
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn has_no_records(&self) -> bool {
        self.records.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use csv::StringRecord;

    fn test_dataset() -> Dataset {
        Dataset::new(
            vec!["Name".to_string(), "Age".to_string()],
            vec![
                StringRecord::from(vec!["Alice", "30"]),
                StringRecord::from(vec!["Bob", "25"]),
            ],
        )
    }

    #[test]
    fn test_dataset_new() {
        let ds = test_dataset();
        assert_eq!(ds.headers, vec!["Name", "Age"]);
        assert_eq!(ds.records.len(), 2);
    }

    #[test]
    fn test_column_index_case_insensitive() {
        let ds = test_dataset();
        assert_eq!(ds.column_index("name"), Some(0));
        assert_eq!(ds.column_index("AGE"), Some(1));
        assert_eq!(ds.column_index("Unknown"), None);
    }

    #[test]
    fn test_headers_match() {
        let ds = test_dataset();
        assert!(ds.headers_match(&[String::from("Name"), String::from("Age")]));
        assert!(!ds.headers_match(&[String::from("Name")]));
    }

    #[test]
    fn test_is_empty() {
        let ds = Dataset::new(vec!["H".to_string()], vec![]);
        assert!(ds.is_empty());
        assert!(ds.has_no_records());
    }
}
