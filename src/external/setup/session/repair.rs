use super::{Error, Facts, Lock, apply, inspect_locked, read, required_home};
use crate::domain::setup::{Action, Repair};

pub(crate) fn repair(step: Repair) -> Result<(), Error> {
    let home = required_home()?;
    let _lock = Lock::acquire(home.join(".claude/.orch-install.lock"))?;
    if let Some(hook) = match step {
        Repair::HerdrClaude => Some(crate::domain::setup::HerdrHook::Claude),
        Repair::HerdrCodex => Some(crate::domain::setup::HerdrHook::Codex),
        _ => None,
    } {
        return super::super::herdr_hook::repair(&home, hook);
    }
    let links = matches!(
        step,
        Repair::Links | Repair::Claude | Repair::Codex | Repair::Gemini
    );
    let adapter =
        (!matches!(step, Repair::HerdrKeys | Repair::HerdrPlugins)).then(|| "none".into());
    let mut facts = inspect_locked(None, links, adapter, true, false)?;
    if !super::super::relocate::complete(&facts.layout.orch)? {
        return Err(Error::Refused("Run orch setup before repairs".into()));
    }
    let _new = Lock::acquire(facts.layout.orch.join("setup/install.lock"))?;
    if step != Repair::Guards && facts.units.home_mismatch() {
        return Err(Error::Refused(
            crate::domain::setup::WATCHER_HOME_NOTICE.into(),
        ));
    }
    let actions = step.plan(&mut facts)?;
    let config = if step == Repair::Watchers {
        read(&facts.settings.path)?
    } else {
        String::new()
    };
    execute(&facts, &actions, &config)
}

fn execute(facts: &Facts, actions: &[Action], config: &str) -> Result<(), Error> {
    let mut writer = apply::Writer::new(facts, actions, config)?;
    if !facts.links_only {
        writer.record = Some(super::super::uninstall::Record::load(&facts.layout.orch)?);
    }
    let mut failures = vec![];
    for action in actions {
        println!("{action}");
        let Err(error) = writer.execute(action) else {
            continue;
        };
        if !matches!(action, Action::Restart(_) | Action::Register(_)) {
            return Err(error);
        }
        failures.push(format!("{action}: {error}"));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(Error::Services(failures.join("\n")))
    }
}
