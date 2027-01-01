use super::{
    Agent, Attachment, ChatItem,
    ChatKind::{self, Event, Owner},
    Record, Unknown, Value,
};
use crate::domain::remote::chat::opaque;
use regex::Regex;
use std::{collections::VecDeque, sync::LazyLock};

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
            self.claude_blocks(kind, blocks);
        }
        if matches!(kind, Owner | Unknown)
            && self.items.len() == 1
            && self.items[0].kind != Event
            && self.items[0].attachment.is_none()
        {
            self.delivery = text.map(opaque);
        }
    }

    fn claude_blocks(&mut self, kind: ChatKind, blocks: &[Value]) {
        for block in blocks.iter().take(64) {
            self.block(kind, block);
        }
        self.truncation(blocks);
        if matches!(kind, Owner | Unknown) {
            self.place_pictures(kind);
        }
    }

    fn place_pictures(&mut self, kind: ChatKind) {
        static MARKER: LazyLock<Option<Regex>> =
            LazyLock::new(|| Regex::new(r"\[Image #[1-9][0-9]*\]").ok());
        let Some(marker) = MARKER.as_ref() else {
            return;
        };
        let mut pictures: VecDeque<_> = self
            .items
            .iter()
            .filter(|i| i.is_picture(kind))
            .cloned()
            .collect();
        let matches = self
            .items
            .iter()
            .filter(|i| i.is_words(kind))
            .flat_map(|i| marker.find_iter(&i.text))
            .take(pictures.len())
            .count();
        if matches == 0 {
            return;
        }
        pictures.truncate(matches);
        self.move_pictures(kind, marker, pictures);
    }

    fn move_pictures(&mut self, kind: ChatKind, marker: &Regex, mut pictures: VecDeque<ChatItem>) {
        let mut skip = pictures.len();
        for item in std::mem::take(&mut self.items) {
            if item.is_picture(kind) && skip > 0 {
                skip -= 1;
            } else if item.is_words(kind) && !pictures.is_empty() {
                self.split_words(&item, marker, &mut pictures);
            } else {
                self.items.push(item);
            }
        }
        for (index, item) in self.items.iter_mut().enumerate() {
            item.id = format!("{}-{index}", self.offset);
        }
    }

    fn split_words(&mut self, item: &ChatItem, marker: &Regex, pictures: &mut VecDeque<ChatItem>) {
        let mut start = 0;
        for hit in marker.find_iter(&item.text) {
            let Some(photo) = pictures.pop_front() else {
                break;
            };
            self.words(item.kind, &item.text[start..hit.start()]);
            self.items.push(photo);
            start = hit.end();
        }
        self.words(item.kind, &item.text[start..]);
    }

    fn words(&mut self, kind: ChatKind, text: &str) {
        if !text.trim().is_empty() {
            self.items.push(ChatItem {
                id: String::new(),
                kind,
                text: text.to_owned(),
                attachment: None,
                call: None,
            });
        }
    }
}

impl ChatItem {
    fn is_picture(&self, kind: ChatKind) -> bool {
        self.kind == kind && self.attachment == Some(Attachment::Picture)
    }

    fn is_words(&self, kind: ChatKind) -> bool {
        self.kind == kind && self.attachment.is_none()
    }
}
