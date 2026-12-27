//! Feature tests: every feature runs the real binary over all combinations of its
//! input values and checks the result against an oracle. Each feature module also
//! asserts how many combinations it ran and at least one error (exit code and stderr).

#[path = "../common/mod.rs"]
mod common;

mod compat;
mod directory;
mod encoding;
mod filtering;
mod flags;
mod output;
mod reading;
