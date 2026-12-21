use super::super::{
    BTreeMap, Error, Herdr, Integration, Layout, Path, PathBuf, Source, System, child, fs,
};
use super::{
    sidebar::sidebar,
    tools::{executable, succeeds},
};
use crate::domain::setup::Sidebar;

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
    let version = Some(child::run(bin, |command| command.arg("--version"))?)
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

fn plugin_source(line: &str) -> Option<(String, String)> {
    let id = line.strip_prefix("- ")?.split_whitespace().next()?;
    let (_, suffix) = line.rsplit_once('[')?;
    Some((id.into(), suffix.strip_suffix(']')?.into()))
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
    let listing = child::run(bin, |command| command.args(["plugin", "list"]))?;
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

fn runtime(layout: &Layout) -> PathBuf {
    executable("herdr").unwrap_or_else(|| layout.home.join(".local/bin/herdr"))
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

pub(in crate::external::setup) fn integration(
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
    let Some(python) = executable("python3").filter(|_| executable("curl").is_some()) else {
        return Err(Error::Refused("Herdr requires curl and python3".into()));
    };
    let bin = runtime(layout);
    let herdr = herdr(&layout.home, &bin)?;

    let (sidebar, font) = if matches!(herdr, Herdr::Current | Herdr::Install)
        && succeeds(python, &["-B", "-c", "import tomllib"])?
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
        plugins: plugins(&bin, &herdr)?,
        herdr,
        sidebar,
        font,
        chrome,
        ..Integration::default()
    })
}
