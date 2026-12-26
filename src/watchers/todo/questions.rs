use super::{BTreeMap, Paths, Status};
pub(super) fn with_live(
    dir: &std::path::Path,
    herdr: &str,
) -> super::Result<BTreeMap<String, Status>> {
    let mut statuses = super::collect(dir)?;
    add(herdr, &mut statuses);
    Ok(statuses)
}

fn add(herdr: &str, statuses: &mut BTreeMap<String, Status>) {
    use crate::{
        domain::agents::Herdr,
        external::agents::{Client, questions},
    };
    let Ok(paths) = Paths::from_env() else { return };
    if !paths.orch.state("questions").is_dir() {
        return;
    }
    let client = Client::with_bin(
        herdr.into(),
        Some(std::time::Instant::now() + std::time::Duration::from_millis(500)),
    );
    let Ok(mut data) = client.query(&["agent", "list"]) else {
        return;
    };
    let Some(agents) = data["agents"].as_array_mut() else {
        return;
    };
    questions::overlay(agents);
    merge(agents, statuses);
}

fn merge(agents: &[serde_json::Value], statuses: &mut BTreeMap<String, Status>) {
    use crate::{domain::agents::text, external::status_file};
    for agent in agents {
        let Some(questions) = agent["orch_questions"].as_array() else {
            continue;
        };
        let Some(name) = status_file::filename(text(agent, "workspace_id")) else {
            continue;
        };
        let Status::Active(items) = statuses
            .entry(name)
            .or_insert_with(|| Status::Active(Vec::new()))
        else {
            continue;
        };
        for question in questions.iter().filter_map(serde_json::Value::as_str) {
            let name = text(agent, "name");
            let label = if name.is_empty() {
                text(agent, "pane_id")
            } else {
                name
            };
            items.push(format!("{question} -> {label}"));
        }
    }
}
