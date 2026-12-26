mod registration;
use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
};

use crate::external::setup::Session;
use clap::{Args, Subcommand};
use std::process::ExitCode;

#[derive(Args)]
pub(super) struct Setup {
    #[command(subcommand)]
    command: Option<Preview>,
    /// Print the clone destination without installing.
    #[arg(long)]
    print_repo_path: bool,
    /// Only synchronize links and shared agent rules.
    #[arg(long)]
    links_only: bool,
    /// Override the configured environment.
    #[arg(long, value_parser = ["herdr", "none"])]
    env: Option<String>,
}

use crate::{
    domain::setup::{Action, Error, plan},
    external::setup::inspect,
};

#[derive(Subcommand)]
enum Preview {
    #[command(flatten)]
    Register(registration::Action),
    /// Show local installation changes without fetching or writing.
    Plan {
        /// Checkout supplying files for a first install (defaults to current directory).
        #[arg(long)]
        source: Option<PathBuf>,
        /// Only synchronize links and shared agent rules.
        #[arg(long)]
        links_only: bool,
        /// Override the configured environment.
        #[arg(long, value_parser = ["herdr", "none"])]
        env: Option<String>,
    },
}

impl Setup {
    pub(super) fn execute(self) -> ExitCode {
        self.run()
            .unwrap_or_else(|error| super::report_error(ExitCode::FAILURE, error))
    }
    fn run(self) -> Result<ExitCode, Error> {
        if let Some(preview) = self.command {
            if let Preview::Register(action) = preview {
                return Ok(registration::run(action));
            }
            return preview.run().map(|()| ExitCode::SUCCESS);
        }
        if self.print_repo_path {
            println!("{}", crate::external::setup::repo_path()?.display());
            return Ok(ExitCode::SUCCESS);
        }
        let interactive = io::stdin().is_terminal() && io::stdout().is_terminal();
        if interactive {
            return crate::tui::setup::run(self.links_only, self.env);
        }
        crate::external::setup::child::watch_downloads(false)?;
        let session = Session::open(self.links_only, self.env)?;
        plain::run(&session)?;
        crate::external::setup::radar_choice(&session.facts, false)?;
        Ok(ExitCode::SUCCESS)
    }
}

mod plain;

impl Preview {
    fn run(self) -> Result<(), Error> {
        let Self::Plan {
            source,
            links_only,
            env,
        } = self
        else {
            return Ok(());
        };
        let facts = inspect(source, links_only, env)?;
        let mut out = io::stdout().lock();
        let note = crate::external::setup::session_note(&facts.layout);
        if !note.is_empty() {
            writeln!(out, "note\t{note}")?;
        }
        if facts.units.home_mismatch() {
            writeln!(out, "{}", crate::domain::setup::WATCHER_HOME_NOTICE)?;
        }
        if crate::external::setup::relocating(&facts) {
            writeln!(
                out,
                "backup folder\t{}",
                crate::external::setup::backup_path(&facts.layout).display()
            )?;
        }
        for action in plan(&facts) {
            if let Action::Refuse(reason) = action {
                return Err(Error::Refused(reason));
            }
            writeln!(out, "{action}")?;
        }
        Ok(())
    }
}
