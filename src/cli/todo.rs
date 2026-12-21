use crate::{
    domain::todo::Error,
    external::todo::{self, Config},
};
use std::{path::PathBuf, process::ExitCode};

#[derive(clap::Subcommand)]
pub(super) enum Command {
    /// Report unavailable question screen and pane actions.
    #[command(disable_help_flag = true)]
    AskUserQuestion {
        #[arg(allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Open the interactive to-do list or merge architect waits.
    #[command(alias = "user-todo")]
    Todo {
        /// Display the list on this terminal.
        #[arg(long)]
        popup: bool,
        /// Open the to-do pane in Herdr.
        #[arg(long)]
        open_popup: bool,
        /// Show sample items in an isolated directory.
        #[arg(long)]
        demo: bool,
        #[arg(long)]
        status_dir: Option<PathBuf>,
        #[arg(long)]
        state: Option<PathBuf>,
        #[arg(long)]
        output: Option<PathBuf>,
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
            popup,
            open_popup,
            demo,
            status_dir,
            state,
            output,
            pane,
            follow,
        } = self
        else {
            return Err(Error::Unavailable);
        };
        if open_popup {
            return Ok(super::open("todo"));
        }
        let interactive = popup || demo || (!follow && default_popup());
        crate::domain::todo::check_patterns()?;
        let config = Config::load()?;
        let files = files(&config, status_dir, state, output);
        if interactive {
            return Ok(crate::tui::todo::run(todo::Store::new(
                files, &config, pane, demo,
            )?)?);
        }
        if follow {
            files.follow(&config, pane)?;
            return Ok(ExitCode::SUCCESS);
        }
        todo::merge(&files.status, &files.state, &files.output, &files.queue)?;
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
    let status = status_dir.unwrap_or_else(|| config.path("ORCH_USER_TODO_STATUS_DIR", "status"));
    let state =
        state.unwrap_or_else(|| config.path("ORCH_USER_TODO_STATE", "user-todo.state.json"));
    let output = output.unwrap_or_else(|| config.path("ORCH_USER_TODO_OUTPUT", "user-todo.md"));
    let queue = config.coordinator.join("todo-answers");
    todo::Files {
        status,
        state,
        output,
        queue,
        questions: config.path("ORCH_USER_QUESTIONS_DIR", "questions"),
    }
}

fn default_popup() -> bool {
    let mut args = std::env::args_os().skip(1);
    args.next().is_some_and(|s| s == "todo") && args.next().is_none() && super::interactive()
}
