//! `tscope`, the program of telescope-rs.

use std::process::ExitCode;

use clap::Parser;
use telescope_rs_tui::{Cli, run};

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("tscope: {error}");
            ExitCode::FAILURE
        }
    }
}
