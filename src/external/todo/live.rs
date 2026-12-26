use crate::{
    domain::agents::{Herdr, text},
    external::{
        agents::{Client, questions},
        status_file,
    },
    paths::Paths,
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub(crate) fn agents(herdr: &str) -> Option<Vec<Value>> {
    let paths = Paths::from_env().ok()?;
    if !paths.orch.state("questions").try_exists().ok()? {
        return Some(Vec::new());
    }
    let client = Client::with_bin(
        herdr.into(),
        Some(Instant::now() + Duration::from_millis(500)),
    );
    let mut data = client.query(&["agent", "list"]).ok()?;
    let Value::Array(mut agents) = data["agents"].take() else {
        return None;
    };
    questions::overlay(&mut agents);
    Some(agents)
}

pub(crate) fn wait_reason(agents: Option<&[Value]>, workspace: &str) -> Option<&'static str> {
    let Some(agents) = agents else {
        return Some("cannot reach Herdr");
    };
    agents
        .iter()
        .any(|agent| {
            agent["workspace_id"] == workspace
                && agent["agent"] == "claude"
                && agent["agent_status"] == "blocked"
        })
        .then_some("a question is open in the pane")
}

pub(crate) fn read(agents: &[Value]) -> BTreeMap<String, Vec<String>> {
    let mut result = BTreeMap::new();
    for agent in agents {
        let Some(questions) = agent["orch_questions"].as_array() else {
            continue;
        };
        let Some(source) = status_file::filename(text(agent, "workspace_id")) else {
            continue;
        };
        let name = text(agent, "name");
        let label = if name.is_empty() {
            text(agent, "pane_id")
        } else {
            name
        };
        let rows = result.entry(source).or_insert_with(Vec::new);
        rows.extend(
            questions.iter().filter_map(Value::as_str).map(|question| {
                format!("{}{question} -> {label}", crate::domain::todo::follow::PANE)
            }),
        );
    }
    result
}

pub(super) fn add(herdr: &str, sources: &mut BTreeMap<String, crate::domain::todo::Source>) {
    use crate::domain::todo::{Item, Source};
    for (name, questions) in read(&agents(herdr).unwrap_or_default()) {
        let source = sources
            .entry(name.clone())
            .or_insert_with(|| Source::Read(Vec::new()));
        let Source::Read(items) = source else {
            continue;
        };
        items.extend(questions.into_iter().map(|text| Item::new(&name, text)));
        items.sort_by(|a, b| a.text.cmp(&b.text));
    }
}
