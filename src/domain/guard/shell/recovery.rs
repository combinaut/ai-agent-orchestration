use super::{End, Stage, TokenizerError, parse};
use crate::domain::guard::{Denial, TOKEN_ERROR};
use brush_parser::Token;

pub(super) enum Recovery {
    Stages(Vec<Stage>),
    Document(Vec<Token>),
}

impl Recovery {
    pub(super) fn stages(self) -> Vec<Stage> {
        match self {
            Self::Stages(stages) => stages,
            Self::Document(tokens) => super::stages(tokens),
        }
    }
}

pub(super) fn recover(raw: &str, error: TokenizerError) -> Recovery {
    if let TokenizerError::UnterminatedHereDocuments(tags, _) = error {
        return repair_document(raw, &tags)
            .map_or_else(|| Recovery::Stages(rejected(raw)), Recovery::Document);
    }
    Recovery::Stages(repair(raw, error).unwrap_or_else(|| rejected(raw)))
}
fn repair(raw: &str, error: TokenizerError) -> Option<Vec<Stage>> {
    match error {
        TokenizerError::UnterminatedSingleQuote(pos)
        | TokenizerError::UnterminatedDoubleQuote(pos) => repair_quote(raw, pos.byte_offset),
        TokenizerError::UnterminatedBackquote(_) => parse(&format!("{raw}`")),
        TokenizerError::UnterminatedExpansion | TokenizerError::UnterminatedCommandSubstitution => {
            parse(&format!("{raw})"))
        }
        _ => None,
    }
}

fn repair_quote(raw: &str, offset: usize) -> Option<Vec<Stage>> {
    let mut tail = raw.get(offset..)?.chars();
    let quote = tail.next()?;
    if !plain_text(tail.as_str()) {
        return None;
    }
    let mut result = parse(&format!("{raw}{quote}"))?;
    let last = result.last_mut()?;
    if !last.subs.is_empty() {
        return None;
    }
    last.end = End::Incomplete;
    Some(result)
}

fn repair_document(raw: &str, tags: &str) -> Option<Vec<Token>> {
    let input = format!("{raw}\n{}\n", super::unquote_str(tags.trim_matches('`')));
    let tokens = super::tokenize_str(&input).ok()?;
    let document = tokens.windows(3).rfind(|group| {
        matches!(&group[0], brush_parser::Token::Operator(op, _) if matches!(op.as_str(), "<<" | "<<-"))
    })?;
    let brush_parser::Token::Word(_, span) = &document[1] else {
        return None;
    };
    let header = raw.get(span.end.byte_offset..)?;
    let body = header.split_once('\n').map_or("", |(_, body)| body);
    if !plain_text(body) {
        return None;
    }
    Some(tokens)
}

fn plain_text(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_alphanumeric() || " .,:_-/=%+@".contains(c))
}

fn rejected(raw: &str) -> Vec<Stage> {
    let mut prefix = raw
        .split([';', '\n'])
        .map_while(parse)
        .flatten()
        .collect::<Vec<_>>();
    prefix.push(Stage {
        parse_error: Some(TOKEN_ERROR),
        ..Stage::default()
    });
    prefix
}

pub(in crate::domain::guard) fn failure(stages: &[Stage]) -> Denial {
    stages.iter().find_map(|s| s.parse_error.map(str::to_owned))
}
