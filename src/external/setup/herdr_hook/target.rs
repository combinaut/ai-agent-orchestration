use super::{Error, HerdrHook, Layout, Path, PathBuf, Value, config_dir, fs, io, registered};

fn paths(dir: &Path, hook: HerdrHook) -> (PathBuf, PathBuf) {
    match hook {
        HerdrHook::Claude => (
            dir.join("hooks/herdr-agent-state.sh"),
            dir.join("settings.json"),
        ),
        HerdrHook::Codex => (dir.join("herdr-agent-state.sh"), dir.join("hooks.json")),
    }
}

fn settings(path: &Path) -> Result<Value, Error> {
    let doc: Value = match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && !path.is_symlink() => {
            return Ok(serde_json::json!({}));
        }
        Ok(meta) if meta.is_file() && meta.len() == 0 && path.ends_with("settings.json") => {
            return Ok(serde_json::json!({}));
        }
        Ok(meta) if meta.is_file() && meta.len() <= 16 * 1024 * 1024 => {
            serde_json::from_slice(&fs::read(path)?)
                .map_err(|error| Error::Refused(format!("{}: {error}", path.display())))?
        }
        _ => return Err(Error::Refused(format!("Check {}", path.display()))),
    };
    if !doc.is_object()
        || !(doc["hooks"].is_null() || doc["hooks"].is_object())
        || !(doc["hooks"]["SessionStart"].is_null() || doc["hooks"]["SessionStart"].is_array())
    {
        return Err(Error::Refused(format!("Check hooks in {}", path.display())));
    }
    Ok(doc)
}

pub(super) fn registered_hook(dir: &Path, hook: HerdrHook) -> Result<bool, Error> {
    let (script, file) = paths(dir, hook);
    if !script.is_file() || !registered(&settings(&file)?, &script) {
        return Ok(false);
    }
    if hook == HerdrHook::Claude {
        return Ok(true);
    }
    Ok(codex_hooks(dir)? == Some(true))
}

pub(crate) fn codex_hooks(dir: &Path) -> Result<Option<bool>, Error> {
    let config = match fs::read_to_string(dir.join("config.toml")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let table = config.parse::<toml::Table>().map_err(|error| {
        Error::Refused(format!(
            "{}: {}",
            dir.join("config.toml").display(),
            error.message()
        ))
    })?;
    Ok(table
        .get("features")
        .and_then(|f| f.get("hooks"))
        .and_then(toml::Value::as_bool))
}

pub(super) fn validate(dir: &Path, hook: HerdrHook) -> Result<(), Error> {
    let (script, file) = paths(dir, hook);
    check(&script)?;
    if hook == HerdrHook::Codex {
        check(&file)?;
        check(&dir.join("config.toml"))?;
    }
    settings(&file)?;
    Ok(())
}

fn check(path: &Path) -> Result<(), Error> {
    if path.is_symlink() {
        return Err(Error::Refused(format!(
            "{} is a symbolic link",
            path.display()
        )));
    }
    if path.try_exists()? && !path.is_file() {
        return Err(Error::Refused(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    Ok(())
}

pub(in crate::external::setup) struct Target {
    pub dir: PathBuf,
    pub files: Vec<PathBuf>,
    pub own: bool,
}

pub(in crate::external::setup) fn target(
    layout: &Layout,
    hook: HerdrHook,
) -> Result<Target, Error> {
    let dir = config_dir(layout, hook);
    validate(&dir, hook)?;
    let (script, file) = paths(&dir, hook);
    let own = !script.try_exists()? && !registered(&settings(&file)?, &script);
    let file = if file.is_symlink() {
        file.canonicalize()?
    } else {
        file
    };
    let mut files = vec![script, file];
    if hook == HerdrHook::Codex {
        files.push(dir.join("config.toml"));
    }
    Ok(Target { dir, files, own })
}
