use super::super::{Settings, relocate};
use super::{Error, Facts, Lock, PathBuf, layout, machine, variable};

pub(crate) fn undo() -> Result<&'static str, Error> {
    let home = variable("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| Error::Refused("HOME is unset".into()))?;
    let layout = layout(home, &Settings::default())?;
    relocate::validate(&layout)?;
    if !layout.orch.join("setup/journal").try_exists()?
        && !layout.orch.join("setup/undo-restart").try_exists()?
    {
        return Ok("Nothing to undo.");
    }
    let _old = Lock::acquire(layout.claude().join(".orch-install.lock"))?;
    let _new = Lock::acquire(layout.orch.join("setup/install.lock"))?;
    relocate::validate(&layout)?;
    let units = machine::installed(&layout)?;
    let facts = Facts {
        units,
        layout,
        ..Facts::default()
    };
    relocate::reverse(&facts)?;
    Ok("Setup undone. Restored paths and services checked.")
}
