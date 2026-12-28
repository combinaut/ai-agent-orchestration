use super::super::{
    BTreeMap, Error, Herdr, Inventory, Layout, Path, PathBuf, Settings, Source, System, Units,
    child, git, herdr_binary, list, variable,
};
use super::{open_work::selected_repo, tools::succeeds};
use crate::{domain::setup::WatcherHome, external::setup::service_home};

fn active(system: &System, path: &Path, uid: &str) -> Result<bool, Error> {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return Ok(false);
    };
    match system {
        System::Mac => launchd_loaded(uid, name.trim_end_matches(".plist")),
        System::Linux if name.ends_with("legacy-map.service") => Ok(path.is_symlink()),
        System::Linux => succeeds("systemctl", &["--user", "is-active", "--quiet", name]),
    }
}

fn launchd_loaded(uid: &str, label: &str) -> Result<bool, Error> {
    succeeds("launchctl", &["print", &format!("gui/{uid}/{label}")])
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

pub(in crate::external::setup) fn paths(text: &str) -> Result<String, Error> {
    let state = "@ORCH_CLAUDE_DIR@/coordinator/watchers/prod-context";
    let log = regex::Regex::new(&format!(r"{state}/([\w-]+\.std(?:err|out))"))
        .map_err(|e| Error::Probe(e.to_string()))?;
    let environment = regex::Regex::new(r"<key>EnvironmentVariables</key>\s*<dict>")
        .map_err(|e| Error::Probe(e.to_string()))?;
    let template = log.replace_all(text, "@ORCH_HOME@/logs/watchers/$1");
    let body = environment.replace(
        &template,
        "$0<key>ORCH_HOME</key><string>@ORCH_HOME@</string>",
    );
    Ok(body.replace(state, "@ORCH_HOME@/state/watchers").replace(
        "[Service]\n",
        "[Service]\nEnvironment=\"ORCH_HOME=@ORCH_HOME@\"\n",
    ))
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
            let template = source.text(path)?;
            Ok((dest, paths(&template)?))
        })
        .collect()
}

pub(in crate::external::setup) fn services(
    layout: &Layout,
    source: &Source,
    settings: &Settings,
    inventory: &Inventory,
    herdr: &Herdr,
) -> Result<Units, Error> {
    let mut units = installed(layout)?;
    units.migration_pending = !units.home_mismatch()
        && (!units.legacy_jobs.is_empty()
            || layout.orch.join("setup/journal/restart").try_exists()?);
    let coord = layout.claude().join("coordinator");
    units.copy_state = !units.migration_pending
        && coord.join("v2").is_dir()
        && !coord
            .join("watchers/.migration-state-copied")
            .try_exists()?;
    if units.home_mismatch() {
        return Ok(units);
    }
    units.herdr_missing = herdr_missing(layout, settings, herdr);
    let templates = if settings.services_enabled() {
        templates(layout, source, inventory)?
    } else {
        BTreeMap::new()
    };
    units.templates = templates;
    units.legacy_repo = selected_repo(layout, settings)?;
    units.revision = revision(source, settings)?;
    Ok(units)
}

pub(in crate::external::setup) fn herdr_missing(
    layout: &Layout,
    settings: &Settings,
    herdr: &Herdr,
) -> bool {
    settings.services_enabled()
        && !matches!(herdr, Herdr::Install)
        && which::which(herdr_binary(&layout.home)).is_err()
        && !settings
            .placeholders
            .get("ORCH_HERDR_BIN")
            .is_some_and(|bin| {
                let home = layout.home.to_string_lossy();
                let bin = bin.replace("${HOME}", &home).replace("$HOME", &home);
                which::which(bin).is_ok()
            })
}

pub(in crate::external::setup) fn installed(layout: &Layout) -> Result<Units, Error> {
    if !service_home::allows(&layout.home) {
        return Ok(Units {
            watcher_home: WatcherHome::Foreign,
            ..Units::default()
        });
    }
    let service_dir = service_dir(layout);
    let uid = rustix::process::geteuid().as_raw().to_string();
    let mut services = BTreeMap::new();
    for path in list(&service_dir)? {
        if managed_unit(&layout.system, &path) {
            let running = active(&layout.system, &path, &uid)?;
            services.insert(path, running);
        }
    }
    let mut legacy_jobs = vec![];
    for label in [
        "com.combinaut.coord-context-v2",
        "com.combinaut.coord-inbox-v2-context",
    ] {
        if layout.system == System::Mac && launchd_loaded(&uid, label)? {
            services.remove(&service_dir.join(format!("{label}.plist")));
            legacy_jobs.push(format!("gui/{uid}/{label}"));
        }
    }
    Ok(Units {
        service_dir,
        services,
        legacy_jobs,
        ..Units::default()
    })
}

pub(in crate::external::setup) fn revision(
    source: &Source,
    settings: &Settings,
) -> Result<String, Error> {
    if !settings.services_enabled() || !settings.path.is_file() {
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
