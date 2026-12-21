use super::{Error, Lock, apply, inspect_locked, read, variable};
use crate::domain::setup::{Action, Repair};
use std::path::PathBuf;

pub(crate) fn repair(step: Repair) -> Result<(), Error> {
    let home = variable("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| Error::Refused("HOME is unset".into()))?;
    let _lock = Lock::acquire(home.join(".claude/.orch-install.lock"))?;
    let mut facts = inspect_locked(None, step != Repair::Watchers, Some("none".into()), true)?;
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
