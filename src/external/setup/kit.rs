use super::{Error, Facts, Source, files, layout, required_home, settings};
use crate::domain::{
    doctor::{Check, Finding, enabled},
    settings::Values,
    setup::{HerdrHook, Repair, kit_checks as check, problem},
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
        facts.integration.claude_version = super::integrations::claude_version(&facts.layout);
    }
    check(&facts, checks);

    check_install(&facts.layout, checks)?;
    facts.entries.extend(files::rule_entries(&facts.layout)?);
    if !facts.layout.repo.try_exists()? {
        crate::domain::setup::check_command_rules(&facts, checks);
        return Ok(());
    }
    check_files(&mut facts, values, checks)?;
    check_chrome(&mut facts, checks)?;
    if facts.settings.herdr {
        check_herdr(&mut facts, checks)?;
    }
    Ok(())
}

fn check_herdr(facts: &mut Facts, checks: &mut Vec<Check>) -> Result<(), Error> {
    facts.integration = super::machine::plugin_state(&facts.layout)?;
    facts.integration.keys = super::apply::keys::changes(&facts.layout, &facts.settings)?;
    facts.check_herdr(checks);
    if matches!(facts.integration.herdr, super::Herdr::Current)
        && !super::machine::font_path(&facts.layout).is_file()
    {
        checks.push(problem(
            "Herdr sidebar font",
            "The sidebar icon font is missing",
        ));
    }
    Ok(())
}

fn check_chrome(facts: &mut Facts, checks: &mut Vec<Check>) -> Result<(), Error> {
    facts.integration.chrome = super::machine::chrome_profile(&facts.layout);
    super::registration::inspect(&mut facts.integration, &facts.layout, &facts.settings)?;
    let Some(host) = &facts.integration.host else {
        return Ok(());
    };
    let paths = [host.launcher.clone(), host.manifest.clone()].into();
    facts.entries.extend(files::entries(paths, true)?);
    let mut actions = Vec::new();
    crate::domain::setup::chrome(facts, &mut actions);
    for action in actions {
        if let crate::domain::setup::Action::Write(path) = action {
            let mut check = problem(
                "Chrome PR tabs host",
                &format!("Missing or changed {}", path.display()),
            );
            check.result = check.result.with_repair(Repair::Chrome);
            checks.push(check);
        }
    }
    Ok(())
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

pub(crate) fn installed(root: &std::path::Path) -> bool {
    root.join("setup/links").is_file() || super::uninstall::path(root).is_file()
}

fn check_install(layout: &super::Layout, checks: &mut Vec<Check>) -> Result<(), Error> {
    if !installed(&layout.orch) && !layout.home.join(".local/bin/orch-doctor").is_symlink() {
        return Ok(());
    }
    if !layout.repo.try_exists()? {
        checks.push(problem(
            "Kit clone",
            &format!("Missing {}", layout.repo.display()),
        ));
    }
    let manifest = layout.manifest();
    if !manifest.is_file() {
        checks.push(problem(
            "Kit links",
            &format!("Missing {}", manifest.display()),
        ));
        return Ok(());
    }
    if super::release::stale_release(&manifest, &layout.orch, &layout.repo)? {
        checks.push(problem("Kit version", "Kit links point to another release"));
    }
    Ok(())
}
