use crate::external::agents::listing;
use std::process::ExitCode;
const INPUT_ERROR: u8 = 2;

pub(super) fn run() -> ExitCode {
    match listing::lines() {
        Ok(lines) => {
            println!("{lines}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!(
                "ERROR: herdr agent list failed: {}",
                super::one_line(&error)
            );
            ExitCode::from(INPUT_ERROR)
        }
    }
}
