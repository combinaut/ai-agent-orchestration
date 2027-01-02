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
                    self.agy_tool(call);
                }
                self.truncation(calls);
            }
            Some("GENERIC") if row["source"] == "MODEL" => self.output(content, &Value::Null),
            Some("TOOL_RESULT") => self.output(content, &row["tool_call_id"]),
            _ => (),
        }
    }

    fn agy_tool(&mut self, call: &Value) {
        let args = &call["args"];
        let name = &call["name"];
        let id = &call["id"];
        if name == "run_command"
            && let Some(command) = args["CommandLine"].as_str()
        {
            return self.push(super::Command, command, id);
        }
        if let (Some(name), Some(path)) = (name.as_str(), args["Path"].as_str()) {
            return self.push(super::Command, &format!("{name} {path}"), id);
        }
        self.tool(name, args, id);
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

#[test]
fn agy_tool_steps_keep_command_path_and_model_output() {
    use super::ChatKind::{Command, Output};
    use serde_json::json;
    let mut row = Record::new(0);
    row.agy(&json!({"type":"PLANNER_RESPONSE","tool_calls":[
        {"name":"run_command","args":{"CommandLine":"pwd"}},
        {"name":"read_file","args":{"Path":"notes.md"}}
    ]}));
    row.agy(&json!({"type":"GENERIC","source":"MODEL","content":"folder"}));
    row.agy(&json!({"type":"GENERIC","source":"SYSTEM","content":"private"}));
    let items = row
        .items
        .iter()
        .map(|i| (i.kind, i.text.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        items,
        [
            (Command, "pwd"),
            (Command, "read_file notes.md"),
            (Output, "folder")
        ]
    );
}
