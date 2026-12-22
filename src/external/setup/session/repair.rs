use super::{Error, Lock, apply, inspect_locked, read, required_home};
use crate::domain::setup::{Action, Repair};

pub(crate) fn repair(step: Repair) -> Result<(), Error> {
    let home = required_home()?;
    let _lock = Lock::acquire(home.join(".claude/.orch-install.lock"))?;
    let links = step != Repair::Watchers;
    let mut facts = inspect_locked(None, links, Some("none".into()), true, false)?;
    if !super::super::relocate::complete(&facts.layout.orch)? {
        return Err(Error::Refused("Run orch setup before repairs".into()));
    }
    let _new = Lock::acquire(facts.layout.orch.join("setup/install.lock"))?;
    let actions = step.plan(&mut facts)?;
    let config = if step == Repair::Watchers {
        read(&facts.settings.path)?
    } else {
        String::new()
    };
    let mut writer = apply::Writer::new(&facts, &actions, &config)?;
    let mut failures = vec![];
    for action in &actions {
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
