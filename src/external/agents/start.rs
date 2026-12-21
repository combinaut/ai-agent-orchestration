use super::{Error, Herdr, Result, Values};
use crate::domain::agents::start::{Prepare, Start};
use std::path::{Path, PathBuf};

pub(crate) fn start(
    client: &impl Herdr,
    request: &Start<'_>,
    settings: &Values,
    home: &Path,
) -> Result<()> {
    let (mut args, prepare) = request.plan(settings)?;
    match prepare {
        Prepare::Ready => (),
        Prepare::Pi { deepseek } => {
            let dir = cwd(client, request.pane)?;
            if deepseek && !super::git::consent(&dir)? {
                return Err(Error::Message(format!(
                    "DeepSeek is off for {}. Only the user can opt in with pi.deepseek in .orchestration.local.toml. Ask the user, do not edit the file.",
                    dir.display()
                )));
            }
        }
        Prepare::Gemini(extra) => {
            let dir = cwd(client, request.pane)?;
            let slots = &settings["ORCH_HEAVY_SLOTS_DIR"];
            super::gemini::prepare(&mut args, extra, &dir, home, slots)?;
        }
    }
    client.run(&args)
}

fn cwd(client: &impl Herdr, pane: &str) -> Result<PathBuf> {
    let row = client.query(&["pane", "get", pane])?;
    row["pane"]["cwd"]
        .as_str()
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .ok_or(Error::Invalid("pane has no absolute directory"))
}
