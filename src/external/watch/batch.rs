use super::{Error, Path, PathBuf, Result, files};

pub(crate) fn batch(dir: &Path, extension: &str) -> Result<Vec<PathBuf>> {
    let paths = files(dir)?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|s| s == extension))
        .collect::<Vec<_>>();
    let mut remaining = 8_u64 * 1024 * 1024;
    for path in &paths {
        let Ok(info) = path.metadata() else { continue };
        remaining = remaining
            .checked_sub(info.len())
            .ok_or_else(|| Error::Invalid(format!("{} exceeds 8 MiB", dir.display())))?;
    }
    Ok(paths)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combined_input_limit() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["one.json", "two.json"] {
            std::fs::File::create(dir.path().join(name))
                .unwrap()
                .set_len(5 * 1024 * 1024)
                .unwrap();
        }
        assert!(batch(dir.path(), "json").is_err());
        assert_eq!(batch(dir.path(), "md").unwrap().len(), 0);
    }
}
