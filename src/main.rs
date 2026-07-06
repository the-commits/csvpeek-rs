mod domain;
mod infrastructure;
mod presentation;

use clap::{CommandFactory, Parser};
use std::error::Error;
use std::io::IsTerminal;

fn main() -> Result<(), Box<dyn Error>> {
    let args = presentation::Args::parse();

    let should_load_records = !args.headers;

    let dataset = {
        if let Some(dir_path) = &args.directory {
            infrastructure::load_data_from_directory(
                dir_path,
                args.raw || args.headers,
                should_load_records,
                &args.main_header_file,
            )?
        } else if let Some(file_path) = &args.data_file {
            if file_path.to_string_lossy() == "-" {
                if !args.raw && !args.headers && std::io::stdin().is_terminal() {
                    println!("Reading CSV data from stdin (specified by '-f -')...");
                }
                infrastructure::load_data_from_stdin(should_load_records)?
            } else {
                if !args.raw && !args.headers {
                    println!("Reading CSV file: {}", file_path.display());
                }
                infrastructure::load_data_from_csv(file_path, should_load_records)?
            }
        } else {
            if std::io::stdin().is_terminal() {
                presentation::Args::command().print_help()?;
                eprintln!("\nError: No input source specified. Please use -f <file>, -d <directory>, or pipe data to stdin.");
                std::process::exit(1);
            } else {
                if !args.raw && !args.headers {
                    println!("No input file specified, reading CSV data from piped stdin...");
                }
                infrastructure::load_data_from_stdin(should_load_records)?
            }
        }
    };
    let headers = dataset.headers;
    let records = dataset.records;

    if args.headers {
        if headers.is_empty() {
            eprintln!("No headers found or could be determined from the input source.");
        } else {
            for header_name in &headers {
                println!("{}", header_name);
            }
        }
        return Ok(());
    }

    if records.is_empty() {
        if !args.raw {
            println!("No data rows found.");
        }
        return Ok(());
    }

    let columns_to_display_names: Vec<String> = if let Some(ref specified_cols_args) = args.columns
    {
        let mut valid_cols = Vec::new();
        for col_name_arg in specified_cols_args {
            if let Some(found_header) = headers
                .iter()
                .find(|h| h.eq_ignore_ascii_case(col_name_arg))
            {
                valid_cols.push(found_header.clone());
            } else {
                if !args.raw {
                    eprintln!(
                        "Error: Specified display column '{}' not found in CSV headers: {:?}",
                        col_name_arg, headers
                    );
                }
                std::process::exit(1);
            }
        }
        if valid_cols.is_empty() {
            if !args.raw {
                eprintln!(
                    "Error: No valid display columns were specified (or provided list was empty)."
                );
            }
            std::process::exit(1);
        }
        valid_cols
    } else {
        vec![headers
            .first()
            .ok_or_else(|| {
                Box::<dyn Error>::from(
                    "No headers found in data (cannot determine default display column).",
                )
            })?
            .clone()]
    };

    let display_column_indices: Vec<usize> = columns_to_display_names
        .iter()
        .map(|name| {
            headers
                .iter()
                .position(|h| h == name)
                .expect("Internal error: Validated display column name not found in headers during index lookup.")
        })
        .collect();

    if args.list {
        let mut list_title = String::new();
        if !args.raw {
            let display_cols_str = columns_to_display_names.join(", ");
            let source_name_str = if let Some(dir_path) = &args.directory {
                format!("directory '{}'", dir_path.display())
            } else if let Some(file_path) = &args.data_file {
                if file_path.to_string_lossy() == "-" {
                    "stdin".to_string()
                } else {
                    format!("file '{}'", file_path.display())
                }
            } else {
                "stdin".to_string()
            };
            list_title = format!(
                "List from {} (displaying column(s): {})",
                source_name_str, display_cols_str
            );
        }

        let records_to_process_refs: Vec<&csv::StringRecord> = if let Some(filters) = &args.filter {
            let mut validated_filters: Vec<(usize, &domain::filter::FilterCondition)> = Vec::new();
            for filter in filters {
                if let Some(idx) = headers
                    .iter()
                    .position(|h| h.eq_ignore_ascii_case(&filter.column))
                {
                    validated_filters.push((idx, filter));
                } else {
                    if !args.raw {
                        eprintln!(
                            "Error: Filter column '{}' not found in CSV file headers: {:?}",
                            filter.column, headers
                        );
                    }
                    std::process::exit(1);
                }
            }

            if !args.raw && !validated_filters.is_empty() {
                let filter_descriptions: Vec<String> = filters
                    .iter()
                    .map(|f| format!("{} {} '{}'", f.column, f.operator, f.value))
                    .collect();
                list_title = format!(
                    "{} filtered where {}",
                    list_title,
                    filter_descriptions.join(" AND ")
                );
            }

            records
                .iter()
                .filter(|record| {
                    validated_filters
                        .iter()
                        .all(|(col_idx, filter)| filter.matches(record, *col_idx))
                })
                .collect()
        } else {
            records.iter().collect()
        };

        if !args.raw {
            if records_to_process_refs.is_empty() {
                if args.filter.is_some() {
                    println!("No entries matched your filter.");
                }
            } else {
                println!("{}", list_title);
                let mut lines_buffer: Vec<String> = Vec::new();
                for record_ref in &records_to_process_refs {
                    let mut current_line_values = Vec::new();
                    for &idx in &display_column_indices {
                        let value = record_ref.get(idx).unwrap_or("[N/A]");
                        current_line_values.push(value.to_string());
                    }
                    lines_buffer.push(current_line_values.join("\t"));
                }
                println!("Number of entries: {}", lines_buffer.len());
                for (index, line_str) in lines_buffer.iter().enumerate() {
                    println!("{}. {}", index + 1, line_str);
                }
            }
        } else {
            for record_ref in &records_to_process_refs {
                let mut current_line_values = Vec::new();
                for &idx in &display_column_indices {
                    let value = record_ref.get(idx).unwrap_or("");
                    current_line_values.push(value.to_string());
                }
                println!("{}", current_line_values.join("\t"));
            }
        }
    } else {
        if let Some(random_record) = domain::selection::select_random(&records) {
            let mut values_to_print = Vec::new();
            for &idx in &display_column_indices {
                let value =
                    random_record
                        .get(idx)
                        .unwrap_or_else(|| if !args.raw { "[N/A]" } else { "" });
                values_to_print.push(value.to_string());
            }

            if !args.raw {
                let display_cols_str = columns_to_display_names.join(", ");
                let source_name = if let Some(dir_path) = &args.directory {
                    format!("directory '{}'", dir_path.display())
                } else if let Some(file_path) = &args.data_file {
                    if file_path.to_string_lossy() == "-" {
                        "stdin".to_string()
                    } else {
                        format!("file '{}'", file_path.display())
                    }
                } else {
                    "stdin".to_string()
                };
                println!(
                    "Random entry (from column(s) '{}' in {}): {}",
                    display_cols_str,
                    source_name,
                    values_to_print.join("\t")
                );
            } else {
                println!("{}", values_to_print.join("\t"));
            }
        } else if !args.raw && !records.is_empty() {
            println!("Could not select a random entry (unexpected).");
        }
    }
    Ok(())
}
