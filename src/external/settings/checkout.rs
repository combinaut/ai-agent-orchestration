use super::{Layer, Result, Source, read};
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
use subprocess::{Exec, Redirection};

const LOCAL: &str = ".orchestration.local.toml";

fn git(root: &Path, args: &[&str]) -> Option<(u32, String)> {
    let job = Exec::cmd("git")
        .arg("-C")
        .arg(root)
        .args(args.iter().copied())
        .stdin(Redirection::Null)
        .stderr(Redirection::Null)
        .stdout(Redirection::Pipe)
        .start()
        .ok()?;
    let Ok(Some(status)) = job.wait_timeout(Duration::from_secs(5)) else {
        let _ = job.kill();
        let _ = job.wait();
        return None;
    };
    let mut output = String::new();
    job.stdout.as_ref()?.read_to_string(&mut output).ok()?;
    Some((status.code()?, output))
}

fn main_checkout(root: &Path) -> Option<PathBuf> {
    let (_, common) = git(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let path = Path::new(common.trim());
    let main = path.parent()?;
    (path.ends_with(".git") && main.canonicalize().ok()? != root).then(|| main.to_owned())
}

fn local_source(root: &Path, path: &Path, warnings: &mut Vec<String>) -> Source {
    match git(root, &["ls-files", "--error-unmatch", "--", LOCAL]).map(|r| r.0) {
        Some(1) => return Source::Personal,
        Some(0) => {
            let dir = quote(&root.to_string_lossy());
            warnings.push(format!("{} is tracked by git; it is personal. Run: git -C {dir} rm --cached {LOCAL} and add {LOCAL} to .gitignore",path.display()));
        }
        _ => warnings.push(format!(
            "{}: git could not say whether it is tracked; it is treated as tracked",
            path.display()
        )),
    }
    Source::Committed
}

fn quote(path: &str) -> String {
    if path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c))
    {
        return path.into();
    }
    format!("'{}'", path.replace('\'', "'\"'\"'"))
}

pub(super) fn layers(start: &Path, home: &str, warnings: &mut Vec<String>) -> Result<Vec<Layer>> {
    let start = start.canonicalize().unwrap_or_else(|_| start.into());
    let Some(root) = start.ancestors().find(|p| p.join(".git").exists()) else {
        return Ok(vec![]);
    };
    let mut layers = Vec::new();
    let file = root.join(".orchestration.toml");
    if file.is_file() {
        layers.push(Layer::parse(
            file.display().to_string(),
            &read(&file)?,
            Source::Committed,
            home,
            warnings,
        )?);
    }
    for dir in main_checkout(root)
        .iter()
        .map(PathBuf::as_path)
        .chain([root])
    {
        let file = dir.join(LOCAL);
        if !file.is_file() {
            continue;
        }
        let source = local_source(dir, &file, warnings);
        layers.push(Layer::parse(
            file.display().to_string(),
            &read(&file)?,
            source,
            home,
            warnings,
        )?);
    }
    Ok(layers)
}

#[cfg(test)]
mod tests;
