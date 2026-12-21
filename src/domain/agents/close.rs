use super::{Error, Herdr, Result, Value, providers};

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
    matches!(
        agent["tokens"]["role"].as_str(),
        Some("architect" | "coordinator")
    ) || architect(&agent["name"])
        || architect(&agent["terminal_title_stripped"])
}

fn caller(client: &impl Herdr, pane: &str, workspace: &str) -> Result<String> {
    let row = client.query(&["agent", "get", pane])?;
    let agent = &row["agent"];
    let name = agent["name"].as_str().unwrap_or_default();
    if agent["tokens"]["role"] != "architect" || !safe(name) || agent["workspace_id"] != workspace {
        return Err(Error::Invalid(
            "caller must be a named architect in the calling workspace",
        ));
    }
    Ok(name.to_owned())
}

pub(crate) struct Worker {
    pub(crate) caller: String,
    pub(crate) tree: String,
    pub(crate) kind: String,
    pub(crate) session: String,
    name: String,
    pane: String,
}
fn text<'a>(v: &'a Value, default: &'a str) -> &'a str {
    v.as_str().filter(|s| !s.is_empty()).unwrap_or(default)
}

pub(crate) fn facts(client: &impl Herdr, pane: &str, own: &str, workspace: &str) -> Result<Worker> {
    if own.is_empty() || workspace.is_empty() || own == pane {
        return Err(Error::Invalid("missing caller or self close"));
    }
    let name = caller(client, own, workspace)?;
    let agent = &client.query(&["agent", "get", pane])?["agent"];
    if protected(agent) {
        return Err(Error::Invalid("protected pane"));
    }
    let id = agent["workspace_id"]
        .as_str()
        .ok_or(Error::Invalid("missing worker workspace"))?;
    let row = &client.query(&["workspace", "get", id])?["workspace"];
    if row["tokens"]["owner"] != workspace {
        return Err(Error::Invalid("workspace owner mismatch"));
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
        session: text(&session["value"], "unknown").into(),
    })
}

impl Worker {
    pub(crate) fn line(&self, stamp: &str, branch: &str, task: &str, report: &str) -> String {
        let resume = providers::find(&self.kind).map_or("session", |t| t.resume);
        let report = if report.trim().is_empty() {
            "none"
        } else {
            report
        };
        format!(
            "- {stamp} {} ({}): {} | report {} | branch {} | worktree {} | resume: {resume} {}",
            cell(&self.pane),
            cell(&self.name),
            cell(task),
            cell(report),
            cell(branch),
            cell(&self.tree),
            cell(&self.session)
        )
    }
}

pub(crate) fn append(text: &str, line: &str) -> String {
    const HEADER: &str = "## Closed workers";
    let mut lines: Vec<_> = text.split('\n').collect();
    let Some(index) = lines.iter().position(|s| *s == HEADER) else {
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
