use super::{
    BTreeMap, Command, Error, Herdr, Integration, Inventory, Layout, Path, PathBuf, Settings,
    Source, System, Units, child, env, fs, git, list, read, variable,
};
use crate::domain::setup::Sidebar;
use rustix::process::{Pid, test_kill_process};

fn succeeds(tool: &str, args: &[&str]) -> Result<bool, Error> {
    Ok(child::run(Command::new(tool).args(args))?.status.success())
}

pub(super) fn lock(path: &Path) -> Result<Option<u32>, Error> {
    if !path.is_symlink() {
        if path.try_exists()? {
            return Err(Error::Refused(format!("cannot take {}", path.display())));
        }
        return Ok(None);
    }
    let target = fs::read_link(path)?;
    let Some(pid) = target
        .to_string_lossy()
        .parse::<u32>()
        .ok()
        .filter(|pid| *pid > 0)
    else {
        return Ok(None);
    };
    let Some(owner) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return Ok(None);
    };
    match test_kill_process(owner) {
        Ok(()) => Ok(Some(pid)),
        Err(rustix::io::Errno::SRCH) => Ok(None),
        Err(error) => Err(Error::Read(path.into(), error.into())),
    }
}

fn executable(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    env::split_paths(&env::var_os("PATH")?)
        .map(|p| p.join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Version(u32, u32, u32);

impl std::str::FromStr for Version {
    type Err = ();
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let version = text
            .split_whitespace()
            .find(|s| s.contains('.'))
            .ok_or(())?;
        let mut parts = version.trim_start_matches('v').split('.');
        let major = parts.next().ok_or(())?.parse().map_err(|_| ())?;
        let minor = parts.next().ok_or(())?.parse().map_err(|_| ())?;
        let patch = parts
            .next()
            .and_then(|p| p.parse().ok())
            .unwrap_or_default();
        Ok(Self(major, minor, patch))
    }
}

fn herdr(home: &Path, bin: &Path) -> Result<Herdr, Error> {
    if !bin.try_exists()? {
        return Ok(Herdr::Install);
    }
    let version = Some(child::run(Command::new(bin).arg("--version"))?)
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|text| text.parse::<Version>().ok());
    Ok(match version {
        Some(v) if v >= Version(0, 9, 5) => Herdr::Current,
        Some(v) if v >= Version(0, 9, 0) => Herdr::Older,
        _ if bin.canonicalize().ok() == home.join(".local/bin/herdr").canonicalize().ok() => {
            Herdr::Install
        }
        _ => Herdr::Foreign,
    })
}

fn python_available() -> Result<bool, Error> {
    let fallbacks = env::var("ORCH_PYTHON_FALLBACKS")
        .unwrap_or_else(|_| "/opt/homebrew/bin/python3 /usr/local/bin/python3".into());
    let python = variable("ORCH_PYTHON3");
    let candidates = python
        .iter()
        .map(String::as_str)
        .chain(["python3"])
        .chain(fallbacks.split_whitespace())
        .chain(["python3.14", "python3.13", "python3.12", "python3.11"]);
    let args = [
        "-I",
        "-B",
        "-S",
        "-c",
        "import sys;sys.exit(sys.version_info < (3,11))",
    ];
    for candidate in candidates {
        if executable(candidate).is_some() && succeeds(candidate, &args)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn plugin_source(line: &str) -> Option<(String, String)> {
    let id = line.strip_prefix("- ")?.split_whitespace().next()?;
    let (_, suffix) = line.rsplit_once('[')?;
    Some((id.into(), suffix.strip_suffix(']')?.into()))
}

#[derive(PartialEq, Eq)]
enum HerdrServer {
    Online,
    Offline,
}

fn herdr_server(bin: &Path) -> Result<HerdrServer, Error> {
    let output = child::run(Command::new(bin).args(["workspace", "list"]))?;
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

fn radar_root(bin: &Path) -> Result<Option<PathBuf>, Error> {
    let output = child::run(Command::new(bin).args(["plugin", "list", "--json"]))?;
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

pub(super) fn sidebar(layout: &Layout, bin: &Path) -> Result<Sidebar, Error> {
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

fn font(layout: &Layout, root: &Path) -> Result<Option<PathBuf>, Error> {
    let dir = match layout.system {
        System::Mac => "Library/Fonts",
        System::Linux => ".local/share/fonts",
    };
    let name = "HerdrSidebarIcons-Regular.ttf";
    let font = layout.home.join(dir).join(name);
    if font.is_symlink()
        || !font.is_file()
        || fs::read(&font)? != fs::read(root.join("env/herdr/agents-plugin/font").join(name))?
    {
        return Ok(Some(font));
    }
    Ok(None)
}

fn plugins(bin: &Path, herdr: &Herdr) -> Result<BTreeMap<String, String>, Error> {
    if !matches!(herdr, Herdr::Current | Herdr::Older) {
        return Ok(BTreeMap::new());
    }
    let listing = child::run(Command::new(bin).args(["plugin", "list"]))?;
    if !listing.status.success() {
        return Err(Error::Probe(format!(
            "herdr plugin list: {}",
            String::from_utf8_lossy(&listing.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter_map(plugin_source)
        .collect())
}

fn chrome_profile(layout: &Layout) -> Option<PathBuf> {
    let chrome = match layout.system {
        System::Mac => layout
            .home
            .join("Library/Application Support/Google/Chrome"),
        System::Linux => layout.home.join(".config/google-chrome"),
    };
    chrome.is_dir().then_some(chrome)
}

pub(super) fn integration(
    layout: &Layout,
    source: &Source,
    enabled: bool,
) -> Result<Integration, Error> {
    let chrome = chrome_profile(layout);
    if !enabled {
        return Ok(Integration {
            chrome,
            ..Integration::default()
        });
    }
    if executable("curl").is_none() || executable("python3").is_none() {
        return Err(Error::Refused("Herdr requires curl and python3".into()));
    }
    let bin = executable("herdr").unwrap_or_else(|| layout.home.join(".local/bin/herdr"));
    let herdr = herdr(&layout.home, &bin)?;
    let plugins = plugins(&bin, &herdr)?;
    let (sidebar, font) = if matches!(herdr, Herdr::Current | Herdr::Install)
        && succeeds("python3", &["-B", "-c", "import tomllib"])?
    {
        (
            if herdr == Herdr::Current {
                sidebar(layout, &bin)?
            } else {
                Sidebar::Ready
            },
            font(layout, &source.root)?,
        )
    } else {
        (Sidebar::Unavailable, None)
    };
    Ok(Integration {
        herdr,
        plugins,
        sidebar,
        font,
        chrome,
    })
}

pub(super) fn preflight() -> Result<(), Error> {
    if executable("jq").is_none() {
        return Err(Error::Refused("jq not found".into()));
    }
    if !python_available()? {
        return Err(Error::Refused("Python 3.11 or newer not found".into()));
    }
    Ok(())
}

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

pub(super) fn services(
    layout: &Layout,
    source: &Source,
    settings: &Settings,
    inventory: &Inventory,
) -> Result<Units, Error> {
    let service_dir = service_dir(layout);
    let uid = String::from_utf8_lossy(&child::run(Command::new("id").arg("-u"))?.stdout)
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
    let result = child::run(Command::new("cksum").arg(&settings.path))?;
    let checksum = String::from_utf8_lossy(&result.stdout);
    let value = checksum
        .split_whitespace()
        .next()
        .ok_or_else(|| Error::Probe("cksum: missing checksum".into()))?;
    Ok(format!("{} {value}", revision.trim()))
}
