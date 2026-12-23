pub(crate) mod conversation;
mod json;
use super::{Error, Result};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub(crate) fn onboarding_complete(home: &Path) -> bool {
    let path = home.join(".gemini/antigravity-cli/cache/onboarding.json");
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|record| record["onboardingComplete"] == true)
}

pub(super) fn prepare(
    args: &mut Vec<String>,
    extra: &[String],
    dir: &Path,
    home: &Path,
    slots: &str,
) -> Result<()> {
    let Some((report, more)) = extra.split_first() else {
        return Err(Error::Usage("expected report directory"));
    };
    if report.starts_with('-') || report.is_empty() {
        return Err(Error::Usage("invalid report directory"));
    }
    for pair in more.chunks(2) {
        let [flag, path] = pair else {
            return Err(Error::Usage("expected --add-dir <directory>"));
        };
        if flag != "--add-dir" || !Path::new(path).is_absolute() || !Path::new(path).is_dir() {
            return Err(Error::Usage("expected --add-dir <absolute directory>"));
        }
        add_dir(args, Path::new(path))?;
    }
    if !onboarding_complete(home) {
        return Err(Error::Message(
            "Gemini first-run consent not done: run orch setup".into(),
        ));
    }
    installed(home)?;
    update(&home.join(".gemini/antigravity-cli/settings.json"), dir)?;
    fs::create_dir_all(report)?;
    fs::create_dir_all(if slots.is_empty() {
        home.join(".claude/heavy-slots")
    } else {
        slots.into()
    })?;
    add_dir(args, Path::new(report))
}

fn add_dir(args: &mut Vec<String>, path: &Path) -> Result<()> {
    args.push("--add-dir".into());
    args.push(path.canonicalize()?.display().to_string());
    Ok(())
}

fn installed(home: &Path) -> Result<()> {
    let plugin = home.join(".gemini/config/plugins/ai-agent-orchestration");
    for name in ["plugin.json", "rules/AGENTS.md", "hooks.json"] {
        if plugin.join(name).is_file() {
            continue;
        }
        let reason = if name == "hooks.json" {
            "is missing, so agy would run commands without the Bash guard"
        } else {
            "is missing or dangling"
        };
        return Err(Error::Message(format!(
            "{} {reason}. Run orch setup",
            plugin.join(name).display()
        )));
    }
    let wrapper = home.join(".local/bin/orch-signal-agy");
    if wrapper.metadata().is_ok_and(|m| m.mode() & 0o111 == 0) {
        return Err(Error::Message(format!(
            "{} is not executable. Run orch setup",
            wrapper.display()
        )));
    }
    if wrapper.canonicalize().ok().as_ref() != Some(&std::env::current_exe()?.canonicalize()?) {
        return Err(Error::Message(format!(
            "{} is missing or does not link to this executable. Run orch setup",
            wrapper.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests;

#[derive(PartialEq)]
struct Snapshot {
    text: String,
    mode: u32,
    version: Option<[u64; 2]>,
    times: [i64; 4],
}
fn snapshot(path: &Path) -> Result<Snapshot> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Snapshot {
                text: "{}".into(),
                mode: 0o600,
                version: None,
                times: [0; 4],
            });
        }
        Err(e) => return Err(e.into()),
    };
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let meta = file.metadata()?;
    Ok(Snapshot {
        text,
        mode: meta.mode() & 0o7777,
        version: Some([meta.dev(), meta.ino()]),
        times: [
            meta.mtime(),
            meta.mtime_nsec(),
            meta.ctime(),
            meta.ctime_nsec(),
        ],
    })
}

fn target(shown: &Path) -> Result<PathBuf> {
    if shown.is_symlink() || shown.try_exists()? {
        return Ok(shown.canonicalize()?);
    }
    let dir = shown
        .parent()
        .ok_or(Error::Invalid("missing settings directory"))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    Ok(dir.canonicalize()?.join("settings.json"))
}

fn update(shown: &Path, dir: &Path) -> Result<()> {
    update_with(shown, dir, File::sync_all).map_err(|e| match e {
        Error::Io(_) => Error::Message(format!("{}: {e}", shown.display())),
        _ => e,
    })
}

fn update_with(
    shown: &Path,
    dir: &Path,
    sync: impl FnOnce(&File) -> std::io::Result<()>,
) -> Result<()> {
    let path = target(shown)?;
    let lock_path = path.with_file_name(format!(
        "{}.orch-lock",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let lock = File::options().create(true).append(true).open(lock_path)?;
    lock.lock()?;
    let original = snapshot(&path)?;
    let Some(bytes) = json::trust(&original.text, &dir.canonicalize()?.display().to_string())
        .map_err(|e| Error::Message(format!("{} {e}; fix it", shown.display())))?
    else {
        return Ok(());
    };
    let mut draft =
        NamedTempFile::new_in(path.parent().ok_or(Error::Invalid("missing directory"))?)?;
    draft
        .as_file()
        .set_permissions(fs::Permissions::from_mode(original.mode))?;
    draft.write_all(&bytes)?;
    sync(draft.as_file())?;
    if target(shown)? != path || snapshot(&path)? != original {
        return Err(Error::Invalid("settings changed during update"));
    }
    draft.persist(path).map_err(|e| e.error)?;
    Ok(())
}
