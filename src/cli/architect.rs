use crate::{
    domain::agents::{Error, Result, architect::Names},
    external::{agents::architect, settings},
    paths::Paths,
};
use std::path::PathBuf;

#[derive(clap::Subcommand)]
pub(super) enum Architect {
    /// Launch a new Claude architect.
    Start {
        area: String,
        #[arg(long)]
        cwd: Option<PathBuf>,
        #[arg(long)]
        workspace: Option<String>,
    },
    /// Print the Herdr agent name and Claude session name for an area.
    Names { area: String },
}

pub(super) fn run(action: Architect) -> Result<()> {
    match action {
        Architect::Names { area } => {
            let names = Names::new(&area)?;
            println!("{} {}", names.agent, names.session);
        }
        Architect::Start {
            area,
            cwd,
            workspace,
        } => {
            let names = Names::new(&area)?;
            let cwd = cwd.unwrap_or(std::env::current_dir()?).canonicalize()?;
            if !cwd.is_dir() {
                return Err(Error::Usage("cwd must be a directory"));
            }
            let paths = Paths::from_env().map_err(|e| Error::Message(e.to_string()))?;
            let pane = architect::start(
                &names,
                &area,
                &cwd,
                workspace.as_deref(),
                &paths.orch.state("start"),
                &settings::values()?,
            )?;
            println!("PANE {pane} SESSION {}", names.session);
        }
    }
    Ok(())
}
