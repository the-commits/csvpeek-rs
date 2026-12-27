use csv::StringRecord;

use crate::domain::text;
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

/// A number read from a cell or a filter value. Integers stay exact (`i128`),
/// so large IDs compare correctly; anything else numeric is an `f64`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    Int(i128),
    Float(f64),
}

impl Number {
    /// Reads a numeral. A number has at least one digit, so the words `f64` also
    /// accepts ("NaN", "inf", "infinity", in any case) stay text.
    pub fn parse(text: &str) -> Option<Number> {
        let text = text.trim();
        text.parse::<i128>()
            .map(Number::Int)
            .or_else(|_| text.parse::<f64>().map(Number::Float))
            .ok()
            .filter(|_| text.bytes().any(|b| b.is_ascii_digit()))
    }

    fn as_f64(self) -> f64 {
        match self {
            Number::Int(i) => i as f64,
            Number::Float(f) => f,
        }
    }

    /// Orders two numbers; `None` when one of them is NaN.
    pub fn compare(self, other: Number) -> Option<Ordering> {
        match (self, other) {
            (Number::Int(a), Number::Int(b)) => Some(a.cmp(&b)),
            (a, b) => a.as_f64().partial_cmp(&b.as_f64()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FilterCondition {
    pub column: String,
    pub operator: Operator,
    pub value: String,
    /// The value's canonical caseless form, used for text comparisons.
    folded: String,
    /// The value as a number, when it is one; every operator except `!=` then needs a
    /// numeric cell.
    number: Option<Number>,
}

impl FilterCondition {
    pub fn new(column: String, operator: Operator, value: String) -> Self {
        let folded = text::fold(&value);
        let number = Number::parse(&value);
        FilterCondition {
            column,
            operator,
            value,
            folded,
            number,
        }
    }

    /// Every operator derives from one comparison, so `=` is exactly `<=` and
    /// `>=`, and `!=` is exactly "not `=`".
    pub fn matches(&self, record: &StringRecord, column_index: usize) -> bool {
        let Some(cell) = record.get(column_index) else {
            return false;
        };
        let ordering = self.compare(cell);
        match self.operator {
            Operator::NotEq => ordering != Some(Ordering::Equal),
            op => ordering.is_some_and(|o| op.accepts(o)),
        }
    }

    /// Orders a cell against the filter value. A numeric filter value compares
    /// numbers and has no ordering with a non-numeric cell (`None`), so text like
    /// "N/A" never passes `>=1990` or `=1990`. A text value compares caselessly.
    fn compare(&self, cell: &str) -> Option<Ordering> {
        match self.number {
            Some(wanted) => Number::parse(cell)?.compare(wanted),
            None => Some(text::caseless_cmp(cell, &self.folded)),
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
    fn test_number_parse_and_compare() {
        assert_eq!(Number::parse(" 42 "), Some(Number::Int(42)));
        assert_eq!(Number::parse("-1.5"), Some(Number::Float(-1.5)));
        assert_eq!(Number::parse("N/A"), None);
        let big = Number::parse("9007199254740993").unwrap();
        let near = Number::parse("9007199254740992").unwrap();
        assert_eq!(big.compare(near), Some(Ordering::Greater));
        assert_eq!(
            Number::Int(2).compare(Number::Float(1.5)),
            Some(Ordering::Greater)
        );
        assert_eq!(Number::Float(f64::NAN).compare(Number::Int(1)), None);
    }

    #[test]
    fn test_nan_and_infinity_are_words_not_numbers() {
        for word in ["NaN", "nan", "inf", "-Infinity", "+INF"] {
            assert_eq!(Number::parse(word), None, "{word}");
        }
        assert_eq!(Number::parse("1e3"), Some(Number::Float(1000.0)));
        let rec = |v: &str| StringRecord::from(vec![v.to_string()]);
        assert!(cond(Operator::Eq, "Nan").matches(&rec("nan"), 0));
        assert!(!cond(Operator::NotEq, "NaN").matches(&rec("NAN"), 0));
        assert!(!cond(Operator::Eq, "inf").matches(&rec("Infinity"), 0));
        assert!(!cond(Operator::GtEq, "0").matches(&rec("inf"), 0));
    }

    #[test]
    fn test_numeric_filter_rejects_text_cells() {
        let rec = |v: &str| StringRecord::from(vec![v.to_string()]);
        let f = cond(Operator::GtEq, "1990");
        assert!(f.matches(&rec("1991"), 0));
        assert!(!f.matches(&rec("N/A"), 0));
        assert!(!f.matches(&rec(""), 0));
    }

    #[test]
    fn test_equality_is_caseless_in_any_script() {
        let rec = |v: &str| StringRecord::from(vec![v.to_string()]);
        assert!(cond(Operator::Eq, "ПРИВЕТ").matches(&rec("привет"), 0));
        assert!(cond(Operator::Eq, "STRASSE").matches(&rec("straße"), 0));
        assert!(!cond(Operator::NotEq, "ÅSA").matches(&rec("åsa"), 0));
    }

    #[test]
    fn test_operators_agree_with_each_other() {
        let rec = |v: &str| StringRecord::from(vec![v.to_string()]);
        assert!(cond(Operator::Eq, "1990").matches(&rec("1990.0"), 0));
        assert!(cond(Operator::GtEq, "banana").matches(&rec("Banana"), 0));
        assert!(cond(Operator::NotEq, "1990").matches(&rec("N/A"), 0));
        assert!(!cond(Operator::Eq, "1990").matches(&rec("N/A"), 0));
    }

    #[test]
    fn test_filter_matches_missing_column() {
        let filter = FilterCondition::new("Col".to_string(), Operator::Eq, "Val".to_string());
        let record = StringRecord::from(vec!["OnlyOne"]);
        assert!(!filter.matches(&record, 1));
    }
}
