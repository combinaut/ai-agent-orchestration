use super::super::{
    BTreeMap, Error, Herdr, Integration, Layout, Path, PathBuf, Source, System, child, fs,
};
use super::{sidebar::sidebar, tools::Version};
use crate::domain::setup::Sidebar;

fn herdr(home: &Path, bin: &Path) -> Result<Herdr, Error> {
    if !bin.try_exists()? {
        return Ok(Herdr::Install);
    }
    let result = child::run(bin, |command| command.arg("--version"))?;
    let reported = String::from_utf8_lossy(&result.stdout);
    let text = if reported.trim().is_empty() {
        "no readable version"
    } else {
        reported.trim()
    };
    let version = text
        .parse::<Version>()
        .ok()
        .filter(|_| result.status.success());
    Ok(match version {
        Some(v) if v >= Version(0, 9, 5) => Herdr::Current,
        Some(v) if v >= Version(0, 9, 0) => Herdr::Older,
        _ if bin.canonicalize().ok() == home.join(".local/bin/herdr").canonicalize().ok() => {
            Herdr::Install
        }
        None => Herdr::Foreign(bin.into(), "no readable version".into()),
        Some(_) => Herdr::Foreign(bin.into(), text.into()),
    })
}

pub(in crate::external::setup) fn verify_version(bin: &Path) -> Result<String, Error> {
    let result = child::run(bin, |c| c.arg("--version"))?;
    if result.status.success()
        && String::from_utf8_lossy(&result.stdout)
            .parse::<Version>()
            .is_ok_and(|v| v >= Version(0, 9, 0))
    {
        return Ok(String::from_utf8_lossy(&result.stdout)
            .trim()
            .trim_start_matches("herdr ")
            .into());
    }
    Err(Error::Refused(
        "Herdr install failed. Version 0.9 or newer is required".into(),
    ))
}

fn plugin_source(line: &str) -> Option<(String, String)> {
    let id = line.strip_prefix("- ")?.split_whitespace().next()?;
    let (_, suffix) = line.rsplit_once('[')?;
    Some((id.into(), suffix.strip_suffix(']')?.into()))
}

pub(in crate::external::setup) fn font_path(layout: &Layout) -> PathBuf {
    let dir = match layout.system {
        System::Mac => "Library/Fonts",
        System::Linux => ".local/share/fonts",
    };
    layout.home.join(dir).join("HerdrSidebarIcons-Regular.ttf")
}

fn font(layout: &Layout, root: &Path) -> Result<Option<PathBuf>, Error> {
    let font = font_path(layout);
    if font.is_symlink()
        || !font.is_file()
        || fs::read(&font)?
            != fs::read(root.join("env/herdr/agents-plugin/font/HerdrSidebarIcons-Regular.ttf"))?
    {
        return Ok(Some(font));
    }
    Ok(None)
}

pub(in crate::external::setup) fn plugins(
    bin: &Path,
    herdr: &Herdr,
) -> Result<BTreeMap<String, String>, Error> {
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

pub(in crate::external::setup) fn chrome_profile(layout: &Layout) -> Option<PathBuf> {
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
    super::preflight::require("curl", &layout.system)?;
    let mut state = plugin_state(layout)?;
    if matches!(state.herdr, Herdr::Current) {
        state.sidebar = sidebar(layout, &super::super::herdr_binary(&layout.home))?;
    }
    state.chrome = chrome;
    if matches!(state.herdr, Herdr::Current | Herdr::Install) {
        state.font = font(layout, &source.root)?;
    }
    state.retry_sidebar = crate::external::sidebar::pending_sidebar(&layout.orch).try_exists()?;
    Ok(state)
}

pub(in crate::external::setup) fn plugin_state(layout: &Layout) -> Result<Integration, Error> {
    let bin = super::super::herdr_binary(&layout.home);
    let herdr = herdr(&layout.home, &bin)?;
    let sidebar = match herdr {
        Herdr::Current | Herdr::Install => Sidebar::Ready,
        Herdr::Older | Herdr::Foreign(..) => Sidebar::Unavailable,
    };
    Ok(Integration {
        plugins: plugins(&bin, &herdr)?,
        herdr,
        sidebar,
        ..Integration::default()
    })
}
