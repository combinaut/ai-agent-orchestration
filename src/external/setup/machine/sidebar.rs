use super::super::{Error, Layout, Path, PathBuf, child, fs};
use crate::domain::setup::Sidebar;

#[derive(PartialEq, Eq)]
enum HerdrServer {
    Online,
    Offline,
}

fn herdr_server(bin: &Path) -> Result<HerdrServer, Error> {
    let output = child::run(bin, |command| command.args(["workspace", "list"]))?;
    if output.exit_status.success() {
        return Ok(HerdrServer::Online);
    }
    let reply = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if reply.contains("server_not_running") {
        return Ok(HerdrServer::Offline);
    }
    Err(Error::Probe(format!(
        "cannot check Herdr server ({}): {}",
        output.exit_status,
        reply.trim()
    )))
}

fn radar_root(bin: &Path) -> Result<Option<PathBuf>, Error> {
    let output = child::run(bin, |command| command.args(["plugin", "list", "--json"]))?;
    if !output.exit_status.success() {
        return Err(Error::Probe(format!(
            "herdr plugin list --json ({}): {}",
            output.exit_status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let invalid = || Error::Probe("invalid Herdr plugin list JSON".into());
    let listing: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|_| invalid())?;
    let plugins = listing["result"]["plugins"]
        .as_array()
        .ok_or_else(invalid)?;
    let Some(radar) = plugins
        .iter()
        .find(|p| p["plugin_id"] == "hhdebb.herdr-radar")
    else {
        return Ok(None);
    };
    match radar["source"]["kind"].as_str().ok_or_else(invalid)? {
        "local" => Ok(Some(
            radar["plugin_root"].as_str().ok_or_else(invalid)?.into(),
        )),
        _ => Ok(None),
    }
}

fn managed_radar_runtime(layout: &Layout) -> Result<Option<PathBuf>, Error> {
    let path = layout.claude().join("herdr-radar-runtime");
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_dir() => path
            .canonicalize()
            .map(Some)
            .map_err(|error| Error::Read(path, error)),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::Read(path, error)),
    }
}

pub(in crate::external::setup) fn sidebar(layout: &Layout, bin: &Path) -> Result<Sidebar, Error> {
    if herdr_server(bin)? == HerdrServer::Offline {
        return Ok(Sidebar::Ready);
    }
    let root = radar_root(bin)?;
    Ok(
        if root.is_some() && root == managed_radar_runtime(layout)? {
            Sidebar::ManagedRadar
        } else {
            Sidebar::Ready
        },
    )
}
