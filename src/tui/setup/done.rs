use super::{Frame, Key, TOOLS, lines};
use ratatui::layout::Rect;

impl super::Form {
    pub(super) fn install_checks(&self) -> Vec<crate::external::doctor::DoneCheck> {
        use crate::external::doctor::DoneCheck;
        let mut checks = vec![DoneCheck::installed()];
        for (i, tool) in TOOLS.iter().enumerate() {
            if self.enabled[i] && !self.detected.found[i] {
                checks.push(DoneCheck::bad(
                    format!("{} is not installed", tool.name),
                    tool.install(),
                ));
            }
        }
        checks
    }
}

#[derive(Default)]
pub(super) struct Scroll {
    offset: u16,
    limit: u16,
}

impl Scroll {
    pub(super) fn draw(&mut self, f: &mut Frame, area: Rect, rows: &[String]) {
        let lines: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| lines::format_line(row, i == 0, area.width))
            .collect();
        let height = lines.iter().fold(0u16, |n, (_, h)| n.saturating_add(*h));
        self.limit = height.saturating_sub(area.height);
        self.offset = self.offset.min(self.limit);
        lines::draw_from(f, area, lines, self.offset);
    }

    pub(super) fn key(&mut self, key: Key) {
        self.offset = match key {
            Key::Up => self.offset.saturating_sub(1),
            Key::Down => self.offset.saturating_add(1).min(self.limit),
            Key::Home => 0,
            Key::End => self.limit,
            _ => self.offset,
        };
    }

    pub(super) fn overflows(&self) -> bool {
        self.limit > 0
    }
}

pub(super) struct Login {
    pub label: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
}

pub(super) fn missing_logins(
    form: &super::Form,
    signed_in: impl Fn(&str) -> bool,
    gh_signed_in: bool,
) -> Vec<Login> {
    let mut out = vec![];
    for (_, tool) in form.available() {
        if signed_in(tool.id) {
            continue;
        }
        let step = match tool.id {
            "claude" => ("Claude", "claude", &["auth", "login"][..]),
            "codex" => ("Codex", "codex", &["login"][..]),
            "gemini" => ("Gemini", "agy", &["login"][..]),
            _ => continue,
        };
        out.push(Login {
            label: step.0,
            program: step.1,
            args: step.2,
        });
    }
    if !gh_signed_in {
        out.push(Login {
            label: "GitHub",
            program: "gh",
            args: &["auth", "login"],
        });
    }
    out
}

pub(super) fn done_rows(
    checks: &[crate::external::doctor::DoneCheck],
    missing: &[Login],
    font: bool,
) -> Vec<String> {
    use crate::external::doctor::DoneState;
    let headline = if checks.iter().any(|c| c.state == DoneState::Failed) {
        "Setup finished with items to fix"
    } else {
        "🎉  You're ready to go"
    };
    let mut lines = vec![headline.into(), String::new()];
    push_checks(checks, missing, &mut lines);
    lines.push(String::new());
    if missing.is_empty() {
        lines.push("Press Enter to start your Coordinator.".into());
    } else {
        let all: Vec<_> = missing.iter().collect();
        let names = join_labels(&all);
        lines.push("Press Enter to start. orch signs you in where needed".into());
        lines.push(format!("({names}) and opens your Coordinator."));
    }
    lines.push(String::new());
    if font {
        lines.push("Sidebar icons show after your next terminal restart.".into());
    }
    lines.push("Change settings any time: orch setup".into());
    lines
}

fn push_checks(
    checks: &[crate::external::doctor::DoneCheck],
    missing: &[Login],
    lines: &mut Vec<String>,
) {
    lines.extend(
        checks
            .iter()
            .flat_map(crate::external::doctor::DoneCheck::rows),
    );
    let tools: Vec<_> = missing.iter().filter(|l| l.label != "GitHub").collect();
    if !tools.is_empty() {
        let names = join_labels(&tools);
        lines.push(format!("☐ {names}: not signed in yet. Enter signs you in"));
    }
}

fn join_labels(missing: &[&Login]) -> String {
    missing
        .iter()
        .map(|l| l.label)
        .collect::<Vec<_>>()
        .join(", ")
}
