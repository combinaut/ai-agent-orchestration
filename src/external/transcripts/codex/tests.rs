use super::Target;
use crate::domain::reviews::{Candidate, Result};
use std::fs::{self, File, FileTimes};
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::time::UNIX_EPOCH;

fn rollout(path: &Path, marker: &str) -> Result<()> {
    let mut file = File::create(path)?;
    writeln!(file, r#"{{"payload":{{"id":"test"}}}}"#)?;
    write!(file, "{marker}")?;
    file.set_times(FileTimes::new().set_modified(UNIX_EPOCH))?;
    Ok(())
}

fn marker(candidate: Candidate) -> Result<String> {
    assert_eq!(candidate.modified, 0);
    Ok(candidate.text?.lines().nth(1).unwrap_or_default().into())
}

fn markers(root: &Path) -> Result<Vec<String>> {
    Target::Session("test")
        .in_sessions(root)
        .into_iter()
        .map(marker)
        .collect()
}

fn names(root: &Path, directories: bool) -> std::io::Result<Vec<String>> {
    fs::read_dir(root)?
        .filter_map(
            |entry| match entry.and_then(|entry| Ok((entry.file_type()?, entry))) {
                Ok((kind, entry)) if kind.is_dir() == directories => {
                    Some(Ok(entry.file_name().to_string_lossy().into_owned()))
                }
                Ok(_) => None,
                Err(error) => Some(Err(error)),
            },
        )
        .collect()
}

#[test]
fn equal_mtimes_keep_directory_and_file_order() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    for name in ["rollout-a.jsonl", "one", "rollout-b.jsonl", "two"] {
        let path = root.join(name);
        if name.starts_with("rollout-") {
            rollout(&path, name)?;
        } else {
            fs::create_dir_all(path.join("nested"))?;
            rollout(&path.join("rollout-dir.jsonl"), name)?;
            rollout(
                &path.join("nested/rollout-dir.jsonl"),
                &format!("{name}/nested"),
            )?;
        }
    }
    let mut expected = names(root, false)?;
    for name in names(root, true)?.into_iter().rev() {
        let nested = format!("{name}/nested");
        expected.extend([name, nested]);
    }
    assert_eq!(markers(root)?, expected);
    Ok(())
}

#[test]
fn follows_only_the_sessions_root_link() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    let outside = dir.path().join("outside");
    fs::create_dir_all(root.join(".hidden"))?;
    fs::create_dir(&outside)?;
    rollout(&outside.join("rollout-dir.jsonl"), "linked")?;
    rollout(&root.join(".hidden/rollout-dir.jsonl"), "hidden")?;
    rollout(&root.join("rollout-no.txt"), "extension")?;
    rollout(&root.join("other.jsonl"), "prefix")?;
    rollout(&root.join("rollout-日.jsonl"), "match")?;
    symlink(&outside, root.join("directory"))?;
    symlink(
        outside.join("rollout-dir.jsonl"),
        root.join("rollout-link.jsonl"),
    )?;
    let alias = dir.path().join("sessions");
    symlink(&root, &alias)?;
    assert_eq!(markers(&alias)?, ["match"]);
    Ok(())
}
