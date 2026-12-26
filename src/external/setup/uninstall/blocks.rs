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
            if p.is_symlink() {
                return Ok(());
            }
            let path = p.canonicalize()?;
            self.blocks.entry(path.clone()).or_default();
            self.sidebar = Some(path);
        }
        Ok(())
    }

    pub(super) fn remove_blocks(
        &self,
        kept: &mut Vec<String>,
        restoring: bool,
    ) -> Result<(), Error> {
        for (path, blocks) in &self.blocks {
            if self.restores(path, restoring) {
                continue;
            }
            self.remove_file_blocks(path, blocks, kept)?;
        }
        Ok(())
    }

    fn remove_file_blocks(
        &self,
        path: &Path,
        blocks: &[String],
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
        let herdr = self.sidebar.as_deref() == Some(path);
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
            if let Some(tables) = &self.sidebar_tables {
                text = prune_tables(text, tables, &original);
            }
        }
        if text != original
            && (text.is_empty() && path.ends_with("rules/orch.rules")
                || text.trim().is_empty() && self.created_blocks.contains(path))
        {
            fs::remove_file(path)?;
        } else if text != original {
            shared::replace(path, &text)?;
        }
        Ok(())
    }
}
fn remove_saved(path: &Path, text: &mut String, block: &str, kept: &mut Vec<String>) {
    let mut matches = text.match_indices(block);
    if let Some((start, _)) = matches.next()
        && matches.next().is_none()
    {
        let from = block_start(text, start, block);
        text.replace_range(from..start + block.len(), "");
        return;
    }
    let label = block.lines().next().unwrap_or("managed block");
    kept.push(format!(
        "{label} in {} because the block changed or is no longer unique.",
        path.display()
    ));
}

fn block_start(text: &str, start: usize, block: &str) -> usize {
    if !block.starts_with("# >>> ai-agent-orchestration ") {
        return start;
    }
    let nl = if block.contains("\r\n") { "\r\n" } else { "\n" };
    apply::keys::block_start(&text[..start], nl)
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

fn prune_tables(mut text: String, tables: &[String], original: &str) -> String {
    let Ok(doc) = text.parse::<toml::Table>() else {
        return text;
    };
    for name in tables {
        if !doc
            .get(name)
            .and_then(toml::Value::as_table)
            .is_some_and(toml::Table::is_empty)
        {
            continue;
        }
        let block = if name == "ui" { "tabs" } else { "theme" };
        let header = format!("[{name}]");
        if !original.contains(&format!("{header}\n# >>> combinaut.agents {block}"))
            && !original.contains(&format!("{header}\r\n# >>> combinaut.agents {block}"))
        {
            continue;
        }
        if let Some(line) = text
            .split_inclusive('\n')
            .find(|line| line.trim() == header)
        {
            text = text.replacen(line, "", 1);
        }
    }
    text
}

impl Record {
    pub(super) fn track_sidebar(&mut self, config: &Path) -> Result<(), Error> {
        let text = config
            .is_file()
            .then(|| fs::read_to_string(config))
            .transpose()?;
        if self.sidebar.is_none() {
            let tables = text
                .as_deref()
                .unwrap_or_default()
                .parse::<toml::Table>()
                .unwrap_or_default();
            self.sidebar_tables = Some(
                ["ui", "theme"]
                    .into_iter()
                    .filter(|key| !tables.contains_key(*key))
                    .map(str::to_owned)
                    .collect(),
            );
        }
        self.sidebar = Some(config.to_owned());
        if let Some(text) = text {
            let path = config.canonicalize()?;
            self.sidebar = Some(path.clone());
            self.sections(path, &text);
        }
        Ok(())
    }
}
