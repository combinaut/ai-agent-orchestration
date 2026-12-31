use crate::{
    domain::todo::Error,
    external::todo::{self, Config},
};
use std::{path::PathBuf, process::ExitCode};

#[derive(clap::Subcommand)]
pub(super) enum Action {
    /// Confirm a question from a to-do check.
    Keep { id: String },
}

#[derive(clap::Subcommand)]
pub(super) enum Command {
    /// Open the interactive to-do list or merge architect waits.
    #[command(alias = "user-todo")]
    Todo {
        #[command(subcommand)]
        action: Option<Action>,
        /// Display the list on this terminal.
        #[arg(long)]
        popup: bool,
        /// Open the to-do popup in Herdr.
        #[arg(long)]
        open_popup: bool,
        /// Show sample items in an isolated directory.
        #[arg(long)]
        demo: bool,
        /// Directory of architect status files.
        #[arg(long)]
        status_dir: Option<PathBuf>,
        /// Path to the to-do state file.
        #[arg(long)]
        state: Option<PathBuf>,
        /// Path to the published list.
        #[arg(long)]
        output: Option<PathBuf>,
        /// Herdr pane ID for the list.
        #[arg(long)]
        pane: Option<String>,
        /// Watch the published list in the terminal.
        #[arg(long)]
        follow: bool,
    },
}

impl Command {
    pub(super) fn run(self) -> Result<ExitCode, Error> {
        let Self::Todo {
            action,
            popup,
            open_popup,
            demo,
            status_dir,
            state,
            output,
            pane,
            follow,
        } = self;
        if open_popup {
            return Ok(super::open("todo"));
        }
        let interactive = popup || demo || (!follow && default_popup());
        crate::domain::todo::check_patterns()?;
        let config = Config::load()?;
        let files = files(&config, status_dir, state, output);
        if let Some(Action::Keep { id }) = action {
            todo::review::keep(&files, &config.herdr(), &id)?;
            return Ok(ExitCode::SUCCESS);
        }
        if interactive {
            return Ok(crate::tui::todo::run(todo::Store::new(
                files, &config, pane, demo,
            )?)?);
        }
        if follow {
            files.follow(&config, pane)?;
            return Ok(ExitCode::SUCCESS);
        }
        files.merge(&config.herdr())?;
        Ok(ExitCode::SUCCESS)
    }
}

pub(super) fn report(error: &Error) -> std::process::ExitCode {
    eprintln!("{error}");
    std::process::ExitCode::from(error.code())
}

fn files(
    config: &Config,
    status_dir: Option<PathBuf>,
    state: Option<PathBuf>,
    output: Option<PathBuf>,
) -> todo::Files {
    let status = status_dir.unwrap_or_else(|| config.status_dir());
    let state =
        state.unwrap_or_else(|| config.path("ORCH_USER_TODO_STATE", "user-todo.state.json"));
    let output = output.unwrap_or_else(|| config.path("ORCH_USER_TODO_OUTPUT", "user-todo.md"));
    let queue = config.coordinator.join("todo-answers");
    todo::Files {
        status,
        state: config.paths.claude.runtime_file(state),
        output: config.paths.claude.runtime_file(output),
        queue,
        questions: config.path("ORCH_USER_QUESTIONS_DIR", "questions"),
    }
}

fn default_popup() -> bool {
    let mut args = std::env::args_os().skip(1);
    args.next().is_some_and(|s| s == "todo") && args.next().is_none() && super::interactive()
}
