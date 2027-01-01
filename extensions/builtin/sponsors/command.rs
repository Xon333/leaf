use crate::{prmedia, sponsors};
use std::process::ExitCode;

pub fn sponsors(args: &[String]) -> ExitCode {
    if args[0] == "sponsor" {
        sponsor_command(&args[1..])
    } else {
        sponsors_command(&args[1..])
    }
}

const SPONSOR_URL: &str = "https://leaf.dipxsy.app/sponsor";

fn sponsor_command(rest: &[String]) -> ExitCode {
    if !rest.is_empty() {
        eprintln!("Usage: leaf sponsor");
        return ExitCode::from(2);
    }
    match prmedia::open(SPONSOR_URL) {
        Ok(()) => {
            println!("Opening {SPONSOR_URL}. Thank you for backing leaf.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("leaf: couldn't open a browser ({e}). Visit {SPONSOR_URL} to sponsor leaf.");
            ExitCode::FAILURE
        }
    }
}

fn sponsors_command(rest: &[String]) -> ExitCode {
    if !rest.is_empty() {
        eprintln!("Usage: leaf sponsors");
        return ExitCode::from(2);
    }
    match sponsors::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("leaf: {e}");
            ExitCode::FAILURE
        }
    }
}
