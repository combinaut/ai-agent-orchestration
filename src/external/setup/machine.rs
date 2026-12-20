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
fn herdr(home: &Path, bin: &Path) -> Herdr {
    let version = Command::new(bin)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let text = String::from_utf8(o.stdout).ok()?;
            let mut parts = text
                .split_whitespace()
                .find(|s| s.contains('.'))?
                .trim_start_matches('v')
                .split('.');
            Some((
                parts.next()?.parse::<u32>().ok()?,
                parts.next()?.parse::<u32>().ok()?,
                parts
                    .next()
                    .and_then(|p| p.parse::<u32>().ok())
                    .unwrap_or_default(),
            ))
        });
    match version {
        Some(v) if v >= (0, 9, 5) => Herdr::Current,
        Some(v) if v >= (0, 9, 0) => Herdr::Older,
        _ if bin.canonicalize().ok() == home.join(".local/bin/herdr").canonicalize().ok() => {
            Herdr::Install
        }
        _ => Herdr::Foreign,
    }
}
pub(super) fn preflight(f: &mut Facts, root: &Path) -> Result<(), Error> {
    if executable("jq").is_none() {
        return Err(Error::Refused("jq not found".into()));
    }
    let fallbacks = env::var("ORCH_PYTHON_FALLBACKS")
        .unwrap_or_else(|_| "/opt/homebrew/bin/python3 /usr/local/bin/python3".into());
    let python = variable("ORCH_PYTHON3");
    let mut candidates = python
        .iter()
        .map(String::as_str)
        .chain(["python3"])
        .chain(fallbacks.split_whitespace())
        .chain(["python3.14", "python3.13", "python3.12", "python3.11"]);
    if !candidates.any(|p| {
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
    }) {
        return Err(Error::Refused("Python 3.11 or newer not found".into()));
    }
    if f.links_only || !f.settings.herdr {
        return Ok(());
    }
    if executable("curl").is_none() || executable("python3").is_none() {
        return Err(Error::Refused("Herdr requires curl and python3".into()));
    }
    let managed = f.home.join(".local/bin/herdr");
    let bin = executable("herdr").unwrap_or(managed);
    f.herdr = herdr(&f.home, &bin);
    if matches!(f.herdr, Herdr::Current | Herdr::Older) {
        let listing = Command::new(&bin).args(["plugin", "list"]).output()?;
        for line in String::from_utf8_lossy(&listing.stdout).lines() {
            if let Some((_, path)) = line.rsplit_once("[local:")
                && let Some(path) = path.strip_suffix(']')
            {
                f.plugins.insert(PathBuf::from(path));
            }
        }
    }
    if matches!(f.herdr, Herdr::Current | Herdr::Install)
        && succeeds("python3", &["-B", "-c", "import tomllib"])
    {
        f.sidebar = Sidebar::Ready;
        if let Ok(path) = f.claude().join("herdr-radar-runtime").canonicalize()
            && f.plugins.contains(&path)
            && Command::new(bin)
                .args(["workspace", "list", "--json"])
                .output()
                .is_ok_and(|o| o.status.success())
        {
            f.sidebar = Sidebar::ManagedRadar;
        }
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
    }
    Ok(())
}

fn active(system: &System, path: &Path, uid: &str) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    match system {
        System::Mac => succeeds(
            "launchctl",
            &[
                "print",
                &format!("gui/{uid}/{}", name.trim_end_matches(".plist")),
            ],
        ),
        System::Linux => {
            if name.ends_with("legacy-map.service") {
                path.is_symlink()
            } else {
                succeeds("systemctl", &["--user", "is-enabled", "--quiet", name])
                    && succeeds("systemctl", &["--user", "is-active", "--quiet", name])
            }
        }
    }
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
        let mut scan = false;
        for name in [".orchestration.toml", ".orchestration.local.toml"] {
            let path = Path::new(repo).join(name);
            if !path.is_file() {
                continue;
            }
            let table = read(&path)?
                .parse::<toml::Table>()
                .map_err(|e| Error::Refused(format!("{}: {}", path.display(), e.message())))?;
            if let Some(v) = table
                .get("legacy")
                .and_then(|x| x.get("scan"))
                .and_then(toml::Value::as_bool)
            {
                scan = v;
            }
        }
        if scan {
            return Ok(true);
        }
    }
    Ok(false)
}
pub(super) fn services(f: &mut Facts, root: &Path) -> Result<(), Error> {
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
    f.service_dir.clone_from(&units);
    let uid = String::from_utf8_lossy(&Command::new("id").arg("-u").output()?.stdout)
        .trim()
        .to_owned();
    f.migration_pending = f.system == System::Mac
        && ["context-v2", "inbox-v2-context"].iter().any(|suffix| {
            succeeds(
                "launchctl",
                &["print", &format!("gui/{uid}/com.combinaut.coord-{suffix}")],
            )
        });
    for path in list(&units)? {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !(name.starts_with("orch.coord-") || name.starts_with("com.combinaut.coord-")) {
            continue;
        }
        if !match f.system {
            System::Mac => path.extension().is_some_and(|x| x == "plist"),
            System::Linux => path
                .extension()
                .is_some_and(|x| x == "service" || x == "timer"),
        } {
            continue;
        }
        files::record(f, &path, true)?;
        f.services.insert(
            path.clone(),
            f.settings.services && active(&f.system, &path, &uid),
        );
    }
    if !f.settings.services {
        return Ok(());
    }
    if !f.settings.families.legacy {
        f.settings.families.legacy = open_work(f)?;
    }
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
    collect_templates(f, root)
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
