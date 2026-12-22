use super::{Error, child};
use std::process::Command;

pub(crate) fn signed_in(id: &str) -> bool {
    let (program, args) = match id {
        "claude" => ("claude", ["auth", "status"]),
        "codex" => ("codex", ["login", "status"]),
        "gemini" => ("agy", ["usage", "--json"]),
        _ => return false,
    };
    child::run(program, |cmd| cmd.args(args)).is_ok_and(|out| out.status.success())
}

pub(crate) fn start() -> Result<(), Error> {
    let status = Command::new(std::env::current_exe()?)
        .arg("start")
        .status()
        .map_err(|err| Error::Probe(format!("Installed, but could not run orch start: {err}")))?;
    if !status.success() {
        return Err(Error::Probe(format!(
            "Installed, but orch start failed ({status})"
        )));
    }
    Ok(())
}
