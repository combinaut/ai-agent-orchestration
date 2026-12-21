use super::{Error, Layout, PathBuf, conflict, fs, journal};

fn links(layout: &Layout) -> Result<Vec<(PathBuf, PathBuf)>, Error> {
    let mut originals = vec![];
    for path in [
        layout.claude().join("hooks/guard-bash.py"),
        layout.claude().join("hooks/guard-bash-agy.py"),
        layout.home.join(".local/bin/heavy-slot"),
        layout.home.join(".local/bin/orch-signal"),
    ] {
        if path.is_symlink() && path.is_file() {
            originals.push((path.clone(), fs::read_link(&path)?));
        }
    }
    Ok(originals)
}

pub(super) fn remember(layout: &Layout) -> Result<(), Error> {
    let record = layout.orch.join("setup/journal/checks");
    if !record.try_exists()? {
        journal::save(
            &record,
            serde_json::json!(links(layout)?).to_string().as_bytes(),
        )?;
    }
    Ok(())
}

pub(super) fn restored(layout: &Layout) -> Result<(), Error> {
    let record = layout.orch.join("setup/journal/checks");
    if !record.try_exists()? {
        return Ok(());
    }
    let expected: Vec<(PathBuf, PathBuf)> =
        serde_json::from_slice(&fs::read(&record)?).map_err(|_| conflict(&record))?;
    let current = links(layout)?;
    for pair in expected {
        if !current.contains(&pair) {
            return Err(conflict(&pair.0));
        }
    }
    Ok(())
}
