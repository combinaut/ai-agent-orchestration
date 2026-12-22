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
    facts.settings.needs_write = original != Some(text);
    facts.settings.families = parsed.families;
    facts.settings.placeholders = parsed.placeholders;
    setup::settings::placeholder_overrides(&mut facts.settings);
    Ok(())
}
