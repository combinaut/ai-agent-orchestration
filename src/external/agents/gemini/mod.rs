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
        if !plugin.join(name).is_file() {
            return Err(Error::Message(format!("missing Gemini plugin {name}")));
        }
    }
    let wrapper = home.join(".local/bin/orch-signal-agy");
    if wrapper.canonicalize()? != std::env::current_exe()?.canonicalize()?
        || wrapper.metadata()?.mode() & 0o111 == 0
    {
        return Err(Error::Invalid(
            "orch-signal-agy must link to this executable",
        ));
    }
    Ok(())
}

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
    let path = target(shown)?;
    let lock_path = path.with_file_name(format!(
        "{}.orch-lock",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let lock = File::options().create(true).append(true).open(lock_path)?;
    lock.lock()?;
    let original = snapshot(&path)?;
    let Some(bytes) = json::trust(&original.text, &dir.canonicalize()?.display().to_string())?
    else {
        return Ok(());
    };
    let mut draft =
        NamedTempFile::new_in(path.parent().ok_or(Error::Invalid("missing directory"))?)?;
    draft
        .as_file()
        .set_permissions(fs::Permissions::from_mode(original.mode))?;
    draft.write_all(&bytes)?;
    draft.as_file().sync_all()?;
    if target(shown)? != path || snapshot(&path)? != original {
        return Err(Error::Invalid("settings changed during update"));
    }
    draft.persist(path).map_err(|e| e.error)?;
    Ok(())
}
