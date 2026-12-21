use crate::external::{settings, update};
use serde_json::json;
use std::{io, process::ExitCode};

#[derive(clap::Subcommand)]
pub(super) enum Action {
    /// Show the latest published release.
    Check,
    /// Install the latest release and refresh skills and hooks.
    Apply,
    /// Print a SessionStart notice only when a newer release exists.
    Hook,
}

pub(super) fn run(action: Option<Action>) -> io::Result<ExitCode> {
    settings::resolved().map_err(io::Error::other)?;
    match action.unwrap_or(Action::Check) {
        Action::Check => println!(
            "{}",
            update::check(10)?.map_or_else(|| update::CURRENT.into(), |r| r.summary(8))
        ),
        Action::Apply => match update::apply(None, |s| println!("{s}"))? {
            Some(release) => println!("Updated to {}.", release.tag_name),
            None => println!("{}", update::CURRENT),
        },
        Action::Hook => {
            if let Ok(Some(release)) = update::check(3) {
                let msg = format!(
                    "Orchestrator {} available. Run orch update apply.",
                    release.tag_name
                );
                println!(
                    "{}",
                    json!({"systemMessage":msg,"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":msg}})
                );
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
