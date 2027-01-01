mod agy;
mod claude;
mod codex;
mod events;
#[cfg(test)]
mod tests;
use super::{
    Attachment, ChatItem,
    ChatKind::{self, Agent, Command, Diff, Gap, Output, Question, Unknown},
    clean::clean,
};
use crate::domain::remote::todo::stable_id;
use serde_json::Value;

pub(crate) struct Record {
    pub(crate) home: std::sync::Arc<str>,
    pub offset: u64,
    pub items: Vec<ChatItem>,
    pub(crate) queued: bool,
    pub(crate) delivery: Option<u64>,
}

impl Record {
    pub(crate) fn new(offset: u64) -> Self {
        Self {
            home: std::sync::Arc::default(),
            offset,
            items: vec![],
            queued: false,
            delivery: None,
        }
    }

    pub(crate) fn gap(&mut self, text: &str) {
        self.push(Gap, text, &Value::Null);
    }

    fn push(&mut self, kind: ChatKind, text: &str, call: &Value) {
        if text.is_empty() {
            return;
        }
        self.part(kind, text, call, None);
    }

    fn part(&mut self, kind: ChatKind, text: &str, call: &Value, attachment: Option<Attachment>) {
        let id = format!("{}-{}", self.offset, self.items.len());
        let call = call.as_str().map(|s| stable_id("call", s));
        self.items.push(ChatItem {
            id,
            kind,
            text: if attachment == Some(Attachment::File) {
                file_label(text, &self.home)
            } else {
                clean(text, &self.home)
            },
            call,
            attachment,
        });
    }

    fn message(&mut self, kind: ChatKind, text: &str) {
        if kind == Unknown && self.event(&Value::Null, text) {
            return;
        }
        if kind == ChatKind::Owner {
            self.push(kind, &events::pasted_words(text), &Value::Null);
            return;
        }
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
        if kind == Unknown {
            return self.push(kind, events::artifact_body(text), &Value::Null);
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
            _ if self.attach(kind, b, &Value::Null) => (),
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
            if self.attach(Output, block, id) {
                continue;
            }
            if let Some(s) = block["text"].as_str() {
                self.output_text(s, id);
            } else {
                self.gap("Output unavailable");
            }
        }
        self.truncation(blocks);
    }

    fn truncation(&mut self, blocks: &[Value]) {
        if blocks.len() > 64 {
            self.gap("More blocks unavailable");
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

    fn attach(&mut self, kind: ChatKind, block: &Value, call: &Value) -> bool {
        let (attachment, text) = match block["type"].as_str() {
            Some("image" | "input_image" | "output_image" | "image_url") => {
                (Attachment::Picture, "Picture")
            }
            Some("document" | "file" | "input_file" | "output_file") => {
                (Attachment::File, file_name(block))
            }
            _ => return false,
        };
        self.part(kind, text, call, Some(attachment));
        true
    }
}

fn file_name(block: &Value) -> &str {
    [block, &block["file"], &block["source"]]
        .into_iter()
        .find_map(|value| {
            ["filename", "name", "title"]
                .into_iter()
                .find_map(|key| value[key].as_str())
        })
        .unwrap_or_default()
}

fn file_label(text: &str, home: &str) -> String {
    let name = clean(text, home);
    let leaf = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let start = leaf.char_indices().rev().nth(119).map_or(0, |(i, _)| i);
    leaf[start..].to_owned()
}
