use super::App;
use crate::{Cost, Provider, tui::theme::clean};
use ratatui::text::Line;
use std::collections::BTreeMap;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

fn grouped(text: &str) -> String {
    let (whole, tail) = text.split_at(text.find('.').unwrap_or(text.len()));
    let mut result = String::new();
    for (i, c) in whole.char_indices() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result + tail
}
fn label(c: &Cost, width: usize) -> String {
    let mut note = if c.missing > 0 && c.amount.is_some() {
        format!(" ({} unpriced)", c.missing)
    } else {
        String::new()
    };
    if note.len() >= width {
        note.clear();
    }
    let name = clean(&c.workspace);
    let mut space = width.saturating_sub(note.len());
    if name.width() <= space {
        return name + &note;
    }
    let short: String = name
        .chars()
        .take_while(|c| {
            space = space.saturating_sub(c.width().unwrap_or_default());
            space > 0
        })
        .collect();
    format!("{short}…{note}")
}
fn costs(costs: &[Cost], width: usize) -> Vec<Line<'static>> {
    let amounts: Vec<_> = costs
        .iter()
        .map(|c| {
            c.amount.map_or_else(
                || "unknown".into(),
                |v| format!("${}", grouped(&format!("{v:.2}"))),
            )
        })
        .collect();
    let n = amounts.iter().map(String::len).max().unwrap_or_default();
    let indent = " ".repeat(width.saturating_sub(n + 3).min(3));
    let space = width.saturating_sub(indent.len() + n + 2);
    let names: Vec<_> = costs.iter().map(|c| label(c, space)).collect();
    let column = names.iter().map(|s| s.width()).max().unwrap_or_default();
    names
        .into_iter()
        .zip(amounts)
        .map(|(name, value)| {
            let amount = value.strip_prefix('$').map_or_else(
                || format!("{value:>n$}"),
                |v| format!("${v:>w$}", w = n - 1),
            );
            if n > width {
                return "…".into();
            }
            if space == 0 {
                return format!("{amount:>width$}").into();
            }
            let gap = " ".repeat(column - name.width() + 2);
            format!("{indent}{name}{gap}{amount}").into()
        })
        .collect()
}
impl App {
    pub(super) fn details(&self, p: Provider, width: usize) -> Vec<Line<'static>> {
        let workers: Vec<_> = self
            .data
            .workers
            .iter()
            .flatten()
            .filter(|w| w.provider == p)
            .collect();
        let missing = if self.first {
            "refreshing…"
        } else {
            "unknown"
        };
        if self.tab == 0 {
            return self.counts(&workers, missing, width);
        }
        let mut lines = self.costs(p, width);
        if workers.is_empty() {
            let label = if self.data.workers.is_none() {
                missing
            } else {
                "No workers"
            };
            lines.push(format!("   {label}").into());
        }
        let w = u16::try_from(width).unwrap_or(u16::MAX);
        lines.extend(
            workers
                .into_iter()
                .flat_map(|worker| worker_lines(worker, w)),
        );
        lines
    }
    fn costs(&self, p: Provider, width: usize) -> Vec<Line<'static>> {
        let mut lines = vec![Line::default()];
        lines.extend(crate::tui::widgets::wrap::wrap_indented(
            &Line::from(" "),
            "Cumulative costs of sessions closed this week".into(),
            1,
            u16::try_from(width).unwrap_or(u16::MAX),
        ));
        match self
            .data
            .snapshot
            .costs
            .as_deref()
            .filter(|_| p == Provider::Claude)
        {
            None => lines.push("   unknown".into()),
            Some([]) => lines.push("   No closed sessions".into()),
            Some(rows) => lines.extend(costs(rows, width)),
        }
        lines.extend([Line::default(), " Running now".into()]);
        lines
    }
    fn counts(
        &self,
        workers: &[&super::Worker],
        missing: &str,
        width: usize,
    ) -> Vec<Line<'static>> {
        let mut counts = BTreeMap::new();
        for w in workers {
            *counts.entry(clean(&w.model)).or_insert(0) += 1;
        }
        let models = counts
            .into_iter()
            .map(|(name, n)| format!("{n} {name}"))
            .collect::<Vec<_>>()
            .join(", ");
        let count = if self.data.workers.is_none() {
            missing.into()
        } else {
            format!("{} running", workers.len())
        };
        let value = if models.is_empty() {
            count
        } else {
            format!("{count}  {models}")
        };
        crate::tui::widgets::wrap::wrap_pair(
            "  ",
            "Workers".into(),
            13,
            value.into(),
            u16::try_from(width).unwrap_or(u16::MAX),
        )
    }
}

fn worker_lines(w: &super::Worker, width: u16) -> Vec<Line<'static>> {
    let tokens = w
        .tokens
        .map_or_else(|| "unknown".into(), |n| grouped(&n.to_string()));
    let text = format!(
        "{}  {}  {}  {tokens} tokens",
        clean(&w.workspace),
        clean(&w.name),
        clean(&w.model)
    );
    crate::tui::widgets::wrap::wrap_indented(&"   ".into(), text.into(), 3, width)
}

#[test]
fn amounts_stay_aligned_after_wide_labels() {
    let items = [
        Cost {
            workspace: "研究".into(),
            amount: Some(2000.25),
            missing: 0,
        },
        Cost {
            workspace: "alpha".into(),
            amount: Some(3.),
            missing: 1,
        },
    ];
    let lines = costs(&items, 55);
    assert_eq!(lines[0].width(), lines[1].width());
    assert!(lines[0].to_string().ends_with("$2,000.25"));
    assert!(lines[1].to_string().contains("alpha (1 unpriced)"));
    assert_eq!(costs(&items, 3)[0].to_string(), "…");
}
