use rand::rngs::StdRng;
use rand::SeedableRng;

use anyhow::Result;
use csv::StringRecord;

use crate::domain::data::Schema;
use crate::domain::filter::FilterCondition;

pub struct ResolvedColumns {
    pub names: Vec<String>,
    pub indices: Vec<usize>,
}

pub fn resolve_display_columns(
    schema: &Schema,
    specified_columns: &Option<Vec<String>>,
) -> Result<ResolvedColumns> {
    let names = if let Some(ref cols) = specified_columns {
        let mut valid = Vec::new();
        for name in cols {
            if let Some(index) = schema.column_index(name.trim()) {
                valid.push(schema.headers[index].clone());
            } else {
                anyhow::bail!(
                    "Specified display column '{}' not found in CSV headers: {:?}",
                    name,
                    schema.headers
                );
            }
        }
        if valid.is_empty() {
            anyhow::bail!("No valid display columns were specified (or provided list was empty).");
        }
        valid
    } else {
        vec![schema
            .headers
            .first()
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "No headers found in data (cannot determine default display column)."
                )
            })?
            .clone()]
    };

    let indices = names
        .iter()
        .map(|name| {
            schema
                .column_index(name)
                .expect("Internal error: Validated display column name not found in headers.")
        })
        .collect();

    Ok(ResolvedColumns { names, indices })
}

pub struct ValidatedFilter<'a> {
    pub column_index: usize,
    pub condition: &'a FilterCondition,
}

pub fn validate_filters<'a>(
    schema: &Schema,
    filters: &'a [FilterCondition],
) -> Result<Vec<ValidatedFilter<'a>>> {
    let mut validated = Vec::new();
    for filter in filters {
        if let Some(idx) = schema.column_index(&filter.column) {
            validated.push(ValidatedFilter {
                column_index: idx,
                condition: filter,
            });
        } else {
            anyhow::bail!(
                "Filter column '{}' not found in CSV file headers: {:?}",
                filter.column,
                schema.headers
            );
        }
    }
    Ok(validated)
}

/// True when the record satisfies every filter (AND); true for no filters.
pub fn matches_all(record: &StringRecord, validated_filters: &[ValidatedFilter<'_>]) -> bool {
    validated_filters
        .iter()
        .all(|vf| vf.condition.matches(record, vf.column_index))
}

pub fn format_source_name(
    directory: &Option<std::path::PathBuf>,
    data_file: &Option<std::path::PathBuf>,
) -> String {
    if let Some(dir_path) = directory {
        format!("directory '{}'", dir_path.display())
    } else if let Some(file_path) = data_file {
        if file_path.to_string_lossy() == "-" {
            "stdin".to_string()
        } else {
            format!("file '{}'", file_path.display())
        }
    } else {
        "stdin".to_string()
    }
}

pub fn format_filter_descriptions(filters: &[FilterCondition]) -> String {
    filters
        .iter()
        .map(|f| format!("{} {} '{}'", f.column, f.operator, f.value))
        .collect::<Vec<_>>()
        .join(" AND ")
}

/// Picks one item uniformly at random in a single pass. The seed decides which.
pub fn pick_random<T>(items: impl IntoIterator<Item = T>, seed: u64) -> Option<T> {
    crate::domain::selection::select_random(items, &mut StdRng::seed_from_u64(seed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::filter::Operator;

    fn schema() -> Schema {
        Schema::new(vec!["Name".into(), "Город".into(), "年".into()])
    }

    #[test]
    fn resolves_default_column_to_first_header() {
        let r = resolve_display_columns(&schema(), &None).unwrap();
        assert_eq!(r.names, vec!["Name"]);
        assert_eq!(r.indices, vec![0]);
    }

    #[test]
    fn resolves_non_latin_columns() {
        let cols = Some(vec!["年".to_string(), "Город".to_string()]);
        let r = resolve_display_columns(&schema(), &cols).unwrap();
        assert_eq!(r.indices, vec![2, 1]);
    }

    #[test]
    fn trims_requested_column_names() {
        let cols = Some(vec![" Name ".to_string(), "\t年".to_string()]);
        assert_eq!(
            resolve_display_columns(&schema(), &cols).unwrap().indices,
            vec![0, 2]
        );
    }

    #[test]
    fn rejects_unknown_display_and_filter_columns() {
        assert!(resolve_display_columns(&schema(), &Some(vec!["Nope".into()])).is_err());
        let filters = vec![FilterCondition::new(
            "Nope".into(),
            Operator::Eq,
            "x".into(),
        )];
        assert!(validate_filters(&schema(), &filters).is_err());
    }

    #[test]
    fn rejects_empty_column_list_and_missing_headers() {
        assert!(resolve_display_columns(&schema(), &Some(vec![])).is_err());
        assert!(resolve_display_columns(&Schema::new(vec![]), &None).is_err());
    }

    #[test]
    fn describes_sources() {
        use std::path::PathBuf;
        let some = |p: &str| Some(PathBuf::from(p));
        assert_eq!(format_source_name(&some("d"), &None), "directory 'd'");
        assert_eq!(format_source_name(&None, &some("-")), "stdin");
        assert_eq!(format_source_name(&None, &some("f.csv")), "file 'f.csv'");
        assert_eq!(format_source_name(&None, &None), "stdin");
    }

    #[test]
    fn matches_all_applies_and_logic() {
        let f1 = FilterCondition::new("Name".into(), Operator::Eq, "a".into());
        let f2 = FilterCondition::new("年".into(), Operator::GtEq, "2000".into());
        let filters = vec![f1, f2];
        let validated = validate_filters(&schema(), &filters).unwrap();
        assert!(matches_all(
            &StringRecord::from(vec!["a", "x", "2001"]),
            &validated
        ));
        assert!(!matches_all(
            &StringRecord::from(vec!["a", "x", "1999"]),
            &validated
        ));
        assert!(matches_all(&StringRecord::from(vec!["z", "x", "1"]), &[]));
    }
}
