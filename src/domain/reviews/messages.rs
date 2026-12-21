mod wire;

use super::findings::{Decision, Identity};
use super::{Error, Result, Source, agy};
use serde::Deserialize;
use wire::{Arguments, Block, Call, Content, Message, Payload, Row, row};

#[derive(Deserialize)]
pub(super) struct VerdictRow {
    pub(super) id: String,
    #[serde(flatten)]
    pub(super) decision: Decision,
}

#[derive(Deserialize)]
pub(super) struct Answer {
    pub(super) verdicts: Option<Vec<VerdictRow>>,
    pub(super) findings: Option<Vec<Identity>>,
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
    pub(super) brief: Option<String>,
    structured: Option<Arguments>,
    last: String,
}

impl Exchange {
    pub(super) fn parse(source: Source, text: &str, id: &str) -> Result<Self> {
        let mut exchange = Self::default();
        for line in text.lines().filter(|s| !s.trim().is_empty()) {
            exchange.accept(source, row(line)?, id)?;
        }
        Ok(exchange)
    }

    fn accept(&mut self, source: Source, item: Row, id: &str) -> Result<()> {
        match (source, item) {
            (Source::Claude, Row::Claude { session, message }) => {
                self.claude(session.as_deref(), id, message)?;
            }
            (
                Source::Codex,
                Row::Codex {
                    payload: Payload::Message(message),
                },
            ) => self.message(message, false),
            (Source::Agy, Row::Input { content }) => {
                self.brief
                    .get_or_insert_with(|| agy::request(&content).into());
            }
            (Source::Agy, Row::System { content, .. }) => {
                self.brief.get_or_insert(content);
            }
            (
                Source::Agy,
                Row::Planner {
                    content,
                    tool_calls,
                },
            ) => self.planner(content.as_ref(), tool_calls),
            _ => {}
        }
        Ok(())
    }

    fn claude(&mut self, session: Option<&str>, id: &str, message: Message) -> Result<()> {
        if session != Some(id) {
            return Err(Error::WrongSession);
        }
        self.message(message, true);
        Ok(())
    }

    fn planner(&mut self, content: Option<&Content>, calls: Option<Vec<Call>>) {
        self.last = content.map_or_else(String::new, Content::text);
        if let Some(args) = calls.into_iter().flatten().rev().find_map(Call::finish) {
            self.structured = Some(args);
        }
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
        if claude
            && let Some(Content::Blocks(blocks)) = message.content
            && let Some(args) = blocks.into_iter().rev().find_map(Block::structured)
        {
            self.structured = Some(args);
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
