use super::{App, Result, Row, rows::Item};
use crate::domain::statusline::Prompt;
use crate::{domain::settings::BLOCKS, tui::widgets::step};
use ansi_to_tui::IntoText;
use crossterm::event::KeyCode as Key;
use ratatui::text::Text;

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

const MODEL: &str = "Opus 5.5";

impl App {
    pub(super) fn status_items(&self) -> (Vec<Item>, usize) {
        let mut rows: Vec<_> = self
            .blocks
            .iter()
            .enumerate()
            .map(|(i, &(name, on))| self.block_item(i, name, on))
            .collect();
        rows.push(Item::heading(""));
        rows.push(Item::heading("Preview"));
        rows.extend(
            self.preview()
                .lines
                .into_iter()
                .map(|line| Item::raw(None, line, 0)),
        );
        (rows, self.index)
    }

    fn block_item(&self, index: usize, name: &str, on: bool) -> Item {
        let values = &self.status_values;
        let note = match name {
            "branch" => " (hidden in a worktree)",
            "style" => " (hidden when default)",
            _ => "",
        };
        let usage;
        let shown = match name {
            "model" => MODEL,
            "context" => "81% 191k",
            "repo" => &values.repo.name,
            "worktree" if values.repo.tree.is_empty() => "feat-demo",
            "worktree" => &values.repo.tree,
            "branch" if values.repo.branch.is_empty() => "main",
            "branch" => &values.repo.branch,
            "style" if matches!(values.style.as_str(), "" | "default") => "concise",
            "style" => &values.style,
            _ => {
                usage = values
                    .usage
                    .as_deref()
                    .unwrap_or_default()
                    .into_text()
                    .unwrap_or_default()
                    .to_string();
                &usage
            }
        };
        let mark = ['✗', '✓'][usize::from(on)];
        let name = format!("{mark} {}", label(name));
        Item::pair(Some(index), name, 27, format!("{shown}{note}"))
    }

    pub(super) fn preview(&self) -> Text<'static> {
        let values = &self.status_values;
        let blocks = self
            .blocks
            .iter()
            .filter_map(|&(name, on)| on.then_some(name))
            .collect::<Vec<_>>()
            .join(",");
        let prompt = Prompt(serde_json::json!({
            "model":{"display_name":MODEL},
            "context_window":{"remaining_percentage":81,"current_usage":{"input_tokens":191_000}},
            "output_style":{"name":values.style}
        }));
        let line = prompt.render(&blocks, &values.repo, values.usage.as_deref());
        let shown = if line.is_empty() {
            "\x1b[2m(empty)\x1b[0m"
        } else {
            &line
        };
        shown.into_text().unwrap_or_default()
    }

    pub(super) fn status(&mut self, key: Key, row: Row) -> Result<()> {
        let mut blocks = self.blocks.clone();
        let next = step(self.index, key, blocks.len());
        match key {
            Key::Up | Key::Down => {
                self.index = next;
                return Ok(());
            }
            Key::Char('r') => {
                self.draft.revert(row.setting);
                self.refresh();
                return Ok(());
            }
            Key::Char('u') => blocks = order(row.setting.default),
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
