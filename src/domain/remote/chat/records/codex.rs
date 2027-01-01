use super::{Agent, Record, Unknown, Value};

impl Record {
    pub(crate) fn codex(&mut self, row: &Value) {
        if row["type"] == "compacted" {
            return self.gap("History compacted");
        }
        if row["type"] != "response_item" {
            return;
        }
        let p = &row["payload"];
        let id = &p["call_id"];
        match p["type"].as_str() {
            Some("message") => self.codex_message(p),
            Some("function_call") => {
                let input = p["arguments"]
                    .as_str()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                self.tool(&p["name"], &input, id);
            }
            Some("custom_tool_call") => self.tool(&p["name"], &p["input"], id),
            Some("function_call_output" | "custom_tool_call_output") => {
                self.output(&p["output"], id);
            }
            _ => (),
        }
    }

    fn codex_message(&mut self, p: &Value) {
        let kind = match p["role"].as_str() {
            Some("user") => Unknown,
            Some("assistant") => Agent,
            _ => return,
        };
        let Some(blocks) = p["content"].as_array() else {
            return;
        };
        let metadata = &p["internal_chat_message_metadata_passthrough"]["content_item_metadata"];
        for (index, block) in blocks.iter().take(64).enumerate() {
            let kind = if kind == Unknown && metadata[index]["provenance"]["type"] == "user" {
                super::ChatKind::Owner
            } else {
                kind
            };
            if super::picture(block) {
                self.message(kind, "Picture");
            } else if let Some(s) = block["text"].as_str() {
                self.message(kind, s);
            }
        }
        self.truncation(blocks);
    }
}
