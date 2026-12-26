use crate::external::{settings, update};
use serde_json::json;
use std::{io, process::ExitCode};

#[derive(clap::Subcommand)]
pub(super) enum Action {
    /// Check for an update or a pending setup refresh.
    Check,
    /// Finish a pending refresh or install an update and refresh skills and hooks.
    Apply,
    /// Print a `SessionStart` notice only when a newer release exists.
    Hook,
    /// Open the update popup in Herdr.
    OpenPopup,
    #[command(hide = true)]
    RunPopup,
}

pub(super) fn run(action: Option<Action>) -> io::Result<ExitCode> {
    settings::resolved().map_err(io::Error::other)?;
    match action.unwrap_or(Action::Check) {
        Action::Check => println!("{}", update::check()?.summary(8)),
        Action::Apply => match update::apply(None, |s| println!("{s}"))? {
            Some((release, _)) => println!("Updated to {}.", release.tag_name),
            None => println!("{}", update::CURRENT),
        },
        Action::RunPopup => update::job::run()?,
        Action::OpenPopup => return Ok(super::open("update")),
        Action::Hook => {
            hook();
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn hook() {
    let Ok(update::Offer {
        release: Some(release),
        notice,
    }) = update::state::hook()
    else {
        return;
    };
    let mut msg = format!(
        "Orchestrator {} available. Run orch update apply.",
        release.tag_name
    );
    if let Some(notice) = notice {
        msg.push('\n');
        msg.push_str(&notice);
    }
    println!(
        "{}",
        json!({"systemMessage":msg,"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":msg}})
    );
}
