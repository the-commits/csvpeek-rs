use std::io::{self, IsTerminal};
use std::process::ExitCode;

use csvpeek_rs::{run, Streams};

fn main() -> ExitCode {
    let streams = Streams {
        stdin: Box::new(io::stdin()),
        stdin_is_terminal: io::stdin().is_terminal(),
        stdout: &mut io::stdout().lock(),
        stdout_is_terminal: io::stdout().is_terminal(),
        stderr: &mut io::stderr().lock(),
        seed: rand::random(),
    };
    ExitCode::from(run(std::env::args_os().collect(), streams))
}
