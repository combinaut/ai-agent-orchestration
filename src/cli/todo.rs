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
    },
}

impl Command {
    pub(super) fn run(self) -> Result<(), Error> {
        let Self::Todo {
            status_dir,
            state,
            output,
            ..
        } = self
        else {
            return Err(Error::Unavailable);
        };
        crate::domain::todo::check_patterns()?;
        let config = Config::load()?;
        todo::merge(
            &status_dir.unwrap_or_else(|| config.path("ORCH_USER_TODO_STATUS_DIR", "status")),
            &state.unwrap_or_else(|| config.path("ORCH_USER_TODO_STATE", "user-todo.state.json")),
            &output.unwrap_or_else(|| config.path("ORCH_USER_TODO_OUTPUT", "user-todo.md")),
            &config.coordinator.join("todo-answers"),
        )
    }
}

pub(super) fn report(error: &Error) -> std::process::ExitCode {
    eprintln!("{error}");
    std::process::ExitCode::from(error.code())
}
