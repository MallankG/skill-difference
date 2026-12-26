//! The program itself. `cli.rs` reads the command; the library does the work.

mod cli;

use std::process::ExitCode;

fn main() -> ExitCode {
    cli::start()
}
