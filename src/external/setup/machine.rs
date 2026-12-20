use super::{
    Command, Error, Facts, Herdr, Path, PathBuf, Stdio, System, env, files, fs, git, list, read,
    variable,
};
use crate::domain::setup::Sidebar;

fn succeeds(tool: &str, args: &[&str]) -> bool {
    Command::new(tool)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub(super) fn lock(path: &Path) -> Result<Option<u32>, Error> {
    if !path.is_symlink() {
        if path.try_exists()? {
            return Err(Error::Refused(format!("cannot take {}", path.display())));
        }
        return Ok(None);
    }
    let target = fs::read_link(path)?;
    Ok(target
        .to_string_lossy()
        .parse::<u32>()
        .ok()
        .filter(|pid| *pid > 0 && succeeds("ps", &["-p", &pid.to_string()])))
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

fn herdr(home: &Path, bin: &Path) -> Herdr {
    let version = Command::new(bin)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|text| text.parse::<Version>().ok());
    match version {
        Some(v) if v >= Version(0, 9, 5) => Herdr::Current,
        Some(v) if v >= Version(0, 9, 0) => Herdr::Older,
        _ if bin.canonicalize().ok() == home.join(".local/bin/herdr").canonicalize().ok() => {
            Herdr::Install
        }
        _ => Herdr::Foreign,
    }
}

fn python_available() -> bool {
    let fallbacks = env::var("ORCH_PYTHON_FALLBACKS")
        .unwrap_or_else(|_| "/opt/homebrew/bin/python3 /usr/local/bin/python3".into());
    let python = variable("ORCH_PYTHON3");
    python
        .iter()
        .map(String::as_str)
        .chain(["python3"])
        .chain(fallbacks.split_whitespace())
        .chain(["python3.14", "python3.13", "python3.12", "python3.11"])
        .any(|p| {
            succeeds(
                p,
                &[
                    "-I",
                    "-B",
                    "-S",
                    "-c",
                    "import sys;sys.exit(sys.version_info < (3,11))",
                ],
            )
        })
}

fn plugin_source(line: &str) -> Option<(String, String)> {
    let id = line.strip_prefix("- ")?.split_whitespace().next()?;
    let (_, suffix) = line.rsplit_once('[')?;
    Some((id.into(), suffix.strip_suffix(']')?.into()))
}

fn sidebar(f: &Facts, bin: &Path) -> Sidebar {
    let Ok(path) = f.claude().join("herdr-radar-runtime").canonicalize() else {
        return Sidebar::Ready;
    };
    if f.plugins.get("hhdebb.herdr-radar") == Some(&format!("local:{}", path.display()))
        && Command::new(bin)
            .args(["workspace", "list", "--json"])
            .output()
            .is_ok_and(|o| o.status.success())
    {
        return Sidebar::ManagedRadar;
    }
    Sidebar::Ready
}

fn font(f: &mut Facts, root: &Path) -> Result<(), Error> {
    let dir = match f.system {
        System::Mac => "Library/Fonts",
        System::Linux => ".local/share/fonts",
    };
    let name = "HerdrSidebarIcons-Regular.ttf";
    let font = f.home.join(dir).join(name);
    files::record(f, &font, false)?;
    if font.is_symlink()
        || !font.is_file()
        || fs::read(&font)? != fs::read(root.join("env/herdr/agents-plugin/font").join(name))?
    {
        f.font = Some(font);
    }
    Ok(())
}

fn inspect_herdr(f: &mut Facts, root: &Path) -> Result<(), Error> {
    if executable("curl").is_none() || executable("python3").is_none() {
        return Err(Error::Refused("Herdr requires curl and python3".into()));
    }
    let bin = executable("herdr").unwrap_or_else(|| f.home.join(".local/bin/herdr"));
    f.herdr = herdr(&f.home, &bin);
    if matches!(f.herdr, Herdr::Current | Herdr::Older) {
        let listing = Command::new(&bin).args(["plugin", "list"]).output()?;
        f.plugins = String::from_utf8_lossy(&listing.stdout)
            .lines()
            .filter_map(plugin_source)
            .collect();
    }
    if matches!(f.herdr, Herdr::Current | Herdr::Install)
        && succeeds("python3", &["-B", "-c", "import tomllib"])
    {
        f.sidebar = sidebar(f, &bin);
        font(f, root)?;
    }
    Ok(())
}

pub(super) fn preflight(f: &mut Facts, root: &Path) -> Result<(), Error> {
    if executable("jq").is_none() {
        return Err(Error::Refused("jq not found".into()));
    }
    if !python_available() {
        return Err(Error::Refused("Python 3.11 or newer not found".into()));
    }
    if !f.links_only && f.settings.herdr {
        inspect_herdr(f, root)?;
    }
    Ok(())
}

fn active(system: &System, path: &Path, uid: &str) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    match system {
        System::Mac => launchd_loaded(uid, name.trim_end_matches(".plist")),
        System::Linux if name.ends_with("legacy-map.service") => path.is_symlink(),
        System::Linux => systemd_running(name),
    }
}

fn launchd_loaded(uid: &str, label: &str) -> bool {
    succeeds("launchctl", &["print", &format!("gui/{uid}/{label}")])
}

fn systemd_running(name: &str) -> bool {
    succeeds("systemctl", &["--user", "is-enabled", "--quiet", name])
        && succeeds("systemctl", &["--user", "is-active", "--quiet", name])
}

fn open_work(f: &Facts) -> Result<bool, Error> {
    let saved = f.claude().join("coordinator/open-work.json");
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

fn platform_dirs(f: &mut Facts) -> Result<(), Error> {
    let (units, chrome) = match f.system {
        System::Mac => (
            f.home.join("Library/LaunchAgents"),
            f.home.join("Library/Application Support/Google/Chrome"),
        ),
        System::Linux => (
            variable("XDG_CONFIG_HOME")
                .map_or_else(|| f.home.join(".config"), PathBuf::from)
                .join("systemd/user"),
            f.home.join(".config/google-chrome"),
        ),
    };
    if chrome.is_dir() {
        files::record(
            f,
            &chrome.join("NativeMessagingHosts/orch.pr_tabs.json"),
            true,
        )?;
        files::record(f, &f.claude().join("chrome-pr-tabs/pr-tabs-host"), true)?;
        f.chrome = Some(chrome);
    }
    f.service_dir = units;
    Ok(())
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

fn registrations(f: &mut Facts) -> Result<(), Error> {
    let uid = String::from_utf8_lossy(&Command::new("id").arg("-u").output()?.stdout)
        .trim()
        .to_owned();
    f.migration_pending = f.system == System::Mac
        && [
            "com.combinaut.coord-context-v2",
            "com.combinaut.coord-inbox-v2-context",
        ]
        .iter()
        .any(|label| launchd_loaded(&uid, label));
    for path in list(&f.service_dir)? {
        if !managed_unit(&f.system, &path) {
            continue;
        }
        files::record(f, &path, true)?;
        f.services.insert(
            path.clone(),
            f.settings.services && active(&f.system, &path, &uid),
        );
    }
    Ok(())
}

pub(super) fn services(f: &mut Facts, root: &Path) -> Result<(), Error> {
    platform_dirs(f)?;
    registrations(f)?;
    if !f.settings.services {
        return Ok(());
    }
    if !f.settings.families.legacy {
        f.settings.families.legacy = open_work(f)?;
    }
    revision(f, root)?;
    collect_templates(f, root)
}

fn revision(f: &mut Facts, root: &Path) -> Result<(), Error> {
    let marker = f.claude().join("coordinator/watchers/.registered-revision");
    files::record(f, &marker, true)?;
    let revision = git(
        root,
        &[
            "rev-parse",
            if f.checkout == super::Checkout::Behind {
                "@{u}"
            } else {
                "HEAD"
            },
        ],
    )?;
    if f.settings.path.is_file() {
        let result = Command::new("cksum").arg(&f.settings.path).output()?;
        let checksum = String::from_utf8_lossy(&result.stdout);
        f.revision = format!(
            "{} {}",
            revision.trim(),
            checksum.split_whitespace().next().unwrap_or_default()
        );
    }
    Ok(())
}

fn collect_templates(f: &mut Facts, root: &Path) -> Result<(), Error> {
    for key in [
        "ORCH_PATH",
        "ORCH_HERDR_BIN",
        "ORCH_HERDR_SOCKET",
        "ORCH_LEGACY_MAP_REPO",
        "ORCH_PR_AUTHOR",
    ] {
        if let Some(value) = variable(key) {
            f.settings.values.insert(key.into(), value);
        }
    }
    let templates: Vec<_> = f
        .sources
        .iter()
        .filter(|(_, path)| path.extension().is_some_and(|s| s == "template"))
        .map(|(_, path)| path.clone())
        .collect();
    for path in templates {
        let dest = f.claude().join(&path).with_extension("");
        files::record(f, &dest, true)?;
        f.templates.insert(dest, files::source(f, root, &path)?);
    }
    Ok(())
}
