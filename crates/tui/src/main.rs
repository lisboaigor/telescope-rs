//! `tscope`, the program of tscope.

use std::process::ExitCode;

use clap::Parser;
use tscope_tui::{Cli, run};

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("tscope: {error}");
            ExitCode::FAILURE
        }
    }
}
