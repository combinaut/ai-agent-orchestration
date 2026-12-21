use super::{App, Result, Row};
use crate::{domain::settings::BLOCKS, tui::widgets::step};
use crossterm::event::KeyCode as Key;

pub(super) type Blocks = Vec<(&'static str, bool)>;

pub(super) fn order(value: &str) -> Blocks {
    let mut blocks: Blocks = BLOCKS
        .iter()
        .map(|&b| (b, value.split(',').any(|v| v == b)))
        .collect();
    blocks.sort_by_key(|(name, _)| {
        value
            .split(',')
            .position(|v| v == *name)
            .unwrap_or(usize::MAX)
    });
    blocks
}

fn label(name: &str) -> &'static str {
    match name {
        "model" => "Model",
        "context" => "Context",
        "repo" => "Repo",
        "worktree" => "Worktree",
        "branch" => "Branch",
        "style" => "Output style",
        _ => "AI usage",
    }
}

pub(super) fn block_line(name: &str, on: bool) -> String {
    let note = match name {
        "branch" => " (hidden in a worktree)",
        "style" => " (hidden when default)",
        _ => "",
    };
    let mark = if on { 'x' } else { ' ' };
    format!("    [{mark}] {}{note}", label(name))
}

impl App {
    pub(super) fn preview(&self) -> String {
        let values = self
            .blocks
            .iter()
            .filter(|(_, on)| *on)
            .map(|(name, _)| label(name))
            .collect::<Vec<_>>();
        if values.is_empty() {
            return "Preview: (empty)".into();
        }
        format!("Preview: {}", values.join(" | "))
    }

    pub(super) fn status(&mut self, key: Key, row: Row) -> Result<()> {
        let mut blocks = self.blocks.clone();
        let next = step(self.index, key, blocks.len());
        match key {
            Key::Up | Key::Down => {
                self.index = next;
                return Ok(());
            }
            Key::Char('s') => return self.save(true),
            Key::Char('r') if self.draft.writable(row.setting).is_err() => {
                self.draft.revert(row.setting);
                self.refresh();
                return Ok(());
            }
            Key::Char('r' | 'u') => blocks = order(row.setting.default),
            Key::Char(' ') => blocks[self.index].1 ^= true,
            Key::Char('K' | 'J') => blocks.swap(self.index, next),
            _ => return Ok(()),
        }
        let value = blocks
            .iter()
            .filter_map(|&(name, on)| on.then_some(name))
            .collect::<Vec<_>>()
            .join(",");
        self.stage(row, &value)?;
        self.blocks = blocks;
        self.index = next;
        Ok(())
    }
}
