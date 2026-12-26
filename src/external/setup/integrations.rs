use super::{Error, Integration, Layout, Settings, Source, apply, child, machine, registration};

pub(super) fn inspect(
    layout: &Layout,
    source: &Source,
    settings: &Settings,
    links_only: bool,
) -> Result<Integration, Error> {
    let mut integration = if links_only {
        Integration::default()
    } else {
        machine::integration(layout, source, settings.herdr)?
    };
    if !links_only {
        integration.claude_version = claude_version(layout);
    }
    if settings.herdr && !links_only {
        integration.herdr_hooks = super::herdr_hook::pending(layout, &integration.herdr);
        integration.keys = apply::keys::changes(layout, settings)?;
    }
    registration::inspect(&mut integration, layout, settings)?;
    Ok(integration)
}

pub(super) fn configured_herdr(home: &super::Path) -> Option<super::PathBuf> {
    let settings = super::settings::load_settings(home, false).ok()?;
    let bin = super::Path::new(settings.placeholders.get("ORCH_HERDR_BIN")?);
    if !bin.is_absolute() {
        return None;
    }
    which::which(bin).ok()
}

pub(super) fn claude_version(layout: &Layout) -> Option<semver::Version> {
    let bin = super::uninstall::tool(&layout.orch, "claude")?;
    let output = child::run(bin, |cmd| cmd.arg("--version")).ok()?;
    if !output.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&output.stdout).ok()?;
    semver::Version::parse(text.split_whitespace().next()?.trim_start_matches('v')).ok()
}
