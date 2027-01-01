pub(super) mod agy;
use crate::{
    domain::{
        agents::text,
        remote::agents::{AgentsSnapshot, MAX_AGENTS, project},
    },
    external::{
        agents::{questions, signals},
        paths::Paths,
        remote::todo::{Live, PaneChecks},
        sidebar::{self, Session},
        usage::gemini_sensor,
        watch::sensors::Sensors,
    },
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MODEL_BUDGET: Duration = Duration::from_secs(2);

pub(crate) struct Collector<'a> {
    paths: &'a Paths,
    socket: PathBuf,
    questions: questions::remote::Context,
    pub(super) chat: Option<(&'a super::chat::Hub, &'a mut agy::Presence)>,
}

impl<'a> Collector<'a> {
    pub(super) fn configured(paths: &'a Paths, values: &crate::domain::settings::Values) -> Self {
        let socket = sidebar::socket_path(paths, values);
        let questions = questions::remote::Context::configured(paths, values, &socket);
        Self {
            paths,
            socket,
            questions,
            chat: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn new(paths: &'a Paths, socket: PathBuf) -> Self {
        Self {
            paths,
            socket,
            questions: questions::remote::Context::default(),
            chat: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn collect(&mut self, now_utc: u64) -> Result<AgentsSnapshot, String> {
        self.collect_with_raw(now_utc, &mut PaneChecks::default())
            .map(|(snap, _)| snap)
    }

    pub(super) fn collect_with_raw(
        &mut self,
        now_utc: u64,
        pane_checks: &mut PaneChecks,
    ) -> Result<(AgentsSnapshot, Live), String> {
        let session = Session::read_only(self.paths, self.socket.clone());
        let (mut data, groups, degraded) = session.load_read_only().map_err(|e| e.to_string())?;
        if needs_session_enrichment(&data.agents) {
            enrich_sessions(&session, &mut data.agents);
        }
        let mut live = Live::poll(self.paths, &mut data.agents, &self.questions, pane_checks)?;

        let models = read_models(self.paths, &data.agents);
        let signals_dir = self.paths.claude.root().join("coordinator/worker-signals");
        let asking = signals::asking(&signals_dir);
        let (snap, names) = project(&data, &groups, &models, &asking, now_utc, degraded);
        live.resolve(names);
        if let Some((hub, presence)) = &mut self.chat {
            presence.enrich(
                &mut data.agents,
                self.paths.claude.home(),
                &session,
                &hub.priority(),
            );
            hub.update(self.paths, &data, &snap);
        }
        Ok((snap, live))
    }
}

fn missing_session(agent: &Value) -> bool {
    text(&agent["agent_session"], "value").is_empty()
}

fn needs_session_enrichment(agents: &[Value]) -> bool {
    agents.iter().take(MAX_AGENTS).any(|agent| {
        matches!(text(agent, "agent"), "claude" | "codex" | "gemini" | "agy")
            && missing_session(agent)
    })
}

fn enrich_sessions(session: &Session, agents: &mut [Value]) {
    let Ok(rows) = session.agent_list() else {
        return;
    };
    let by_pane: HashMap<&str, &Value> = rows
        .iter()
        .filter_map(|row| {
            let pane = text(row, "pane_id");
            (!pane.is_empty()).then_some((pane, row))
        })
        .collect();
    for agent in agents.iter_mut().take(MAX_AGENTS) {
        let Some(extra) = by_pane.get(text(agent, "pane_id")) else {
            continue;
        };
        if missing_session(agent) && !missing_session(extra) {
            agent["agent_session"] = extra["agent_session"].clone();
        }
        copy_text_if_missing(agent, extra, "cwd");
        copy_text_if_missing(agent, extra, "foreground_cwd");
    }
}

fn copy_text_if_missing(dst: &mut Value, src: &Value, key: &str) {
    if text(dst, key).is_empty() && !text(src, key).is_empty() {
        dst[key] = src[key].clone();
    }
}

fn read_models(paths: &Paths, agents: &[Value]) -> HashMap<String, String> {
    // Cutoff for starting new model reads after sensor setup; active reads finish.
    let sensors = Sensors::new(paths);
    let gemini_dir = paths
        .claude
        .home()
        .join(".gemini/antigravity-cli/conversations");
    let until = Instant::now() + MODEL_BUDGET;
    let expired = || Instant::now() >= until;
    let mut claimed = claimed_gemini(agents);
    let mut folders = HashSet::new();
    let mut models = HashMap::new();
    for agent in agents.iter().take(MAX_AGENTS) {
        if expired() {
            break;
        }
        let pane = text(agent, "pane_id");
        if pane.is_empty() {
            continue;
        }
        let found = live_model(
            agent,
            &sensors,
            &gemini_dir,
            &mut claimed,
            &mut folders,
            &expired,
        );
        if let Some(model) = found {
            models.insert(pane.to_owned(), model);
        }
    }
    models
}

fn claimed_gemini(agents: &[Value]) -> HashSet<String> {
    agents
        .iter()
        .take(MAX_AGENTS)
        .filter(|a| matches!(text(a, "agent"), "gemini" | "agy"))
        .filter_map(|a| {
            let sid = text(&a["agent_session"], "value");
            (!sid.is_empty()).then(|| sid.to_owned())
        })
        .collect()
}

fn live_model(
    agent: &Value,
    sensors: &Sensors,
    gemini_dir: &Path,
    claimed: &mut HashSet<String>,
    folders: &mut HashSet<String>,
    expired: &dyn Fn() -> bool,
) -> Option<String> {
    let pane = text(agent, "pane_id");
    let sid = text(&agent["agent_session"], "value");
    match text(agent, "agent") {
        "claude" => sensors.claude_model(pane, sid),
        "codex" => sensors.codex_model(sid),
        "gemini" | "agy" if !sid.is_empty() => gemini_sensor::read(gemini_dir, sid)?.0,
        "gemini" | "agy" => gemini_sensor::folder(gemini_dir, agent, claimed, folders, expired)?.0,
        _ => None,
    }
}

#[cfg(test)]
mod tests;
