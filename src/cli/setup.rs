use std::{
    io::{self, Write},
    path::PathBuf,
};

use clap::Subcommand;

use crate::{
    domain::setup::{Action, Error, plan},
    external::setup::inspect,
};

#[derive(Subcommand)]
pub(super) enum Setup {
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
    pub(super) fn run(self) -> Result<(), Error> {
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
