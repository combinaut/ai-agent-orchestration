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
    #[arg(long)]
    links_only: bool,
    #[arg(long,value_parser=["herdr"])]
    env: Option<String>,
}

use crate::{
    domain::setup::{Action, Error, plan},
    external::setup::inspect,
};

#[derive(Subcommand)]
enum Preview {
    /// Show local installation changes without fetching or writing.
    Plan {
        /// Checkout supplying files for a first install (defaults to current directory).
        #[arg(long)]
        source: Option<PathBuf>,
        /// Only synchronize links and shared agent rules.
        #[arg(long)]
        links_only: bool,
        /// Override the configured environment.
        #[arg(long, value_parser = ["herdr"])]
        env: Option<String>,
    },
}

impl Setup {
    pub(super) fn run(self) -> Result<ExitCode, Error> {
        if let Some(preview) = self.command {
            return preview.run().map(|()| ExitCode::SUCCESS);
        }
        let session = Session::open(self.links_only, self.env)?;
        if io::stdin().is_terminal() && io::stdout().is_terminal() {
            return crate::tui::setup::run(&session);
        }
        plain(&session)?;
        Ok(ExitCode::SUCCESS)
    }
}

fn plain(session: &Session) -> Result<(), Error> {
    let mut out = io::stdout().lock();
    let mut linked = 0;
    let mut backups = 0;
    session.apply(&session.config, |_, a| {
        if matches!(a, Action::Link(..)) {
            linked += 1;
        }
        if matches!(a, Action::Backup(_)) {
            backups += 1;
        }
        let line = a.to_string();
        let (kind, path) = line.split_once('\t').unwrap_or((&line, ""));
        let verb = match kind {
            "link" => "linked",
            "backup" => "backed up",
            "write" => "wrote",
            "merge" => "added",
            "clone" => "cloned",
            "update" => "updated",
            "register" => "registered",
            "restart" => "restarted",
            v => v,
        };
        writeln!(out, "{verb:<15} {}", path.replace('\t', " -> "))?;
        Ok(())
    })?;
    writeln!(out, "Done: {linked} linked, {backups} backed up.")?;
    Ok(())
}

impl Preview {
    fn run(self) -> Result<(), Error> {
        let Self::Plan {
            source,
            links_only,
            env,
        } = self;
        let facts = inspect(source, links_only, env)?;
        let mut out = io::stdout().lock();
        for action in plan(&facts) {
            if let Action::Refuse(reason) = action {
                return Err(Error::Refused(reason));
            }
            writeln!(out, "{action}")?;
        }
        Ok(())
    }
}
