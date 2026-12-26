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
            if workspace["label"] != "Coordinator"
                || workspace["pane_count"] != 1
                || workspace["tab_count"] != 1
            {
                return None;
            }
            let id = workspace["workspace_id"].as_str()?;
            let row = panes.iter().find(|row| row["workspace_id"] == id)?;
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
    let Some(host) = frame.trim_end().strip_suffix(" ~ %") else {
        return false;
    };
    let Some((user, machine)) = host.split_once('@') else {
        return false;
    };
    [user, machine].iter().all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    })
}

pub(crate) fn pane(row: &Value) -> Result<&str> {
    let id = text(row, "pane_id");
    if !valid_pane(id) {
        return Err(Error::Invalid("invalid Coordinator pane id"));
    }
    Ok(id)
}

pub(super) fn coordinator(agent: &Value) -> bool {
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
