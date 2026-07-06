use csv::StringRecord;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Operator {
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
}

impl fmt::Display for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Operator::Eq => write!(f, "="),
            Operator::NotEq => write!(f, "!="),
            Operator::Lt => write!(f, "<"),
            Operator::Gt => write!(f, ">"),
            Operator::LtEq => write!(f, "<="),
            Operator::GtEq => write!(f, ">="),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FilterCondition {
    pub column: String,
    pub operator: Operator,
    pub value: String,
}

impl FilterCondition {
    pub fn new(column: String, operator: Operator, value: String) -> Self {
        FilterCondition {
            column,
            operator,
            value,
        }
    }

    pub fn matches(&self, record: &StringRecord, column_index: usize) -> bool {
        let Some(value_in_record) = record.get(column_index) else {
            return false;
        };

        match self.operator {
            Operator::Eq => value_in_record.eq_ignore_ascii_case(&self.value),
            Operator::NotEq => !value_in_record.eq_ignore_ascii_case(&self.value),
            Operator::Lt | Operator::Gt | Operator::LtEq | Operator::GtEq => {
                match (
                    value_in_record.trim().parse::<f64>(),
                    self.value.trim().parse::<f64>(),
                ) {
                    (Ok(record_num), Ok(filter_num)) => match self.operator {
                        Operator::Lt => record_num < filter_num,
                        Operator::Gt => record_num > filter_num,
                        Operator::LtEq => record_num <= filter_num,
                        Operator::GtEq => record_num >= filter_num,
                        _ => false,
                    },
                    _ => match self.operator {
                        Operator::Lt => value_in_record < self.value.as_str(),
                        Operator::Gt => value_in_record > self.value.as_str(),
                        Operator::LtEq => value_in_record <= self.value.as_str(),
                        Operator::GtEq => value_in_record >= self.value.as_str(),
                        _ => false,
                    },
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use csv::StringRecord;

    #[test]
    fn test_operator_display() {
        assert_eq!(Operator::Eq.to_string(), "=");
        assert_eq!(Operator::NotEq.to_string(), "!=");
        assert_eq!(Operator::Lt.to_string(), "<");
        assert_eq!(Operator::Gt.to_string(), ">");
        assert_eq!(Operator::LtEq.to_string(), "<=");
        assert_eq!(Operator::GtEq.to_string(), ">=");
    }

    #[test]
    fn test_filter_matches_eq() {
        let filter = FilterCondition::new("Col".to_string(), Operator::Eq, "Value".to_string());
        let record = StringRecord::from(vec!["Value", "Other"]);
        assert!(filter.matches(&record, 0));
        assert!(!filter.matches(&record, 1));
    }

    #[test]
    fn test_filter_matches_eq_case_insensitive() {
        let filter = FilterCondition::new("Col".to_string(), Operator::Eq, "value".to_string());
        let record = StringRecord::from(vec!["VALUE"]);
        assert!(filter.matches(&record, 0));
    }

    #[test]
    fn test_filter_matches_not_eq() {
        let filter = FilterCondition::new("Col".to_string(), Operator::NotEq, "Value".to_string());
        let record = StringRecord::from(vec!["Other"]);
        assert!(filter.matches(&record, 0));
    }

    #[test]
    fn test_filter_matches_numeric_comparison() {
        let filter = FilterCondition::new("Col".to_string(), Operator::Gt, "10".to_string());
        let record = StringRecord::from(vec!["15"]);
        assert!(filter.matches(&record, 0));

        let record = StringRecord::from(vec!["5"]);
        assert!(!filter.matches(&record, 0));
    }

    #[test]
    fn test_filter_matches_lexicographic_fallback() {
        let filter = FilterCondition::new("Col".to_string(), Operator::Lt, "banana".to_string());
        let record = StringRecord::from(vec!["apple"]);
        assert!(filter.matches(&record, 0));
    }

    #[test]
    fn test_filter_matches_missing_column() {
        let filter = FilterCondition::new("Col".to_string(), Operator::Eq, "Val".to_string());
        let record = StringRecord::from(vec!["OnlyOne"]);
        assert!(!filter.matches(&record, 1));
    }
}
