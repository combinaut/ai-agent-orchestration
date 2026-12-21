use super::super::{Error, Layout, Path, PathBuf, child, fs};
use crate::domain::setup::Sidebar;

#[derive(PartialEq, Eq)]
enum HerdrServer {
    Online,
    Offline,
}

fn herdr_server(bin: &Path) -> Result<HerdrServer, Error> {
    let output = child::run(bin, |command| command.args(["workspace", "list"]))?;
    if output.status.success() {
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
        output.status,
        reply.trim()
    )))
}

fn radar(layout: &Layout, bin: &Path) -> Result<Sidebar, Error> {
    let output = child::run(bin, |command| command.args(["plugin", "list", "--json"]))?;
    if !output.status.success() {
        return Err(Error::Probe(format!(
            "herdr plugin list --json ({}): {}",
            output.status,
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
        return Ok(Sidebar::Ready);
    };
    match radar["source"]["kind"].as_str().ok_or_else(invalid)? {
        "local" => {
            let root = radar["plugin_root"].as_str().ok_or_else(invalid)?;
            if managed_radar_runtime(layout)?.as_deref() == Some(Path::new(root)) {
                Ok(Sidebar::ManagedRadar)
            } else {
                Ok(Sidebar::LocalRadar)
            }
        }
        "github" => Ok(Sidebar::GithubRadar),
        _ => Ok(Sidebar::Ready),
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
    radar(layout, bin)
}
