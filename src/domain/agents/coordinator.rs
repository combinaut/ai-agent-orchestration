use super::{Error, Result, Value, start::valid_pane, text};

#[derive(Debug, PartialEq)]
pub(crate) enum Action<'a> {
    Boot,
    Focus(&'a str),
    Launch,
}

pub(crate) fn decide(inside: bool, listing: Option<&Value>) -> Result<Action<'_>> {
    let Some(listing) = listing else {
        return if inside {
            Err(Error::Unavailable("cannot reach the current Herdr server"))
        } else {
            Ok(Action::Boot)
        };
    };
    let agents = listing["agents"]
        .as_array()
        .ok_or(Error::Invalid("invalid Herdr agent list"))?;
    let Some(agent) = agents.iter().find(|a| coordinator(a)) else {
        return Ok(Action::Launch);
    };
    pane(agent).map(Action::Focus)
}

pub(crate) fn restored<'a>(
    workspaces: &Value,
    panes: &'a Value,
    listing: &Value,
    mut available: impl FnMut(&str) -> bool,
) -> Option<&'a Value> {
    let agents = listing["agents"].as_array()?;
    let panes = panes["panes"].as_array()?;
    workspaces["workspaces"]
        .as_array()?
        .iter()
        .find_map(|workspace| {
            if workspace["label"] != "Coordinator" || workspace["tab_count"] != 1 {
                return None;
            }
            let id = workspace["workspace_id"].as_str()?;
            let views: Vec<_> = panes
                .iter()
                .filter(|row| row["workspace_id"] == id)
                .collect();
            let mut candidates = views.iter().copied().filter(|row| row["label"] != "To-do");
            let row = candidates.next()?;
            if candidates.next().is_some() || workspace["pane_count"] != views.len() {
                return None;
            }
            let pane_id = pane(row).ok()?;
            if row["agent_status"] != "unknown"
                || agents.iter().any(|agent| agent["pane_id"] == pane_id)
            {
                return None;
            }
            available(pane_id).then_some(row)
        })
}

pub(crate) fn idle_shell(info: &Value, id: &str) -> bool {
    info["pane_id"] == id
        && info["shell_pid"]
            .as_u64()
            .is_some_and(|pid| pid > 0 && info["foreground_process_group_id"].as_u64() == Some(pid))
}

pub(crate) fn empty_prompt(frame: &str) -> bool {
    let Some(line) = frame.trim_end().lines().last() else {
        return false;
    };
    let line = line.trim();
    if matches!(line, "❯" | "$" | "%" | "➜") {
        return true;
    }
    if let Some(path) = line.strip_prefix("➜ ") {
        let mut words = path.split_whitespace();
        return words.next().is_some()
            && words.all(|word| word.starts_with("git:(") && word.ends_with(')') || word == "✗");
    }
    let Some(prefix) = line.strip_suffix(['$', '%']) else {
        return false;
    };
    let prefix = prefix.trim_end();
    !prefix.is_empty()
        && prefix.split_whitespace().count() <= 2
        && prefix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-@~/: ".contains(c))
}

pub(crate) fn pane(row: &Value) -> Result<&str> {
    let id = text(row, "pane_id");
    if !valid_pane(id) {
        return Err(Error::Invalid("invalid Coordinator pane id"));
    }
    Ok(id)
}

pub(crate) fn coordinator(agent: &Value) -> bool {
    agent["tokens"]["role"] == "coordinator"
        || (matches!(text(agent, "agent"), "" | "claude")
            && (matches!(text(agent, "name"), "coordinator" | "Coordinator")
                || ["terminal_title_stripped", "terminal_title"]
                    .iter()
                    .any(|key| text(agent, key) == "Coordinator")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_an_outside_start_can_boot() {
        assert_eq!(decide(false, None).unwrap(), Action::Boot);
        assert!(decide(true, None).is_err());
    }

    #[test]
    fn existing_server() {
        for inside in [true, false] {
            check(inside);
        }
    }
    fn check(inside: bool) {
        let list = json!({"agents":[{"name":"worker"}]});
        assert_eq!(decide(inside, Some(&list)).unwrap(), Action::Launch);
        for mut row in [
            json!({"tokens":{"role":"coordinator"}}),
            json!({"name":"coordinator"}),
            json!({"terminal_title_stripped":"Coordinator"}),
        ] {
            row["pane_id"] = json!("w1:p1");
            assert_eq!(
                decide(inside, Some(&json!({"agents":[row]}))).unwrap(),
                Action::Focus("w1:p1")
            );
        }
    }
}

#[test]
fn codex_worker_cannot_claim_coordinator() {
    assert!(!super::start::valid_name("coordinator"));
}
#[test]
fn codex_worker_is_not_the_coordinator() {
    assert!(!coordinator(
        &serde_json::json!({"name":"coordinator","agent":"codex"})
    ));
}

#[test]
fn shell_prompt_after_output() {
    for prompt in [
        "user@host ~ %",
        "bash-3.2$",
        "project on main\n❯",
        "project $",
        "➜  repo git:(main) ✗",
    ] {
        assert!(empty_prompt(&format!("old output\n{prompt}\n")));
        assert!(!empty_prompt(&format!("{prompt} draft")));
    }
}

#[test]
fn restored_coordinator_ignores_todo_pane() {
    let workspaces = serde_json::json!({"workspaces":[{"label":"Coordinator","workspace_id":"w","pane_count":2,"tab_count":1}]});
    let panes = serde_json::json!({"panes":[{"workspace_id":"w","label":"To-do","pane_id":"t"},{"workspace_id":"w","pane_id":"p","agent_status":"unknown"}]});
    let listing = serde_json::json!({"agents":[]});
    assert_eq!(
        restored(&workspaces, &panes, &listing, |_| true).unwrap()["pane_id"],
        "p"
    );
}
