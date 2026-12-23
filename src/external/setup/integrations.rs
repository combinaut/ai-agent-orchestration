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
        integration.claude_version = claude_version();
    }
    if settings.herdr && !links_only {
        integration.install_herdr_claude =
            super::herdr_claude::needs_install(layout, &integration.herdr);
        integration.keys = apply::keys::changes(layout, settings)?;
    }
    registration::inspect(&mut integration, layout, settings)?;
    Ok(integration)
}

fn claude_version() -> Option<semver::Version> {
    let bin = which::which("claude").ok()?;
    let output = child::run(bin, |cmd| cmd.arg("--version")).ok()?;
    if !output.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&output.stdout).ok()?;
    semver::Version::parse(text.split_whitespace().next()?.trim_start_matches('v')).ok()
}
