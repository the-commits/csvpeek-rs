use csv::StringRecord;
use rand::seq::IndexedRandom;

pub fn select_random(records: &[StringRecord]) -> Option<&StringRecord> {
    let mut rng = rand::rng();
    records.choose(&mut rng)
}

#[cfg(test)]
mod tests {
    use super::*;
    use csv::StringRecord;

    #[test]
    fn test_select_random_from_empty() {
        let empty: Vec<StringRecord> = vec![];
        assert!(select_random(&empty).is_none());
    }

    #[test]
    fn test_select_random_returns_valid_record() {
        let records = vec![
            StringRecord::from(vec!["A", "1"]),
            StringRecord::from(vec!["B", "2"]),
        ];
        let picked = select_random(&records);
        assert!(picked.is_some());
        let picked = picked.unwrap();
        assert!(picked.get(0) == Some("A") || picked.get(0) == Some("B"));
    }
}
