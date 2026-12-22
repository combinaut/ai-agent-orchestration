use super::TOOLS;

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
    for (tool, enabled) in TOOLS.iter().zip(form.enabled) {
        if !enabled || signed_in(tool.id) {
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
    use crate::external::doctor::DoneState;
    for check in checks {
        let mark = match check.state {
            DoneState::Ok => "✔",
            DoneState::Pending => "☐",
            DoneState::Failed => "✘",
        };
        lines.push(format!("{mark} {}", check.label));
        if let Some(fix) = &check.fix {
            lines.push(format!("  {fix}"));
        }
    }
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
