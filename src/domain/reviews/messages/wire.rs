use serde::{Deserialize, de::IgnoredAny};

use super::{Answer, Error, Result};

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Arguments {
    Parsed(Answer),
    Other(IgnoredAny),
}

#[derive(Deserialize)]
pub(super) struct Block {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    text: String,
    name: Option<String>,
    input: Option<Arguments>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Content {
    Text(String),
    Blocks(Vec<Block>),
}

impl Content {
    pub(super) fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Blocks(blocks) => blocks.iter().map(|b| b.text.as_str()).collect(),
        }
    }
}

#[derive(Deserialize)]
struct Metadata {
    #[serde(default)]
    content_item_kinds: Vec<String>,
}
#[derive(Deserialize)]
pub(super) struct Message {
    pub(super) role: Option<String>,
    pub(super) phase: Option<String>,
    pub(super) content: Option<Content>,
    #[serde(rename = "internal_chat_message_metadata_passthrough")]
    metadata: Option<Metadata>,
}
impl Message {
    pub(super) fn setup(&self) -> bool {
        let Some(meta) = &self.metadata else {
            return false;
        };
        !meta.content_item_kinds.is_empty()
            && meta.content_item_kinds.iter().all(|kind| {
                matches!(
                    kind.as_str(),
                    "agents_md.instructions" | "environments.environment_context"
                )
            })
    }
    pub(super) fn text(&self) -> String {
        self.content
            .as_ref()
            .map_or_else(String::new, Content::text)
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Payload {
    Message(Message),
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
pub(super) struct Call {
    name: Option<String>,
    args: Option<Arguments>,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
pub(super) enum Row {
    #[serde(rename = "user", alias = "assistant")]
    Claude {
        #[serde(rename = "sessionId")]
        session: Option<String>,
        message: Message,
    },
    #[serde(rename = "response_item")]
    Codex { payload: Payload },
    #[serde(rename = "USER_INPUT")]
    Input { content: String },
    #[serde(rename = "SYSTEM_MESSAGE")]
    System {
        source: Option<String>,
        content: String,
    },
    #[serde(rename = "PLANNER_RESPONSE")]
    Planner {
        content: Option<Content>,
        tool_calls: Option<Vec<Call>>,
    },
    #[serde(other)]
    Other,
}

pub(super) fn row(line: &str) -> Result<Row> {
    serde_json::from_str(line).map_err(|_| Error::Row)
}

impl Call {
    pub(super) fn finish(self) -> Option<Arguments> {
        if self.name.as_deref() == Some("finish") {
            self.args
        } else {
            None
        }
    }
}

impl Block {
    pub(super) fn structured(self) -> Option<Arguments> {
        if self.kind.as_deref() == Some("tool_use")
            && self.name.as_deref() == Some("StructuredOutput")
        {
            return Some(self.input.unwrap_or(Arguments::Other(IgnoredAny)));
        }
        None
    }
}
