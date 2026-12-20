use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::record::{Decision, Identity, Script};
use super::{Candidate, Coverage, Error, Record, Result, Source, agy};

#[derive(Clone, Copy)]
pub(super) enum Role {
    Validator,
    Sweep,
}
impl Role {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Validator => "validator",
            Self::Sweep => "sweep agent",
        }
    }
}

pub(super) enum Evidence {
    Manual,
    Verdicts(HashSet<String>),
    Sweep(usize, Vec<Identity>),
}
pub(super) struct Agent<'a> {
    pub record: &'a Record,
    pub session: &'a str,
    pub id: &'a str,
    pub role: Role,
}

fn content(value: &Value) -> String {
    if let Some(s) = value.as_str() {
        return s.into();
    }
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .collect()
}

fn row(line: &str) -> Result<Value> {
    let row: Value = serde_json::from_str(line)?;
    if !row.is_object() {
        return Err("transcript row is not a JSON object".into());
    }
    Ok(row)
}

impl Agent<'_> {
    pub(super) fn read(&self, candidate: Candidate, seen: &Coverage) -> Result<Evidence> {
        let text = candidate.text?;
        let Some(script) = &self.record.script else {
            return self.manual(candidate.source, &text);
        };
        let mut exchange = Exchange::default();
        for line in text.lines().filter(|s| !s.trim().is_empty()) {
            let item = row(line)?;
            match candidate.source {
                Source::Claude if matches!(item["type"].as_str(), Some("assistant" | "user")) => {
                    if item["sessionId"] != self.id {
                        return Err("transcript session id does not match agent id".into());
                    }
                    exchange.message(&item["message"], true);
                }
                Source::Codex
                    if item["type"] == "response_item" && item["payload"]["type"] == "message" =>
                {
                    exchange.message(&item["payload"], false);
                }
                Source::Agy => exchange.agy(&item),
                _ => {}
            }
        }
        let brief = exchange.brief.as_deref().unwrap_or_default();
        let index = self.binding(script, brief, seen)?;
        let answer = exchange.answer()?;
        if let Some(job) = index {
            let keys: Vec<Identity> = serde_json::from_value(answer["findings"].clone())
                .map_err(|_| "missing or malformed sweep findings")?;
            if !keys.is_empty() && self.record.findings == 0 {
                return Err("sweep has findings but record claims none".into());
            }
            Ok(Evidence::Sweep(job, keys))
        } else {
            verdicts(script, brief, &answer, seen)
        }
    }

    fn manual(&self, source: Source, text: &str) -> Result<Evidence> {
        let sha = self.record.head.as_str();
        let marker = |s: &str| s.contains("finalize-sweep validator") && s.contains(sha);
        let bound = |s: &str| {
            marker(s)
                && s.split('\n')
                    .any(|line| line == format!("session: {}", self.session))
        };
        let valid = match source {
            Source::Conversation => bound(text),
            Source::Codex => self
                .id
                .starts_with(&format!("/root/finalize_sweep_validator_{}", &sha[..12])),
            Source::Claude => {
                let mut first = String::new();
                for line in text.lines() {
                    let item = row(line)?;
                    if item["type"] == "user" {
                        first = content(&item["message"]["content"]);
                        break;
                    }
                }
                marker(&first)
            }
            Source::Agy => {
                let mut first = None;
                for line in text.lines().filter(|s| !s.trim().is_empty()) {
                    let item = row(line)?;
                    if matches!(item["type"].as_str(), Some("USER_INPUT" | "SYSTEM_MESSAGE")) {
                        first.get_or_insert(item);
                    }
                }
                let item = first.ok_or("missing agy brief")?;
                let body = item["content"].as_str().unwrap_or_default();
                if item["type"] == "USER_INPUT" {
                    bound(agy::request(body))
                } else {
                    item["source"] == "SYSTEM"
                        && agy::message(body, self.session).is_some_and(marker)
                }
            }
        };
        if valid {
            Ok(Evidence::Manual)
        } else {
            Err(Error::Invalid(format!(
                "brief must include finalize-sweep validator and name {sha} for session {}",
                self.session
            )))
        }
    }

    fn binding(&self, script: &Script, brief: &str, seen: &Coverage) -> Result<Option<usize>> {
        let mut lines = brief.lines().skip(1);
        let head = self.record.head.as_str();
        let marker = format!("finalize-sweep {} {head}", self.role.name());
        if lines.next() != Some(marker.as_str()) {
            return Err("wrong initial user message marker or head".into());
        }
        let raw = lines
            .next()
            .and_then(|s| s.strip_prefix("Sweep binding: "))
            .ok_or("missing sweep binding")?;
        let mut binding: Value = serde_json::from_str(raw)?;
        let job = if matches!(self.role, Role::Sweep) {
            let obj = binding.as_object_mut().ok_or("invalid binding")?;
            let count = obj.remove("sweep_agents").ok_or("missing job count")?;
            let index = serde_json::from_value::<usize>(
                obj.remove("sweep_index").ok_or("missing job index")?,
            )?;
            if count != script.agents.len()
                || index >= script.agents.len()
                || seen.jobs.contains(&index)
            {
                return Err("invalid or repeated sweep job index or count".into());
            }
            Some(index)
        } else {
            None
        };
        if binding
            != json!({"worker_session":self.session,"head":head,"nonce":script.nonce,"base":self.record.base.as_str(),"pr":script.pr})
        {
            return Err(
                "initial user message must bind head, base, PR, worker session and run nonce"
                    .into(),
            );
        }
        Ok(job)
    }
}

fn verdicts(script: &Script, brief: &str, answer: &Value, seen: &Coverage) -> Result<Evidence> {
    let payload = brief
        .rsplit("\n--- Findings ---\n")
        .next()
        .unwrap_or_default();
    let descriptions: Vec<Value> = serde_json::from_str(payload)?;
    let mut pending = HashMap::new();
    for finding in &descriptions {
        let id = finding["id"].as_str().ok_or("missing finding id")?;
        if pending.insert(id, finding).is_some() {
            return Err("initial user message repeats a finding id".into());
        }
    }
    let given = answer["verdicts"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or("transcript has no validator verdicts")?;
    let mut ids = HashSet::new();
    for entry in given {
        let id = entry["id"].as_str().ok_or("missing verdict id")?;
        let (identity, decision) = script.entries.get(id).ok_or("unknown verdict id")?;
        let described = pending
            .remove(id)
            .ok_or("duplicate or unassigned verdict id")?;
        if seen.validated.contains(id) {
            return Err("another validator covered this finding".into());
        }
        if &serde_json::from_value::<Identity>(described.clone())? != identity {
            return Err("record differs from initial validator brief".into());
        }
        if &serde_json::from_value::<Decision>(entry.clone())? != decision {
            return Err("record verdict, class or reason differs from transcript".into());
        }
        ids.insert(id.into());
    }
    if !pending.is_empty() {
        return Err("verdicts do not cover initial findings".into());
    }
    Ok(Evidence::Verdicts(ids))
}

#[derive(Default)]
struct Exchange {
    brief: Option<String>,
    structured: Option<Value>,
    last: String,
}

impl Exchange {
    fn message(&mut self, message: &Value, claude: bool) {
        let blocks = &message["content"];
        if message["role"] == "user" && self.brief.is_none() {
            let kinds =
                &message["internal_chat_message_metadata_passthrough"]["content_item_kinds"];
            if kinds.as_array().is_some_and(|a| {
                !a.is_empty()
                    && a.iter().all(|v| {
                        matches!(
                            v.as_str(),
                            Some("agents_md.instructions" | "environments.environment_context")
                        )
                    })
            }) {
                return;
            }
            self.brief = Some(content(blocks));
        }
        if message["role"] == "assistant" {
            if message["phase"].is_null() || message["phase"] == "final_answer" {
                self.last = content(blocks);
            }
            if claude {
                for block in blocks.as_array().into_iter().flatten() {
                    if block["type"] == "tool_use" && block["name"] == "StructuredOutput" {
                        self.structured = Some(block["input"].clone());
                    }
                }
            }
        }
    }

    fn agy(&mut self, item: &Value) {
        let text = item["content"].as_str().unwrap_or_default();
        match item["type"].as_str() {
            Some("USER_INPUT") => {
                self.brief.get_or_insert_with(|| agy::request(text).into());
            }
            Some("SYSTEM_MESSAGE") => {
                self.brief.get_or_insert_with(|| text.into());
            }
            Some("PLANNER_RESPONSE") => {
                self.last = content(&item["content"]);
                for call in item["tool_calls"].as_array().into_iter().flatten() {
                    if call["name"] == "finish" && call["args"].is_object() {
                        self.structured = Some(call["args"].clone());
                    }
                }
            }
            _ => {}
        }
    }

    fn answer(&self) -> Result<Value> {
        if let Some(answer) = &self.structured {
            return Ok(answer.clone());
        }
        serde_json::from_str(&self.last)
            .map_err(|e| Error::Invalid(format!("transcript cannot read: {e}")))
    }
}
