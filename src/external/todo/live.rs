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

fn agents(herdr: &str) -> Option<Vec<Value>> {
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

pub(crate) fn blocked(herdr: &str, workspace: &str) -> bool {
    agents(herdr).is_none_or(|agents| {
        agents.iter().any(|agent| {
            agent["workspace_id"] == workspace
                && agent["agent"] == "claude"
                && (agent["agent_status"] == "blocked"
                    || questions::recorded(text(agent, "pane_id")).unwrap_or(true))
        })
    })
}

#[derive(Default)]
pub(crate) struct Questions(Vec<String>);

pub(crate) fn read(herdr: &str) -> BTreeMap<String, Questions> {
    let mut result = BTreeMap::new();
    for agent in agents(herdr).unwrap_or_default() {
        let Some(questions) = agent["orch_questions"].as_array() else {
            continue;
        };
        let Some(source) = status_file::filename(text(&agent, "workspace_id")) else {
            continue;
        };
        let name = text(&agent, "name");
        let label = if name.is_empty() {
            text(&agent, "pane_id")
        } else {
            name
        };
        let rows = result.entry(source).or_insert_with(Questions::default);
        rows.0.extend(
            questions
                .iter()
                .filter_map(Value::as_str)
                .map(|question| format!("{question} -> {label}")),
        );
    }
    result
}

impl Questions {
    pub(crate) fn merge(&self, items: &mut Vec<String>) {
        use crate::domain::todo::{follow::PANE, live::same_question};
        for question in &self.0 {
            items.retain(|item| !same_question(question, item));
            items.push(format!("{PANE}{question}"));
        }
    }
}

pub(super) fn add(herdr: &str, sources: &mut BTreeMap<String, crate::domain::todo::Source>) {
    use crate::domain::todo::{Item, Source};
    for (name, questions) in read(herdr) {
        let source = sources
            .entry(name.clone())
            .or_insert_with(|| Source::Read(Vec::new()));
        let Source::Read(items) = source else {
            continue;
        };
        let mut rows = items.iter().map(|item| item.text.clone()).collect();
        questions.merge(&mut rows);
        *items = rows
            .into_iter()
            .map(|text| Item::new(&name, text))
            .collect();
    }
}
