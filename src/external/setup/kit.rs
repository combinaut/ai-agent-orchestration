use super::{Error, Facts, Source, files, layout, required_home, settings};
use crate::domain::{
    doctor::{Check, Finding, enabled},
    settings::Values,
    setup::{HerdrHook, kit_checks as check},
};

pub(crate) fn kit_checks(values: &Values) -> Vec<Check> {
    let mut checks = Vec::new();
    if let Err(error) = inspect(values, &mut checks) {
        checks.push(Check {
            name: "Kit files".into(),
            hint: "Fix the file, then run orch setup.".into(),
            result: Finding::bad(format!(
                "Could not check the kit files. {error}. Fix the file, then run orch setup."
            )),
        });
    }
    checks
}

fn inspect(values: &Values, checks: &mut Vec<Check>) -> Result<(), Error> {
    let home = required_home()?;
    let mut settings = settings(&home, None, false)?;
    settings.hooks = HerdrHook::ALL
        .into_iter()
        .filter(|h| enabled(values, h.provider()))
        .collect();
    let layout = layout(home, &settings)?;
    let mut facts = Facts {
        entries: files::hook_entries(&layout)?,
        layout,
        settings,
        ..Facts::default()
    };
    if HerdrHook::Claude.enabled(&facts.settings) {
        facts.integration.claude_version = super::integrations::claude_version();
    }
    check(&facts, checks);

    facts.entries.extend(files::rule_entries(&facts.layout)?);
    if !facts.layout.repo.try_exists()? {
        crate::domain::setup::check_command_rules(&facts, checks);
        return Ok(());
    }
    check_files(&mut facts, values, checks)?;
    check_chrome(&facts, checks);
    if facts.settings.herdr {
        facts.integration = super::machine::plugin_state(&facts.layout)?;
        facts.integration.keys = super::apply::keys::changes(&facts.layout, &facts.settings)?;
        facts.check_herdr(checks);
    }
    Ok(())
}

fn check_chrome(facts: &Facts, checks: &mut Vec<Check>) {
    let Some(profile) = super::machine::chrome_profile(&facts.layout) else {
        return;
    };
    for path in [
        facts.layout.orch.join("state/pr-tabs/pr-tabs-host"),
        profile.join("NativeMessagingHosts/orch.pr_tabs.json"),
    ] {
        if !path.is_file() {
            checks.push(Check {
                name: "Chrome PR tabs host".into(),
                hint: String::new(),
                result: Finding::bad(format!("Missing {}. Run orch setup.", path.display())),
            });
        }
    }
}

fn check_files(facts: &mut Facts, values: &Values, checks: &mut Vec<Check>) -> Result<(), Error> {
    let source = Source {
        root: facts.layout.repo.clone(),
        revision: "HEAD",
    };
    facts.inventory = files::inventory(&source)?;
    facts.instructions = files::rules(&facts.layout, &source, &facts.inventory)?;
    crate::domain::setup::check_rules(facts, checks, enabled(values, "gemini"));
    facts
        .entries
        .extend(files::links(&facts.layout, &facts.inventory, None)?);
    facts.shared_skills_alias = files::shared_skills_alias(&facts.layout);
    facts.check_links(checks, enabled(values, "gemini"));
    Ok(())
}
