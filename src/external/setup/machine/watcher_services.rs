use super::super::{
    BTreeMap, Error, Inventory, Layout, Path, PathBuf, Settings, Source, System, Units, child, git,
    list, read, variable,
};
use super::succeeds;

fn active(system: &System, path: &Path, uid: &str) -> Result<bool, Error> {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return Ok(false);
    };
    match system {
        System::Mac => launchd_loaded(uid, name.trim_end_matches(".plist")),
        System::Linux if name.ends_with("legacy-map.service") => Ok(path.is_symlink()),
        System::Linux => Ok(
            succeeds("systemctl", &["--user", "is-enabled", "--quiet", name])?
                && succeeds("systemctl", &["--user", "is-active", "--quiet", name])?,
        ),
    }
}

fn launchd_loaded(uid: &str, label: &str) -> Result<bool, Error> {
    succeeds("launchctl", &["print", &format!("gui/{uid}/{label}")])
}

fn open_work(layout: &Layout) -> Result<bool, Error> {
    let saved = layout.claude().join("coordinator/open-work.json");
    if !saved.is_file() {
        return Ok(false);
    }
    let data: serde_json::Value = serde_json::from_str(&read(&saved)?).unwrap_or_default();
    for repo in data["clones"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
    {
        if legacy_scan(Path::new(repo))? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn scan_setting(path: &Path) -> Result<Option<bool>, Error> {
    if !path.is_file() {
        return Ok(None);
    }
    let table = read(path)?
        .parse::<toml::Table>()
        .map_err(|e| Error::Refused(format!("{}: {}", path.display(), e.message())))?;
    Ok(table
        .get("legacy")
        .and_then(|v| v.get("scan"))
        .and_then(toml::Value::as_bool))
}

fn legacy_scan(repo: &Path) -> Result<bool, Error> {
    let shared = scan_setting(&repo.join(".orchestration.toml"))?;
    let local = scan_setting(&repo.join(".orchestration.local.toml"))?;
    Ok(local.or(shared).unwrap_or_default())
}

fn service_dir(layout: &Layout) -> PathBuf {
    match layout.system {
        System::Mac => layout.home.join("Library/LaunchAgents"),
        System::Linux => variable("XDG_CONFIG_HOME")
            .map_or_else(|| layout.home.join(".config"), PathBuf::from)
            .join("systemd/user"),
    }
}

fn managed_unit(system: &System, path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if !(name.starts_with("orch.coord-") || name.starts_with("com.combinaut.coord-")) {
        return false;
    }
    let suffix = path.extension().and_then(|s| s.to_str());
    match system {
        System::Mac => suffix == Some("plist"),
        System::Linux => matches!(suffix, Some("service" | "timer")),
    }
}

fn templates(
    layout: &Layout,
    source: &Source,
    inventory: &Inventory,
) -> Result<BTreeMap<PathBuf, String>, Error> {
    inventory
        .sources
        .iter()
        .filter(|(_, path)| path.extension().is_some_and(|ext| ext == "template"))
        .map(|(_, path)| {
            let dest = layout.claude().join(path).with_extension("");
            Ok((dest, source.text(path)?))
        })
        .collect()
}

pub(in crate::external::setup) fn services(
    layout: &Layout,
    source: &Source,
    settings: &Settings,
    inventory: &Inventory,
) -> Result<Units, Error> {
    let service_dir = service_dir(layout);
    let uid = String::from_utf8_lossy(&child::run("id", |command| command.arg("-u"))?.stdout)
        .trim()
        .to_owned();
    let migration_pending = layout.system == System::Mac
        && (launchd_loaded(&uid, "com.combinaut.coord-context-v2")?
            || launchd_loaded(&uid, "com.combinaut.coord-inbox-v2-context")?);
    let services = list(&service_dir)?
        .into_iter()
        .filter(|path| managed_unit(&layout.system, path))
        .map(|path| {
            let running = settings.services && active(&layout.system, &path, &uid)?;
            Ok((path, running))
        })
        .collect::<Result<_, Error>>()?;
    let legacy_scan = settings.services && !settings.families.legacy && open_work(layout)?;
    let templates = if settings.services {
        templates(layout, source, inventory)?
    } else {
        BTreeMap::new()
    };
    Ok(Units {
        service_dir,
        migration_pending,
        services,
        legacy_scan,
        templates,
        revision: revision(source, settings)?,
    })
}

fn revision(source: &Source, settings: &Settings) -> Result<String, Error> {
    if !settings.services || !settings.path.is_file() {
        return Ok(String::new());
    }
    let revision = git(&source.root, &["rev-parse", source.revision])?;
    let result = child::run("cksum", |command| command.arg(&settings.path))?;
    let checksum = String::from_utf8_lossy(&result.stdout);
    let value = checksum
        .split_whitespace()
        .next()
        .ok_or_else(|| Error::Probe("cksum: missing checksum".into()))?;
    Ok(format!("{} {value}", revision.trim()))
}
