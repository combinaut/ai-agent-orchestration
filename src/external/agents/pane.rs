use super::{Error, Herdr, Result, Values, io, ledger};
use crate::domain::agents::start::valid_pane;
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};

pub(super) fn folder(value: &str, default: PathBuf) -> PathBuf {
    if value.is_empty() {
        default
    } else {
        value.into()
    }
}

pub(crate) fn close(client: &impl Herdr, pane: &str, settings: &Values, home: &Path) -> Result<()> {
    if !valid_pane(pane) {
        return Err(Error::Usage("invalid pane id"));
    }
    let root = home.join(".claude/coordinator");
    let dir = folder(
        &settings["ORCH_CLOSED_DIR"],
        root.join("watchers/prod-context/closed"),
    );
    fs::create_dir_all(&dir)?;
    let marker = dir.join(pane);
    File::options()
        .append(true)
        .create(true)
        .open(&marker)?
        .set_modified(std::time::SystemTime::now())?;
    let row = ledger::capture(client, pane, home);
    if let Err(e) = client.run(&["pane".into(), "close".into(), pane.into()]) {
        fs::remove_file(marker)?;
        return Err(e);
    }
    if let Err(e) = row.and_then(|r| ledger::append(&root, r.as_deref())) {
        let _ = writeln!(io::stderr(), "warning: usage ledger line not written: {e}");
    }
    Ok(())
}
