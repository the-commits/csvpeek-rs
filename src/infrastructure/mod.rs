use std::error::Error;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;

use crate::domain::data::Dataset;

pub fn parse_csv_from_reader<R: Read>(
    reader_source: R,
    load_records: bool,
) -> Result<Dataset, Box<dyn Error>> {
    let mut reader = csv::Reader::from_reader(reader_source);
    let headers = reader
        .headers()?
        .iter()
        .map(String::from)
        .collect::<Vec<String>>();
    if headers.is_empty() {
        return Err("CSV data is missing headers or is empty.".into());
    }

    if !load_records {
        return Ok(Dataset::new(headers, Vec::new()));
    }

    let mut records_data = Vec::new();
    for result in reader.records() {
        let record: csv::StringRecord = result?;
        records_data.push(record);
    }
    Ok(Dataset::new(headers, records_data))
}

pub fn load_data_from_csv(
    filepath: &PathBuf,
    load_records: bool,
) -> Result<Dataset, Box<dyn Error>> {
    let file = fs::File::open(filepath)?;
    parse_csv_from_reader(file, load_records)
}

pub fn load_data_from_stdin(load_records: bool) -> Result<Dataset, Box<dyn Error>> {
    let stdin = io::stdin();
    parse_csv_from_reader(stdin.lock(), load_records)
}

pub fn load_data_from_directory(
    dir_path: &PathBuf,
    be_quiet: bool,
    load_records: bool,
    specified_main_header_filename: &Option<String>,
) -> Result<Dataset, Box<dyn Error>> {
    let mut csv_file_paths: Vec<PathBuf> = fs::read_dir(dir_path)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().map_or(false, |ext| ext == "csv"))
        .collect();
    csv_file_paths.sort();

    if csv_file_paths.is_empty() {
        return Err(format!("No CSV files found in directory '{}'.", dir_path.display()).into());
    }

    let mut main_headers_option: Option<Vec<String>> = None;

    if let Some(filename_str) = specified_main_header_filename {
        let main_header_path = dir_path.join(filename_str);
        if !csv_file_paths.iter().any(|p| p == &main_header_path) {
            return Err(format!(
                "Specified main header file '{}' not found or is not a .csv file in directory '{}'.",
                filename_str,
                dir_path.display()
            )
            .into());
        }
        if !be_quiet {
            println!(
                "Attempting to set main headers from specified file: {}",
                main_header_path.display()
            );
        }
        match load_data_from_csv(&main_header_path, false) {
            Ok(dataset) => {
                if dataset.headers.is_empty() {
                    return Err(format!(
                        "Specified main header file '{}' is empty or has no headers.",
                        main_header_path.display()
                    )
                    .into());
                }
                main_headers_option = Some(dataset.headers);
            }
            Err(e) => {
                return Err(format!(
                    "Failed to load headers from specified main header file '{}': {}",
                    main_header_path.display(),
                    e
                )
                .into());
            }
        }
    } else {
        for path in &csv_file_paths {
            if !be_quiet {
                println!(
                    "Attempting to determine main headers from: {}",
                    path.display()
                );
            }
            match load_data_from_csv(path, false) {
                Ok(dataset) => {
                    if !dataset.headers.is_empty() {
                        main_headers_option = Some(dataset.headers);
                        break;
                    } else if !be_quiet {
                        eprintln!(
                            "Warning: File '{}' has no headers. Trying next file for main headers.",
                            path.display()
                        );
                    }
                }
                Err(e) => {
                    if !be_quiet {
                        eprintln!(
                            "Warning: Could not read file '{}' to determine main headers: {}. Trying next.",
                            path.display(),
                            e
                        );
                    }
                }
            }
        }
    }

    let final_main_headers = main_headers_option.ok_or_else(|| {
        format!(
            "Could not determine main headers from any suitable file in directory '{}'.",
            dir_path.display()
        )
    })?;

    let mut combined_records: Vec<csv::StringRecord> = Vec::new();
    let mut files_contributed_records = 0;

    if load_records {
        for path in &csv_file_paths {
            if !be_quiet {
                println!("Processing file for data: {}", path.display());
            }
            match load_data_from_csv(path, true) {
                Ok(dataset) => {
                    if dataset.headers_match(&final_main_headers) {
                        combined_records.extend(dataset.records);
                        files_contributed_records += 1;
                    } else if !be_quiet {
                        eprintln!(
                            "Warning: Headers in file '{}' do not match main headers. Skipping records from this file.",
                            path.display()
                        );
                    }
                }
                Err(e) => {
                    if !be_quiet {
                        eprintln!(
                            "Warning: Could not read or parse CSV file '{}' for records: {}. Skipping.",
                            path.display(),
                            e
                        );
                    }
                }
            }
        }
    } else {
        for path in &csv_file_paths {
            if let Ok(dataset) = load_data_from_csv(path, false) {
                if dataset.headers_match(&final_main_headers) {
                    files_contributed_records += 1;
                }
            }
        }
    }

    if files_contributed_records == 0 {
        let for_what_msg = if load_records {
            " with records"
        } else {
            " (for header consistency check)"
        };
        return Err(format!(
            "No CSV files{} matching main headers ({:?}) found/processed in directory '{}'.",
            for_what_msg,
            final_main_headers,
            dir_path.display()
        )
        .into());
    }

    Ok(Dataset::new(final_main_headers, combined_records))
}
