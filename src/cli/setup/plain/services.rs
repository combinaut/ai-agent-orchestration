use super::{Action, Facts, Write, io};
use crate::domain::setup::{System, plan, quote};
use std::path::Path;

pub(super) fn installation_notice(facts: &Facts, out: &mut impl Write) -> io::Result<()> {
    if facts.units.home_mismatch() {
        writeln!(out, "{}", crate::domain::setup::WATCHER_HOME_NOTICE)?;
        return Ok(());
    }
    if !facts.links_only && facts.settings.services_enabled() && !facts.units.migration_pending {
        writeln!(
            out,
            "Setup installs watcher services by default. Set watchers.service = false to opt out."
        )?;
    }
    Ok(())
}

pub(super) fn guidance(f: &Facts, out: &mut impl Write) -> io::Result<usize> {
    if f.units.home_mismatch() || !f.settings.services_enabled() {
        return Ok(0);
    }
    let mut skipped = 0;
    if !f.settings.families.author {
        for mode in ["audit", "pulls"] {
            writeln!(
                out,
                "skipped         orch.coord-watcher-{mode} watcher (set ORCH_PR_AUTHOR in {})",
                f.settings.path.display()
            )?;
            skipped += 1;
        }
    }
    if !f.settings.families.usage {
        writeln!(
            out,
            "skipped         orch.coord-watcher-usage watcher (herdr.usage_auto_refresh is false)"
        )?;
        skipped += 1;
    }
    if !f.settings.families.legacy && f.units.legacy_repo.is_none() {
        writeln!(
            out,
            "skipped         daily legacy map job (set ORCH_LEGACY_MAP_REPO in {})",
            f.settings.path.display()
        )?;
        skipped += 1;
    }
    print_commands(f, out)?;
    Ok(skipped)
}
fn print_commands(f: &Facts, out: &mut impl Write) -> io::Result<()> {
    for action in plan(f) {
        if let Action::Register(path) = action {
            commands(f, &path, out)?;
        }
    }
    Ok(())
}

fn commands(f: &Facts, path: &Path, out: &mut impl Write) -> io::Result<()> {
    let Some(name) = path.file_name() else {
        return Ok(());
    };
    let (start, stop) = match f.layout.system {
        System::Mac => {
            let domain = format!("gui/{}", rustix::process::geteuid().as_raw());
            let file = quote(&f.units.service_dir.join(name));
            let label = quote(&Path::new(name).with_extension(""));
            (
                format!("launchctl bootstrap {domain} {file}"),
                format!("launchctl bootout {domain}/{label}"),
            )
        }
        System::Linux => {
            if path.ends_with("orch.coord-legacy-map.service") {
                return Ok(());
            }
            (
                format!("systemctl --user enable --now {}", quote(path)),
                format!("systemctl --user disable --now {}", quote(Path::new(name))),
            )
        }
    };
    writeln!(
        out,
        "rendered        {} (start: {start}; stop: {stop})",
        path.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands_keep_spaced_paths_as_one_argument() {
        let mut f = Facts::default();
        f.units.service_dir = "/a b/LaunchAgents".into();
        for (system, unit, expected) in [
            (System::Linux, "watcher.service", 5),
            (System::Mac, "watcher.plist", 4),
        ] {
            f.layout.system = system;
            let path = Path::new("/a b/rendered").join(unit);
            let mut out = vec![];
            commands(&f, &path, &mut out).unwrap();
            let text = String::from_utf8(out).unwrap();
            let (start, stop) = text
                .split_once("start: ")
                .unwrap()
                .1
                .split_once("; stop: ")
                .unwrap();
            let words = shlex::split(start).unwrap();
            assert_eq!(words.len(), expected);
            assert!(words.last().unwrap().starts_with("/a b/"));
            assert!(stop.contains(if expected == 4 {
                "launchctl bootout"
            } else {
                "systemctl --user disable --now"
            }));
        }
    }

    #[test]
    fn names_missing_settings() {
        let mut f = Facts::default();
        f.settings.services = Some(true);
        let mut out = vec![];
        assert_eq!(guidance(&f, &mut out).unwrap(), 4);
        let text = String::from_utf8(out).unwrap();
        for name in [
            "audit",
            "pulls",
            "ORCH_PR_AUTHOR",
            "usage_auto_refresh",
            "ORCH_LEGACY_MAP_REPO",
        ] {
            assert!(text.contains(name));
        }
    }
}
