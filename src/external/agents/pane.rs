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
    close_pane(client, pane, settings, home, true)
}

pub(crate) fn close_question(
    client: &impl Herdr,
    pane: &str,
    settings: &Values,
    home: &Path,
) -> Result<()> {
    close_pane(client, pane, settings, home, false)
}

fn close_pane(
    client: &impl Herdr,
    pane: &str,
    settings: &Values,
    home: &Path,
    record_usage: bool,
) -> Result<()> {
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
    let row = if record_usage {
        ledger::capture(client, pane, home)
    } else {
        Ok(None)
    };
    if let Err(e) = client.run(&["pane".into(), "close".into(), pane.into()]) {
        fs::remove_file(marker)?;
        return Err(e);
    }
    if let Err(e) = row.and_then(|r| ledger::append(&root, r.as_deref())) {
        let _ = writeln!(io::stderr(), "warning: usage ledger line not written: {e}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::external::agents::Client;
    use std::{os::unix::fs::PermissionsExt, time::Instant};

    #[test]
    fn expired_lookup() {
        let root = tempfile::tempdir().unwrap();
        let script = root.path().join("herdr");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(root.path().join("blocked"))
                .status()
                .unwrap()
                .success()
        );
        fs::write(
            &script,
            "#!/bin/sh\nif [ \"$1\" = agent ]; then exec /bin/cat \"${0%/*}/blocked\"; fi\n[ \"$1 $2 $3\" = 'pane close p' ]\n",
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        let client = Client {
            bin: script.display().to_string(),
            deadline: Some(Instant::now()),
        };
        let values = Values::from([("ORCH_CLOSED_DIR", String::new())]);
        close(&client, "p", &values, root.path()).unwrap();
        let dir = root.path().join(".claude/coordinator");
        assert!(dir.join("watchers/prod-context/closed/p").exists());
        assert!(!dir.join("usage-ledger.tsv").exists());
    }
}
