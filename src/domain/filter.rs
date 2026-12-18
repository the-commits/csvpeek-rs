use csv::StringRecord;
use std::cmp::Ordering;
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

impl Operator {
    /// Whether a cell that compares to the filter value as `ordering` passes.
    pub fn accepts(self, ordering: Ordering) -> bool {
        match self {
            Operator::Eq => ordering.is_eq(),
            Operator::NotEq => ordering.is_ne(),
            Operator::Lt => ordering.is_lt(),
            Operator::Gt => ordering.is_gt(),
            Operator::LtEq => ordering.is_le(),
            Operator::GtEq => ordering.is_ge(),
        }
    }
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
            Operator::Eq | Operator::NotEq => {
                let equal = value_in_record.eq_ignore_ascii_case(&self.value);
                self.operator.accepts(if equal {
                    Ordering::Equal
                } else {
                    Ordering::Less
                })
            }
            _ => self
                .compare(value_in_record)
                .is_some_and(|ordering| self.operator.accepts(ordering)),
        }
    }

    /// Orders a cell against the filter value: numerically when both parse as
    /// numbers, otherwise as strings. `None` when a number is NaN.
    fn compare(&self, value_in_record: &str) -> Option<Ordering> {
        match (
            value_in_record.trim().parse::<f64>(),
            self.value.trim().parse::<f64>(),
        ) {
            (Ok(record_num), Ok(filter_num)) => record_num.partial_cmp(&filter_num),
            _ => Some(value_in_record.cmp(self.value.as_str())),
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

    fn cond(op: Operator, value: &str) -> FilterCondition {
        FilterCondition::new("Col".to_string(), op, value.to_string())
    }

    #[test]
    fn test_operator_accepts_every_ordering() {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let table = [
            (Operator::Eq, [false, true, false]),
            (Operator::NotEq, [true, false, true]),
            (Operator::Lt, [true, false, false]),
            (Operator::Gt, [false, false, true]),
            (Operator::LtEq, [true, true, false]),
            (Operator::GtEq, [false, true, true]),
        ];
        for (op, expected) in table {
            let actual = [op.accepts(Less), op.accepts(Equal), op.accepts(Greater)];
            assert_eq!(actual, expected, "{op}");
        }
    }

    #[test]
    fn test_filter_matches_every_ordering_operator_numerically() {
        let rec = |v: &str| StringRecord::from(vec![v.to_string()]);
        assert!(cond(Operator::Lt, "10").matches(&rec("9.5"), 0));
        assert!(!cond(Operator::Lt, "10").matches(&rec("10"), 0));
        assert!(cond(Operator::LtEq, "10").matches(&rec("10"), 0));
        assert!(cond(Operator::GtEq, "10").matches(&rec("10.0"), 0));
        assert!(!cond(Operator::GtEq, "10").matches(&rec("9"), 0));
        assert!(cond(Operator::Gt, "-1").matches(&rec(" 0 "), 0));
    }

    #[test]
    fn test_filter_matches_every_ordering_operator_lexicographically() {
        let rec = |v: &str| StringRecord::from(vec![v.to_string()]);
        assert!(cond(Operator::Gt, "банан").matches(&rec("яблоко"), 0));
        assert!(cond(Operator::LtEq, "b").matches(&rec("b"), 0));
        assert!(cond(Operator::GtEq, "中").matches(&rec("中"), 0));
        assert!(!cond(Operator::Lt, "a").matches(&rec("b"), 0));
    }

    #[test]
    fn test_filter_nan_never_matches_an_ordering() {
        let rec = StringRecord::from(vec!["NaN"]);
        for op in [Operator::Lt, Operator::Gt, Operator::LtEq, Operator::GtEq] {
            assert!(!cond(op, "1").matches(&rec, 0), "{op}");
        }
    }

    #[test]
    fn test_filter_matches_missing_column() {
        let filter = FilterCondition::new("Col".to_string(), Operator::Eq, "Val".to_string());
        let record = StringRecord::from(vec!["OnlyOne"]);
        assert!(!filter.matches(&record, 1));
    }
}
