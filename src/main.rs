mod application;
mod domain;
mod infrastructure;
mod presentation;
#[cfg(test)]
mod test_support;

use std::io::{self, BufWriter, IsTerminal, Write};
use std::process::ExitCode;

use clap::Parser;

use presentation::run::{exit_code, run};

fn main() -> ExitCode {
    let args = presentation::Args::parse();
    let stdin_is_terminal = io::stdin().is_terminal();
    let mut out = BufWriter::new(io::stdout().lock());
    let mut err = io::stderr().lock();

    let stdin = Box::new(io::stdin().lock());
    let result = run(&args, stdin, stdin_is_terminal, &mut out, &mut err);
    // Flush before reporting: buffered output must not be lost on any exit path.
    let flushed = out.flush();
    ExitCode::from(exit_code(result, flushed, &mut err))
}
