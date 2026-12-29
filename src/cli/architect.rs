use crate::{
    domain::agents::{Error, Herdr, Result, architect::Names, name_format::NameFormat},
    domain::open_work::owners,
    external::{
        agents::{Client, architect, claude},
        settings, status_file,
    },
    paths::Paths,
};
use std::path::PathBuf;

#[derive(clap::Subcommand)]
pub(super) enum Architect {
    /// Launch a new Claude architect.
    Start {
        /// Architect area name.
        area: String,
        /// Working directory for the architect.
        #[arg(long)]
        cwd: Option<PathBuf>,
        /// Herdr workspace ID.
        #[arg(long)]
        workspace: Option<String>,
    },
    /// Print the workspace's status file and migrate its existing name-based files.
    StatusPath {
        /// Architect workspace ID. Defaults to `HERDR_WORKSPACE_ID`.
        workspace: Option<String>,
        /// Additional legacy filename stem to migrate.
        #[arg(long = "from")]
        legacy: Vec<String>,
    },
    /// Print the Herdr agent name and Claude session name for an area.
    Names {
        /// Architect area name.
        area: String,
        /// Validate this live session name when recycling an architect.
        #[arg(long)]
        live_session: Option<String>,
    },
}

pub(super) fn run(action: Architect) -> Result<()> {
    match action {
        Architect::StatusPath { workspace, legacy } => status_path(workspace, legacy)?,
        Architect::Names { area, live_session } => {
            let values = settings::values()?;
            let names = Names::new(&area, NameFormat::settings(&values)?)?;
            let names = match live_session {
                Some(session) => names.for_live(&session, &Client::new(&values, None))?,
                None => names,
            };
            println!("{} {}", names.agent, names.session);
        }
        Architect::Start {
            area,
            cwd,
            workspace,
        } => start(&area, cwd, workspace.as_deref())?,
    }
    Ok(())
}

fn start(area: &str, cwd: Option<PathBuf>, workspace: Option<&str>) -> Result<()> {
    let cwd = cwd.unwrap_or(std::env::current_dir()?);
    let cwd = cwd
        .canonicalize()
        .map_err(|e| Error::Message(format!("{}: {e}", cwd.display())))?;
    if !cwd.is_dir() {
        return Err(Error::Usage("cwd must be a directory"));
    }
    let paths = Paths::from_env().map_err(|e| Error::Message(e.to_string()))?;
    let values = settings::values()?;
    let names = Names::new(area, NameFormat::settings(&values)?)?;
    let (pane, readiness) = architect::start(&names, area, &cwd, workspace, &paths, &values)?;
    match readiness {
        claude::Readiness::Ready => println!("PANE {pane} SESSION {}", names.session),
        claude::Readiness::NeedsTrust => {
            println!(
                "{}",
                claude::trust_notice(&pane, &cwd.display().to_string())
            );
        }
    }
    Ok(())
}

fn status_path(workspace: Option<String>, mut legacy: Vec<String>) -> Result<()> {
    let workspace = workspace
        .or_else(|| std::env::var("HERDR_WORKSPACE_ID").ok())
        .ok_or(Error::Usage("specify an architect workspace ID"))?;
    let paths = Paths::from_env().map_err(|e| Error::Message(e.to_string()))?;
    let values = settings::values()?;
    let dir = status_file::directory(paths.claude.root(), &values["ORCH_USER_TODO_STATUS_DIR"]);
    let client = Client::new(&values, None);
    if let Ok(architects) = owners::architects(&client) {
        legacy.extend(
            architects
                .names
                .iter()
                .filter(|(_, id)| *id == &workspace)
                .flat_map(|(name, _)| status_file::aliases(name, &client.name_format()))
                .filter(|alias| crate::domain::agents::close::safe(alias))
                .filter(|alias| {
                    architects
                        .names
                        .get(alias)
                        .is_none_or(|owner| owner == &workspace)
                }),
        );
    }
    legacy.extend(status_file::parked_aliases(&dir, &workspace)?);
    legacy.extend([format!("architect-{workspace}"), workspace.clone()]);
    let path = status_file::update(&dir, &workspace, &legacy, |path| Ok(path.to_path_buf()))?;
    println!("{}", path.display());
    Ok(())
}

#[test]
fn missing_architect_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let error = start("other", Some(tmp.path().join("absent")), None).unwrap_err();
    assert!(error.to_string().contains("absent"));
}
