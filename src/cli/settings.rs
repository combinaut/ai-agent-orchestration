use crate::{SettingsError, external::settings};
use std::process::ExitCode;

pub(super) fn run(args: &[String]) -> ExitCode {
    if args == ["--open-popup"] {
        return super::open("settings");
    }
    let mut warnings = Vec::new();
    let result = match args {
        [verb, dir] if verb == "repo" => {
            settings::repository(std::path::Path::new(dir), &mut warnings)
        }
        _ => settings::global(args, &mut warnings),
    };
    for warning in warnings {
        eprintln!("WARNING: {}", settings::one_line(&warning));
    }
    match result {
        Ok(lines) => {
            print!("{lines}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ERROR: {error}");
            ExitCode::from(SettingsError::STATUS)
        }
    }
}
