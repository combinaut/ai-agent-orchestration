mod agy;
mod codex;
use super::{
    ChatItem,
    ChatKind::{self, Agent, Command, Diff, Gap, Output, Question, Unknown},
    clean::clean,
};
use crate::domain::remote::todo::stable_id;
use serde_json::Value;

pub(crate) struct Record {
    pub offset: u64,
    pub items: Vec<ChatItem>,
}

impl Record {
    pub(crate) fn new(offset: u64) -> Self {
        Self {
            offset,
            items: vec![],
        }
    }

    pub(crate) fn gap(&mut self, text: &str) {
        self.push(Gap, text, &Value::Null);
    }

    fn push(&mut self, kind: ChatKind, text: &str, call: &Value) {
        if text.is_empty() {
            return;
        }
        let id = format!("{}-{}", self.offset, self.items.len());
        let call = call.as_str().map(|s| stable_id("call", s));
        self.items.push(ChatItem {
            id,
            kind,
            text: clean(text),
            call,
        });
    }

    pub(crate) fn claude(&mut self, row: &Value, sid: &str) {
        if row["sessionId"] != sid || row["isSidechain"] == true || row["isMeta"] == true {
            return;
        }
        let kind = match row["type"].as_str() {
            Some("assistant") => Agent,
            Some("user") => Unknown,
            Some("system") if row["subtype"] == "compact_boundary" => {
                return self.gap("History compacted");
            }
            _ => return,
        };
        let content = &row["message"]["content"];
        if let Some(text) = content.as_str() {
            self.message(kind, text);
        } else if let Some(blocks) = content.as_array() {
            for block in blocks.iter().take(64) {
                self.block(kind, block);
            }
            if blocks.len() > 64 {
                self.gap("More blocks unavailable");
            }
        }
    }

    fn message(&mut self, kind: ChatKind, text: &str) {
        let trimmed = text.trim_start();
        if kind == Unknown
            && ([
                "<environment_context>",
                "<system-reminder>",
                "<developer_instructions>",
                "<permissions instructions>",
                "<turn_aborted>",
                "<local-command-caveat>",
            ]
            .iter()
            .any(|tag| trimmed.starts_with(tag))
                || trimmed.starts_with("# AGENTS.md instructions for "))
        {
            return;
        }
        let kind = if kind == Agent && text.trim_end().ends_with('?') {
            Question
        } else {
            kind
        };
        self.push(kind, text, &Value::Null);
    }

    fn block(&mut self, kind: ChatKind, b: &Value) {
        match b["type"].as_str() {
            Some("text") => self.message(kind, b["text"].as_str().unwrap_or_default()),
            Some("tool_use") => self.tool(&b["name"], &b["input"], &b["id"]),
            Some("tool_result") => self.output(&b["content"], &b["tool_use_id"]),
            Some("thinking" | "redacted_thinking") => (),
            _ => self.gap("Step details unavailable"),
        }
    }

    fn output(&mut self, value: &Value, id: &Value) {
        if let Some(s) = value.as_str() {
            return self.output_text(s, id);
        }
        let Some(blocks) = value.as_array() else {
            return self.gap("Output unavailable");
        };
        for block in blocks.iter().take(64) {
            if let Some(s) = block["text"].as_str() {
                self.output_text(s, id);
            } else {
                self.gap("Output unavailable");
            }
        }
    }

    fn output_text(&mut self, text: &str, id: &Value) {
        if text.contains("<persisted-output>") {
            return self.gap("Output saved on Mac");
        }
        self.push(Output, text, id);
    }

    fn tool(&mut self, name: &Value, input: &Value, id: &Value) {
        let name = name.as_str().unwrap_or("Work step");
        let command = input["command"].as_str().or(input["cmd"].as_str());
        if let Some(s) = command {
            return self.push(Command, s, id);
        }
        if let Some(s) = input["questions"][0]["question"].as_str() {
            return self.push(Question, s, id);
        }
        if let Some(s) = input.as_str().filter(|_| name == "apply_patch") {
            return self.push(Diff, s, id);
        }
        if let Some(new) = input["new_string"].as_str() {
            let old = input["old_string"].as_str().unwrap_or_default();
            let diff = format!(
                "-{}\n+{}",
                old.replace('\n', "\n-"),
                new.replace('\n', "\n+")
            );
            return self.push(Diff, &diff, id);
        }
        let file = input["file_path"].as_str().unwrap_or_default();
        self.push(Command, format!("{name} {file}").trim(), id);
    }
}
