use super::{
    Agent,
    ChatKind::{self, Event, Owner},
    Record, Unknown, Value,
};
use crate::domain::remote::chat::opaque;

impl Record {
    pub(crate) fn claude(&mut self, row: &Value, sid: &str) {
        if row["sessionId"] != sid || row["isSidechain"] == true {
            return;
        }
        let attachment = &row["attachment"];
        self.queued = row["type"] == "attachment" && attachment["type"] == "queued_command";
        let source = if self.queued { attachment } else { row };
        let origin = &source["origin"];
        if (row["isMeta"] == true || source["isMeta"] == true)
            && !matches!(origin["kind"].as_str(), Some("peer" | "human"))
        {
            return;
        }
        if self.queued {
            self.claude_content(Unknown, &source["prompt"], origin);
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
        self.claude_content(kind, &row["message"]["content"], origin);
    }

    fn claude_content(&mut self, kind: ChatKind, content: &Value, origin: &Value) {
        let blocks = content.as_array().map_or(&[][..], Vec::as_slice);
        let text = content
            .as_str()
            .or_else(|| blocks.first()?.get("text")?.as_str());
        if kind == Unknown
            && matches!(origin["kind"].as_str(), Some("peer" | "task-notification"))
            && self.event(origin, text.unwrap_or_default())
        {
            return;
        }
        let kind = if kind == Unknown && origin["kind"] == "human" {
            Owner
        } else {
            kind
        };
        if let Some(words) = content.as_str() {
            self.message(kind, words);
        } else {
            for block in blocks.iter().take(64) {
                self.block(kind, block);
            }
            self.truncation(blocks);
        }
        if matches!(kind, Owner | Unknown) && self.items.len() == 1 && self.items[0].kind != Event {
            self.delivery = text.map(opaque);
        }
    }
}
