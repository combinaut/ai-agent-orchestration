use super::{Panel, detail, heading, marked};
use ratatui::text::Line;
use std::path::Path;

fn folder(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

impl Panel {
    fn folder_label<'a>(&self, path: &'a str) -> &'a str {
        let name = folder(path);
        if self
            .report
            .iter()
            .filter_map(|step| step.clone.as_deref())
            .any(|other| other != path && folder(other) == name)
        {
            return path;
        }
        name
    }

    fn summary(&self) -> String {
        let mut fixed = 0;
        let mut failed = 0;
        for group in self.report.chunk_by(|a, b| a.name == b.name) {
            if group
                .iter()
                .any(|s| s.outcome.as_ref().is_some_and(Result::is_err))
            {
                failed += 1;
            } else if group.iter().all(|s| s.outcome.is_some()) {
                fixed += 1;
            }
        }
        if failed > 0 {
            return format!("{fixed} fixed, {failed} failed.");
        }
        let noun = if fixed == 1 { "problem" } else { "problems" };
        format!("Done. {fixed} {noun} fixed.")
    }

    pub(super) fn result_lines(&self) -> Vec<Line<'static>> {
        let mut lines = vec![Line::default()];
        if let Some(step) = self
            .report
            .iter()
            .find(|s| s.outcome.is_none() && s.running)
            .or_else(|| self.report.iter().find(|s| s.outcome.is_none()))
        {
            lines.push(heading(format!("Running {}", step.name)));
            lines.push(detail(&step.text));
        } else {
            lines.push(heading(self.summary()));
        }
        for group in self.report.chunk_by(|a, b| a.name == b.name) {
            self.group_lines(group, &mut lines);
        }
        lines
    }

    fn group_lines(&self, group: &[super::super::result::Step], lines: &mut Vec<Line<'static>>) {
        let mut previous = "";
        for step in group {
            let Some(outcome) = &step.outcome else { break };
            let mark = if outcome.is_ok() { "✓" } else { "✗" };
            if mark != previous {
                lines.push(Line::default());
                lines.push(marked(mark, &step.name));
                previous = mark;
            }
            let text = match (&step.clone, outcome) {
                (Some(path), Ok(())) => format!("{} {}", step.text, self.folder_label(path)),
                (Some(path), Err(reason)) => format!("{}: {reason}", self.folder_label(path)),
                (_, Err(reason)) => reason.clone(),
                _ => step.text.clone(),
            };
            lines.push(detail(&text));
        }
    }
}
