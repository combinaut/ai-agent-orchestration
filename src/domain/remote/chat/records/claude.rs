use super::{
    Agent,
    ChatKind::{self, Event, Owner},
    Record, Unknown, Value,
};
use crate::domain::remote::chat::{
    opaque,
    sent::{Delivery, FILES},
};
use serde::Deserialize;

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
            self.claude_content(Unknown, &source["prompt"], origin, None);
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
        let delivery = (kind == Unknown)
            .then(|| Delivery::deserialize(&row["toolUseResult"]).ok())
            .flatten();
        self.claude_content(kind, &row["message"]["content"], origin, delivery);
    }

    fn files(&mut self, delivery: Delivery, id: &Value) -> bool {
        let mut files = Vec::new();
        for attachment in delivery.attachments {
            if let Some(card) = attachment.card(&self.home) {
                files.push(card);
                self.sent.push(attachment);
            }
            if files.len() > FILES {
                break;
            }
        }
        if files.is_empty() {
            return false;
        }
        let more = files.len() > FILES;
        files.truncate(FILES);
        self.push(
            ChatKind::Files,
            delivery.caption.as_deref().unwrap_or_default(),
            id,
        );
        if let Some(row) = self.items.last_mut() {
            row.files = Some(files);
        }
        if more {
            self.gap("More files on the Mac");
        }
        true
    }

    fn claude_content(
        &mut self,
        kind: ChatKind,
        content: &Value,
        origin: &Value,
        delivery: Option<Delivery>,
    ) {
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
            self.claude_blocks(kind, blocks, delivery);
            self.truncation(blocks);
        }
        if matches!(kind, Owner | Unknown) && self.items.len() == 1 && self.items[0].kind != Event {
            self.delivery = text.map(opaque);
        }
    }
    fn claude_blocks(&mut self, kind: ChatKind, blocks: &[Value], mut delivery: Option<Delivery>) {
        for block in blocks.iter().take(64) {
            if block["type"] == "tool_result"
                && block["is_error"] != true
                && let Some(files) = delivery.take()
                && self.files(files, &block["tool_use_id"])
            {
                continue;
            }
            self.block(kind, block);
        }
    }
}
