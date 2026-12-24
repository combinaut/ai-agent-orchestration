use super::super as setup;
use super::{Error, Facts};
pub(super) fn configure(
    facts: &mut Facts,
    text: &str,
    original: Option<&str>,
) -> Result<(), Error> {
    if facts.links_only {
        return Ok(());
    }
    let parsed = setup::Settings::parse_at(facts.settings.path.clone(), text, &facts.layout.home)?;
    setup::registration::configure(
        &mut facts.integration,
        &facts.layout,
        &facts.settings.path,
        text,
    )?;
    facts.settings.hooks = parsed.hooks;
    facts.settings.disabled = parsed.disabled;
    facts
        .settings
        .overrides(setup::settings::integration_variable)?;
    if facts.settings.herdr {
        facts.integration.keys = setup::apply::keys::changes(&facts.layout, &facts.settings)?;
    }
    facts.settings.needs_write = original != Some(text);
    facts.settings.families = parsed.families;
    facts.settings.placeholders = parsed.placeholders;
    facts.settings.placeholders.insert(
        "ORCH_EXECUTABLE".into(),
        facts.layout.executable.display().to_string(),
    );
    setup::settings::placeholder_overrides(&mut facts.settings);
    setup::settings::watcher_defaults(&facts.layout.home, &mut facts.settings.placeholders);
    facts.units.herdr_missing = !facts.units.home_mismatch()
        && setup::machine::herdr_missing(&facts.layout, &facts.settings, &facts.integration.herdr);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::setup::{Action, Destination, Entry, plan};
    fn writes(template: &str, installed: &str) -> bool {
        let mut f = Facts::default();
        f.layout.home = "/home/test".into();
        f.layout.executable = "/new/orch".into();
        f.settings.services = Some(true);
        let text =
            "watchers.path=['~/bin','/custom']\nherdr.bin='~/bin/herdr'\nherdr.socket='~/socket'";
        configure(&mut f, text, Some(text)).unwrap();
        let src =
            std::path::PathBuf::from("coordinator/watchers/service/linux/context.service.template");
        let dest = f.layout.claude().join(&src).with_extension("");
        f.inventory.sources.push((Destination::Claude, src));
        f.units.herdr_missing = false;
        f.units.templates.insert(dest.clone(), template.into());
        f.entries
            .insert(dest.clone(), Entry::File(installed.into()));
        plan(&f).contains(&Action::Write(dest))
    }

    #[test]
    fn changed_search_path_updates_unit() {
        assert!(writes("@ORCH_PATH@", "/old"));
        assert!(!writes("@ORCH_PATH@", "/home/test/bin:/custom"));
    }

    #[test]
    fn changed_executable_updates_unit() {
        assert!(writes("@ORCH_EXECUTABLE@", "/old/orch"));
    }

    #[test]
    fn expanded_paths_match_installed_unit() {
        assert!(!writes(
            "@ORCH_HERDR_BIN@ @ORCH_HERDR_SOCKET@",
            "/home/test/bin/herdr /home/test/socket"
        ));
    }
}

#[test]
fn configure_disables_todo_popup() {
    let mut facts = Facts::default();
    configure(&mut facts, "herdr.todo_popup=false", None).unwrap();
    assert!(facts.settings.disabled.contains("todo"));
}
