use super::record::{Decision, Identity};
use super::{Error, Result, Source, agy};
use serde::{Deserialize, de::IgnoredAny};

#[derive(Deserialize)]
pub(super) struct VerdictRow {
    pub id: String,
    #[serde(flatten)]
    pub decision: Decision,
}

#[derive(Deserialize)]
pub(super) struct Answer {
    pub verdicts: Option<Vec<VerdictRow>>,
    pub findings: Option<Vec<Identity>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Arguments {
    Parsed(Answer),
    Other(IgnoredAny),
}

#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    text: String,
    name: Option<String>,
    input: Option<Arguments>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Blocks(Vec<Block>),
}

impl Content {
    fn text(&self) -> String {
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
struct Message {
    role: Option<String>,
    phase: Option<String>,
    content: Option<Content>,
    #[serde(rename = "internal_chat_message_metadata_passthrough")]
    metadata: Option<Metadata>,
}
impl Message {
    fn setup(&self) -> bool {
        self.metadata.as_ref().is_some_and(|m| {
            !m.content_item_kinds.is_empty()
                && m.content_item_kinds.iter().all(|kind| {
                    matches!(
                        kind.as_str(),
                        "agents_md.instructions" | "environments.environment_context"
                    )
                })
        })
    }
    fn text(&self) -> String {
        self.content
            .as_ref()
            .map_or_else(String::new, Content::text)
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Payload {
    Message(Message),
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Call {
    name: Option<String>,
    args: Option<Arguments>,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum Row {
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

fn row(line: &str) -> Result<Row> {
    serde_json::from_str(line).map_err(|_| Error::Row)
}

#[derive(Deserialize)]
struct ManualRow {
    #[serde(rename = "type")]
    kind: Option<String>,
    message: Option<Message>,
}

pub(super) fn claude_brief(text: &str) -> Result<String> {
    for line in text.lines() {
        let item: ManualRow = serde_json::from_str(line).map_err(|_| Error::Row)?;
        if item.kind.as_deref() == Some("user") {
            return item.message.map(|m| m.text()).ok_or(Error::Brief);
        }
    }
    Err(Error::Brief)
}

pub(super) fn brain_brief(
    text: &str,
    session: &str,
    marker: impl Fn(&str) -> bool,
    bound: impl Fn(&str) -> bool,
) -> Result<bool> {
    let mut first = None;
    for line in text.lines().filter(|s| !s.trim().is_empty()) {
        let item = row(line)?;
        if matches!(item, Row::Input { .. } | Row::System { .. }) {
            first.get_or_insert(item);
        }
    }
    Ok(match first {
        Some(Row::Input { content }) => bound(agy::request(&content)),
        Some(Row::System { source, content }) => {
            source.as_deref() == Some("SYSTEM")
                && agy::message(&content, session).is_some_and(marker)
        }
        _ => false,
    })
}

#[derive(Default)]
pub(super) struct Exchange {
    pub brief: Option<String>,
    structured: Option<Arguments>,
    last: String,
}

impl Exchange {
    pub(super) fn parse(source: Source, text: &str, id: &str) -> Result<Self> {
        let mut exchange = Self::default();
        for line in text.lines().filter(|s| !s.trim().is_empty()) {
            match (source, row(line)?) {
                (Source::Claude, Row::Claude { session, message }) => {
                    if session.as_deref() != Some(id) {
                        return Err(Error::WrongSession);
                    }
                    exchange.message(message, true);
                }
                (
                    Source::Codex,
                    Row::Codex {
                        payload: Payload::Message(message),
                    },
                ) => exchange.message(message, false),
                (Source::Agy, Row::Input { content }) => {
                    exchange
                        .brief
                        .get_or_insert_with(|| agy::request(&content).into());
                }
                (Source::Agy, Row::System { content, .. }) => {
                    exchange.brief.get_or_insert(content);
                }
                (
                    Source::Agy,
                    Row::Planner {
                        content,
                        tool_calls,
                    },
                ) => {
                    exchange.last = content.as_ref().map_or_else(String::new, Content::text);
                    for call in tool_calls.into_iter().flatten() {
                        if call.name.as_deref() == Some("finish") && call.args.is_some() {
                            exchange.structured = call.args;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(exchange)
    }

    fn message(&mut self, message: Message, claude: bool) {
        if message.role.as_deref() == Some("user") && self.brief.is_none() && !message.setup() {
            self.brief = Some(message.text());
        }
        if message.role.as_deref() != Some("assistant") {
            return;
        }
        if matches!(message.phase.as_deref(), None | Some("final_answer")) {
            self.last = message.text();
        }
        if claude && let Some(Content::Blocks(blocks)) = message.content {
            for block in blocks {
                if block.kind.as_deref() == Some("tool_use")
                    && block.name.as_deref() == Some("StructuredOutput")
                {
                    self.structured = Some(block.input.unwrap_or(Arguments::Other(IgnoredAny)));
                }
            }
        }
    }

    pub(super) fn answer(self) -> Result<Answer> {
        match self.structured {
            Some(Arguments::Parsed(answer)) => Ok(answer),
            Some(Arguments::Other(_)) => Err(Error::Answer),
            None => serde_json::from_str(&self.last).map_err(|_| Error::Answer),
        }
    }
}
