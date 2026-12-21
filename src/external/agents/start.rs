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
            if deepseek
                && !super::git::consent(&dir).map_err(|e| {
                    Error::Message(format!("DeepSeek is off: cannot verify opt-in: {e}"))
                })?
            {
                return Err(Error::Message(format!(
                    "DeepSeek is off for {}. Only the user can opt a repo in with pi.deepseek in .orchestration.local.toml. Ask the user; do not edit the file.",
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
    let row = client.query(&["pane", "get", pane]).map_err(|e| {
        Error::Message(format!(
            "cannot read the directory of pane {pane} with herdr: {e}"
        ))
    })?;
    row["pane"]["cwd"]
        .as_str()
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .ok_or_else(|| Error::Message(format!("pane {pane} has no absolute directory")))
}
