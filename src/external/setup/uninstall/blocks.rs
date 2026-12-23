use super::{Error, Path, Record, apply, fs, shared};
use crate::tui::sidebar;

impl Record {
    pub(super) fn include_sidebar(&mut self, home: &Path) -> Result<(), Error> {
        if self.sidebar.is_none() && self.plugins.contains_key("combinaut.agents") {
            let config = apply::keys::path(home);
            if config.is_file() && !config.is_symlink() {
                self.sidebar = Some(config.canonicalize()?);
            }
        }
        if let Some(p) = &self.sidebar
            && p.is_file()
        {
            self.blocks.entry(p.clone()).or_default();
        }
        Ok(())
    }

    pub(super) fn remove_blocks(&self, kept: &mut Vec<String>) -> Result<(), Error> {
        for (path, blocks) in &self.blocks {
            remove_file_blocks(path, blocks, self.sidebar.as_ref() == Some(path), kept)?;
        }
        Ok(())
    }
}

fn remove_file_blocks(
    path: &Path,
    blocks: &[String],
    herdr: bool,
    kept: &mut Vec<String>,
) -> Result<(), Error> {
    if !shared::regular(path) {
        if path.is_symlink() || path.try_exists()? {
            kept.push(format!(
                "settings in {} because the file path changed.",
                path.display()
            ));
        }
        return Ok(());
    }
    let original = fs::read_to_string(path)?;
    let mut text = original.clone();

    for block in blocks
        .iter()
        .filter(|b| !herdr || !b.starts_with("# >>> combinaut.agents "))
    {
        remove_saved(path, &mut text, block, kept);
    }
    if herdr {
        text = remove_sidebar(path, text, kept);
    }
    if text != original && text.is_empty() && path.ends_with("rules/orch.rules") {
        fs::remove_file(path)?;
    } else if text != original {
        shared::replace(path, &text)?;
    }
    Ok(())
}
fn remove_saved(path: &Path, text: &mut String, block: &str, kept: &mut Vec<String>) {
    if text.matches(block).count() == 1 {
        *text = text.replacen(block, "", 1);
        return;
    }
    let label = block.lines().next().unwrap_or("managed block");
    kept.push(format!(
        "{label} in {} because the block changed or is no longer unique.",
        path.display()
    ));
}

fn remove_sidebar(path: &Path, mut text: String, kept: &mut Vec<String>) -> String {
    for name in ["rows", "tabs", "theme", "palette"] {
        match sidebar::strip(text.clone(), name) {
            Err(_) => kept.push(format!(
                "sidebar {name} in {} because its markers are missing or duplicated.",
                path.display()
            )),
            Ok(body) => text = body,
        }
    }
    text
}
