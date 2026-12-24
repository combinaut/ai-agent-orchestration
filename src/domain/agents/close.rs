use super::{Error, Result, Value, providers};

pub(crate) fn cell(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
pub(crate) fn safe(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', '\0'])
}

fn architect(value: &Value) -> bool {
    value
        .as_str()
        .and_then(|s| s.strip_prefix("Architect::"))
        .is_some_and(|s| !s.is_empty() && !s.contains(char::is_whitespace))
}

fn protected(agent: &Value) -> bool {
    super::coordinator::coordinator(agent)
        || agent["tokens"]["role"] == "architect"
        || architect(&agent["name"])
        || architect(&agent["terminal_title_stripped"])
}

fn verify_pane(pane: &str, agent: &Value) -> Result<()> {
    if agent.get("pane_id").is_some_and(|id| id != pane) {
        return Err(Error::Invalid("agent pane mismatch"));
    }
    Ok(())
}

pub(crate) fn caller(pane: &str, agent: &Value, workspace: &str) -> Result<String> {
    verify_pane(pane, agent)?;
    let name = agent["name"].as_str().unwrap_or_default();
    if agent["tokens"]["role"] != "architect"
        || name.is_empty()
        || agent["workspace_id"] != workspace
    {
        return Err(Error::Message(format!(
            "the caller {pane} is not a named architect pane"
        )));
    }
    if !safe(name) {
        return Err(Error::Message(format!(
            "the caller name '{name}' is not a file name"
        )));
    }
    Ok(name.to_owned())
}

pub(crate) struct Worker {
    pub(crate) caller: String,
    pub(crate) tree: String,
    pub(crate) kind: String,
    pub(crate) session: Option<String>,
    name: String,
    pane: String,
}
fn text<'a>(v: &'a Value, default: &'a str) -> &'a str {
    v.as_str().filter(|s| !s.is_empty()).unwrap_or(default)
}

pub(crate) fn check_target(pane: &str, own: &str, workspace: &str) -> Result<()> {
    if own == pane {
        return Err(Error::Invalid("an architect never closes its own pane"));
    }
    if own.is_empty() || workspace.is_empty() {
        return Err(Error::Invalid("missing caller"));
    }
    Ok(())
}

pub(crate) fn worker_workspace<'a>(pane: &str, agent: &'a Value) -> Result<&'a str> {
    verify_pane(pane, agent)?;
    if protected(agent) {
        let role = text(&agent["tokens"]["role"], "an architect");
        return Err(Error::Message(format!("{pane} is {role}, not a worker")));
    }
    agent["workspace_id"]
        .as_str()
        .ok_or(Error::Invalid("missing worker workspace"))
}

pub(crate) fn facts(
    name: String,
    pane: &str,
    workspace: &str,
    agent: &Value,
    row: &Value,
) -> Result<Worker> {
    if row["tokens"]["owner"] != workspace {
        let owner = text(&row["tokens"]["owner"], "none");
        return Err(Error::Message(format!(
            "{pane} belongs to workspace owner {owner}, not {workspace}"
        )));
    }
    let session = &agent["agent_session"];
    let tree = text(
        &row["worktree"]["checkout_path"],
        text(&agent["cwd"], "unknown"),
    );
    Ok(Worker {
        caller: name,
        pane: pane.into(),
        tree: tree.into(),
        name: text(&agent["name"], "unnamed").into(),
        kind: text(&session["agent"], text(&agent["agent"], "")).into(),
        session: session["value"]
            .as_str()
            .filter(|s| !matches!(s.trim(), "" | "unknown"))
            .map(str::to_owned),
    })
}

impl Worker {
    pub(crate) fn line(&self, stamp: &str, branch: &str, task: &str, report: &str) -> String {
        let resume = self.session.as_ref().map_or_else(
            || "session ID unavailable".into(),
            |session| {
                let command = providers::find(&self.kind).map_or("session", |t| t.resume);
                format!("{command} {}", cell(session))
            },
        );
        let report = if report.trim().is_empty() {
            "none"
        } else {
            report
        };
        format!(
            "- {stamp} {} ({}): {} | report {} | branch {} | worktree {} | resume: {resume}",
            cell(&self.pane),
            cell(&self.name),
            cell(task),
            cell(report),
            cell(branch),
            cell(&self.tree)
        )
    }
}

pub(crate) fn append(text: &str, line: &str) -> String {
    const HEADER: &str = "## Closed workers";
    let mut lines: Vec<_> = text.split('\n').collect();
    let Some(index) = lines.iter().position(|s| s.eq_ignore_ascii_case(HEADER)) else {
        let sep = spacing(text);
        return format!("{text}{sep}{HEADER}\n{line}\n");
    };
    let start = index + 1;
    let end = lines[start..]
        .iter()
        .position(|s| s.starts_with('#'))
        .map_or(lines.len(), |n| start + n);
    let mut count = 0;
    let mut body: Vec<_> = lines[start..end]
        .iter()
        .copied()
        .rev()
        .filter(|s| {
            if s.starts_with("- ") {
                count += 1;
                return count < 10;
            }
            true
        })
        .collect();
    body.reverse();
    let pos = body
        .iter()
        .rposition(|s| !s.trim().is_empty())
        .map_or(0, |i| i + 1);
    body.insert(pos, line);
    lines.splice(start..end, body);
    lines.join("\n")
}

#[cfg(test)]
mod tests;
fn spacing(text: &str) -> &'static str {
    if text.is_empty() || text.ends_with("\n\n") {
        ""
    } else if text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    }
}
