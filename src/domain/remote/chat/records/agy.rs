use super::{Agent, Record, Unknown, Value};

impl Record {
    pub(crate) fn agy(&mut self, row: &Value) {
        let content = &row["content"];
        match row["type"].as_str() {
            Some("USER_INPUT") => self.request(content, &row["source"]),
            Some("PLANNER_RESPONSE") => {
                self.planner(content);
                let Some(calls) = row["tool_calls"].as_array() else {
                    return;
                };
                for call in calls.iter().take(64) {
                    self.tool(&call["name"], &call["args"], &call["id"]);
                }
                self.truncation(calls);
            }
            Some("TOOL_RESULT") => self.output(content, &row["tool_call_id"]),
            _ => (),
        }
    }

    fn planner(&mut self, content: &Value) {
        if let Some(text) = content.as_str() {
            return self.message(Agent, text);
        }
        let Some(blocks) = content.as_array() else {
            return;
        };
        for b in blocks.iter().take(64) {
            if b["type"] == "text"
                && let Some(text) = b["text"].as_str()
            {
                self.message(Agent, text);
            }
        }
        self.truncation(blocks);
    }

    fn request(&mut self, content: &Value, source: &Value) {
        let kind = if source == "USER_EXPLICIT" {
            super::ChatKind::Owner
        } else {
            Unknown
        };
        let Some(text) = content.as_str() else { return };
        if let Some(request) = text.strip_prefix("<USER_REQUEST>") {
            if let Some((words, _)) = request.rsplit_once("</USER_REQUEST>") {
                self.message(kind, words.trim());
            }
            return;
        }
        self.message(kind, text);
    }
}
