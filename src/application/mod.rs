use anyhow::Result;

use crate::domain::data::Dataset;
use crate::domain::filter::FilterCondition;

pub struct ResolvedColumns {
    pub names: Vec<String>,
    pub indices: Vec<usize>,
}

pub fn resolve_display_columns(
    dataset: &Dataset,
    specified_columns: &Option<Vec<String>>,
) -> Result<ResolvedColumns> {
    let names = if let Some(ref cols) = specified_columns {
        let mut valid = Vec::new();
        for name in cols {
            if let Some(index) = dataset.column_index(name) {
                valid.push(dataset.headers[index].clone());
            } else {
                anyhow::bail!(
                    "Specified display column '{}' not found in CSV headers: {:?}",
                    name,
                    dataset.headers
                );
            }
        }
        if valid.is_empty() {
            anyhow::bail!("No valid display columns were specified (or provided list was empty).");
        }
        valid
    } else {
        vec![dataset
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
            dataset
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
    dataset: &Dataset,
    filters: &'a [FilterCondition],
) -> Result<Vec<ValidatedFilter<'a>>> {
    let mut validated = Vec::new();
    for filter in filters {
        if let Some(idx) = dataset.column_index(&filter.column) {
            validated.push(ValidatedFilter {
                column_index: idx,
                condition: filter,
            });
        } else {
            anyhow::bail!(
                "Filter column '{}' not found in CSV file headers: {:?}",
                filter.column,
                dataset.headers
            );
        }
    }
    Ok(validated)
}

pub fn filter_records<'a>(
    records: &'a [csv::StringRecord],
    validated_filters: &[ValidatedFilter<'_>],
) -> Vec<&'a csv::StringRecord> {
    records
        .iter()
        .filter(|record| {
            validated_filters
                .iter()
                .all(|vf| vf.condition.matches(record, vf.column_index))
        })
        .collect()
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

pub fn select_random_record(records: &[csv::StringRecord]) -> Option<&csv::StringRecord> {
    crate::domain::selection::select_random(records)
}
