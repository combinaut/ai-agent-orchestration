use crate::{
    domain::open_work::{self, Error, Result, owners},
    external::{
        agents::Client,
        open_work::{Local, snapshot, statuses},
        settings,
    },
    paths::Paths,
};
use std::{
    process::ExitCode,
    time::{Duration, Instant},
};

#[derive(clap::Subcommand, Clone, Copy)]
pub(super) enum Action {
    /// List the main clone directories.
    Clones,
    /// List GitHub repositories.
    Repos,
    /// Print workspace and pane JSON.
    Workspaces,
    /// Map checked-out branches to architect labels.
    Branches,
    /// Map architect names and titles to workspace IDs.
    Architects,
    /// Map open pull requests to architect workspace IDs.
    Owners,
}
pub(super) fn run(action: Action) -> ExitCode {
    match execute(action) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ERROR: {error}");
            ExitCode::FAILURE
        }
    }
}
fn adapter(end: Instant) -> Result<Client> {
    let values = settings::values()?;
    match values["ORCH_ENV"].as_str() {
        "" | "herdr" => Ok(Client::new(&values, Some(end))),
        "none" => Err(Error::Unavailable("install.env is \"none\"".into())),
        name => Err(Error::Unavailable(format!(
            "env adapter {name} does not support open work"
        ))),
    }
}
fn execute(action: Action) -> Result<String> {
    let paths = Paths::from_env().map_err(|e| Error::Unavailable(e.to_string()))?;
    let path = paths
        .claude
        .runtime_file(paths.claude.root().join("coordinator/open-work.json"));
    let end = Instant::now() + Duration::from_secs(45);
    let git = Local(end);
    if matches!(action, Action::Architects | Action::Owners) {
        let architects = owners::architects(&adapter(end)?)?;
        if matches!(action, Action::Architects) {
            return Ok(serde_json::to_string(&architects)?);
        }
        let dir = std::env::var_os("ORCH_USER_TODO_STATUS_DIR")
            .filter(|s| !s.is_empty())
            .map_or_else(
                || paths.claude.root().join("coordinator/status"),
                std::path::PathBuf::from,
            );
        return Ok(serde_json::to_string(&statuses(&dir, &architects)?.names)?);
    }
    let work = adapter(end).and_then(|client| open_work::load(&client, &git));
    if matches!(action, Action::Branches) {
        return Ok(serde_json::to_string(&owners::branches(&work?, &git)?)?);
    }
    if matches!(action, Action::Workspaces) {
        return Ok(serde_json::to_string(&work?)?);
    }
    let found = snapshot(work.and_then(|w| open_work::discover(&w, &git)), &path)?;
    let rows = if matches!(action, Action::Clones) {
        found.clones
    } else {
        found.repos
    };
    Ok(rows.join("\n"))
}
