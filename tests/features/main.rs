//! Feature tests: every feature runs the real binary over all combinations of its
//! input values and checks the result against an oracle. Each feature module also
//! asserts at least one error. See CLAUDE.md for the rules.

#[path = "../common/mod.rs"]
mod common;

mod directory;
mod encoding;
mod filtering;
mod output;
mod reading;
