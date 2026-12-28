use super::{Error, Path, child};

pub(in crate::external::setup) fn plugin(bin: &Path, id: &str) -> Result<bool, Error> {
    let output = child::run(bin, |cmd| cmd.args(["plugin", "unlink", id]))?;
    if !output.status.success()
        && serde_json::from_slice::<serde_json::Value>(&output.stderr)
            .is_ok_and(|reply| reply["error"]["code"] == "server_not_running")
    {
        return Ok(false);
    }
    super::check(&bin.display().to_string(), &output)?;
    Ok(true)
}

pub(in crate::external::setup) fn instruction(ids: &[&str]) -> String {
    let ids = shlex::try_join(ids.iter().copied()).unwrap_or_default();
    format!(
        "Herdr plugins. Start Herdr and run: for id in {ids}; do herdr plugin unlink \"$id\"; done"
    )
}
