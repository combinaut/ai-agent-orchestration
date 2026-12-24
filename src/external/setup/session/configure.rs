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
    let parsed = setup::Settings::parse(facts.settings.path.clone(), text)?;
    setup::registration::configure(
        &mut facts.integration,
        &facts.layout,
        &facts.settings.path,
        text,
    )?;
    facts.settings.hooks = parsed.hooks;
    setup::settings::provider_overrides(&mut facts.settings);
    facts.settings.needs_write = original != Some(text);
    facts.settings.families = parsed.families;
    facts.settings.placeholders = parsed.placeholders;
    setup::settings::placeholder_overrides(&mut facts.settings);
    setup::settings::watcher_defaults(&facts.layout.home, &mut facts.settings.placeholders);
    facts.units.herdr_missing = !facts.units.home_mismatch()
        && setup::machine::herdr_missing(&facts.layout, &facts.settings, &facts.integration.herdr);
    Ok(())
}
