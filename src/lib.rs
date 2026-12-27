//! The engine behind the command `csvpeek-rs`, which searches, filters, lists and samples
//! CSV data. [`run`] is the whole program, with its input and output passed in.
//!
//! The library exists for the program itself and for its tests. Only the command line
//! follows Semantic Versioning: this interface may change in any version.

mod application;
mod domain;
mod infrastructure;
mod presentation;
#[cfg(test)]
mod test_support;

pub use presentation::run::{run, Streams};
