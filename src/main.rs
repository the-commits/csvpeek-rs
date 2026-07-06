mod application;
mod domain;
mod infrastructure;
mod presentation;

use anyhow::Result;
use clap::{CommandFactory, Parser};
use std::io::IsTerminal;

fn main() -> Result<()> {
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
    if args.headers {
        if dataset.headers.is_empty() {
            eprintln!("No headers found or could be determined from the input source.");
        } else {
            for header_name in &dataset.headers {
                println!("{}", header_name);
            }
        }
        return Ok(());
    }

    if dataset.is_empty() {
        if !args.raw {
            println!("No data rows found.");
        }
        return Ok(());
    }

    let resolved = match application::resolve_display_columns(&dataset, &args.columns) {
        Ok(resolved) => resolved,
        Err(error) => {
            if !args.raw {
                eprintln!("Error: {error}");
            }
            std::process::exit(1);
        }
    };

    if args.list {
        let mut list_title = String::new();
        if !args.raw {
            let source_name = application::format_source_name(&args.directory, &args.data_file);
            list_title = format!(
                "List from {} (displaying column(s): {})",
                source_name,
                resolved.names.join(", ")
            );
        }

        let records_to_process = if let Some(filters) = &args.filter {
            let validated = match application::validate_filters(&dataset, filters) {
                Ok(validated) => validated,
                Err(error) => {
                    if !args.raw {
                        eprintln!("Error: {error}");
                    }
                    std::process::exit(1);
                }
            };

            if !args.raw && !validated.is_empty() {
                list_title = format!(
                    "{} filtered where {}",
                    list_title,
                    application::format_filter_descriptions(filters)
                );
            }

            application::filter_records(&dataset.records, &validated)
        } else {
            dataset.records.iter().collect()
        };

        if !args.raw {
            if records_to_process.is_empty() {
                if args.filter.is_some() {
                    println!("No entries matched your filter.");
                }
            } else {
                println!("{}", list_title);
                let mut lines_buffer: Vec<String> = Vec::new();
                for record_ref in &records_to_process {
                    let mut current_line_values = Vec::new();
                    for &idx in &resolved.indices {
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
            for record_ref in &records_to_process {
                let mut current_line_values = Vec::new();
                for &idx in &resolved.indices {
                    let value = record_ref.get(idx).unwrap_or("");
                    current_line_values.push(value.to_string());
                }
                println!("{}", current_line_values.join("\t"));
            }
        }
    } else {
        if let Some(random_record) = application::select_random_record(&dataset.records) {
            let mut values_to_print = Vec::new();
            for &idx in &resolved.indices {
                let value = random_record
                    .get(idx)
                    .unwrap_or(if !args.raw { "[N/A]" } else { "" });
                values_to_print.push(value.to_string());
            }

            if !args.raw {
                let source_name = application::format_source_name(&args.directory, &args.data_file);
                println!(
                    "Random entry (from column(s) '{}' in {}): {}",
                    resolved.names.join(", "),
                    source_name,
                    values_to_print.join("\t")
                );
            } else {
                println!("{}", values_to_print.join("\t"));
            }
        } else if !args.raw && !dataset.is_empty() {
            println!("Could not select a random entry (unexpected).");
        }
    }
    Ok(())
}
