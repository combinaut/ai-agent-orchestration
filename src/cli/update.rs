use crate::external::{settings, update};
use serde_json::json;
use std::{
    cell::Cell,
    io::{self, IsTerminal},
    process::ExitCode,
};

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
        Action::Check => println!("{}", update::check()?.summary()),
        Action::Apply => apply()?,
        Action::RunPopup => update::job::run()?,
        Action::OpenPopup => return Ok(super::open("update")),
        Action::Hook => {
            hook();
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn apply() -> io::Result<()> {
    let terminal = io::stderr().is_terminal();
    let active = Cell::new(false);
    let clear = || {
        if active.replace(false) && terminal {
            eprint!("\r\x1b[K");
        }
    };
    let result = update::apply(None, |line| {
        if !line.starts_with("Downloading orch  ") {
            clear();
            println!("{line}");
        } else if terminal {
            active.set(true);
            eprint!("\r\x1b[K{line}");
        } else if !active.replace(true) {
            eprintln!("Downloading orch...");
        }
    });
    clear();
    if let Some((release, _)) = result? {
        println!("Updated to {}.", release.tag_name);
    }
    Ok(())
}

fn hook() {
    let Ok(update::Offer {
        release: Some(release),
        notice,
        ..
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
