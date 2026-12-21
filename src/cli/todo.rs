use crate::{
    domain::todo::Error,
    external::todo::{self, Config},
};
use std::path::PathBuf;

#[derive(clap::Subcommand)]
pub(super) enum Command {
    /// Report unavailable question screen and pane actions.
    #[command(disable_help_flag = true)]
    AskUserQuestion {
        #[arg(allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Merge architect waits into the to-do list.
    #[command(alias = "user-todo")]
    Todo {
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
    pub(super) fn run(self) -> Result<(), Error> {
        let Self::Todo {
            status_dir,
            state,
            output,
            pane,
            follow,
        } = self
        else {
            return Err(Error::Unavailable);
        };
        crate::domain::todo::check_patterns()?;
        let config = Config::load()?;
        let status =
            status_dir.unwrap_or_else(|| config.path("ORCH_USER_TODO_STATUS_DIR", "status"));
        let state =
            state.unwrap_or_else(|| config.path("ORCH_USER_TODO_STATE", "user-todo.state.json"));
        let output = output.unwrap_or_else(|| config.path("ORCH_USER_TODO_OUTPUT", "user-todo.md"));
        let queue = config.coordinator.join("todo-answers");
        if follow {
            return todo::Files {
                status,
                state,
                output,
                queue,
                questions: config.path("ORCH_USER_QUESTIONS_DIR", "questions"),
            }
            .follow(&config, pane);
        }
        todo::merge(&status, &state, &output, &queue)
    }
}

pub(super) fn report(error: &Error) -> std::process::ExitCode {
    eprintln!("{error}");
    std::process::ExitCode::from(error.code())
}
