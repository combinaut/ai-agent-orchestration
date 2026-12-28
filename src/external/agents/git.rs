use super::{Error, Exec, Result, read};
use std::{fs, path::Path};
use toml::de::{DeTable, DeValue};

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let cmd = Exec::cmd("git")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .arg("-C")
        .arg(dir)
        .args(args.iter().copied());
    let data = read(cmd, None)?;
    String::from_utf8(data)
        .map(|s| s.trim_end().to_owned())
        .map_err(|_| Error::Invalid("invalid Git output"))
}

pub(crate) fn consent(dir: &Path) -> Result<bool> {
    let root = git(dir, &["rev-parse", "--show-toplevel"])?;
    let common = git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let checkout = Path::new(&root);
    let main = Path::new(&common)
        .parent()
        .filter(|_| common.ends_with("/.git"))
        .unwrap_or(checkout);
    let local = personal(checkout)?;
    if local.is_some() || main == checkout {
        return Ok(local.unwrap_or(false));
    }
    Ok(personal(main)?.unwrap_or(false))
}

fn personal(dir: &Path) -> Result<Option<bool>> {
    const FILE: &str = ".orchestration.local.toml";
    let path = dir.join(FILE);
    if !path.try_exists()? || path.is_symlink() || !git(dir, &["ls-files", "--", FILE])?.is_empty()
    {
        return Ok(None);
    }
    let text = fs::read_to_string(path)?;
    let table = DeTable::parse(&text)
        .map_err(|e| Error::Message(e.to_string()))?
        .into_inner();
    let Some(pi) = table.get("pi") else {
        return Ok(None);
    };
    let DeValue::Table(pi) = pi.get_ref() else {
        return Err(Error::Invalid("invalid pi settings"));
    };
    match pi.get("deepseek").map(toml::Spanned::get_ref) {
        None => Ok(None),
        Some(DeValue::Boolean(value)) => Ok(Some(*value)),
        _ => Err(Error::Invalid("pi.deepseek must be a boolean")),
    }
}
pub(super) fn branch(tree: &str) -> String {
    git(
        Path::new(tree),
        &["symbolic-ref", "--quiet", "--short", "HEAD"],
    )
    .ok()
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| "unknown".into())
}
