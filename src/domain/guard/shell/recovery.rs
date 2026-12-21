use super::{End, Stage, TokenizerError, parse};
use crate::domain::guard::Denial;

pub(super) fn recover(raw: &str, error: TokenizerError) -> Vec<Stage> {
    repair(raw, error).unwrap_or_else(|| rejected(raw))
}
fn repair(raw: &str, error: TokenizerError) -> Option<Vec<Stage>> {
    match error {
        TokenizerError::UnterminatedSingleQuote(pos)
        | TokenizerError::UnterminatedDoubleQuote(pos) => repair_quote(raw, pos.byte_offset),
        TokenizerError::UnterminatedBackquote(_) => parse(&format!("{raw}`")),
        TokenizerError::UnterminatedExpansion | TokenizerError::UnterminatedCommandSubstitution => {
            parse(&format!("{raw})"))
        }
        TokenizerError::UnterminatedHereDocuments(tags, _) => repair_document(raw, &tags),
        _ => None,
    }
}

fn repair_quote(raw: &str, offset: usize) -> Option<Vec<Stage>> {
    let tail = raw.get(offset..)?;
    if has_expansion(tail) {
        return None;
    }
    let quote = tail.chars().next()?;
    let mut result = parse(&format!("{raw}{quote}"))?;
    let last = result.last_mut()?;
    if !last.subs.is_empty() {
        return None;
    }
    last.end = End::Incomplete;
    Some(result)
}

fn repair_document(raw: &str, tags: &str) -> Option<Vec<Stage>> {
    let input = format!("{raw}\n{}\n", tags.trim_matches('`'));
    let tokens = super::tokenize_str(&input).ok()?;
    let document = tokens.windows(3).rfind(|group| {
        matches!(&group[0], brush_parser::Token::Operator(op, _) if matches!(op.as_str(), "<<" | "<<-"))
    })?;
    if has_expansion(document[2].to_str()) {
        return None;
    }
    Some(super::stages(tokens))
}

fn has_expansion(text: &str) -> bool {
    text.contains("$(") || text.contains('`') || text.contains("${")
}

fn rejected(raw: &str) -> Vec<Stage> {
    let mut prefix = raw
        .split([';', '\n'])
        .map_while(parse)
        .flatten()
        .collect::<Vec<_>>();
    prefix.push(Stage {
        parse_error: Some("Cannot tokenize the shell command safely. Simplify it and retry."),
        ..Stage::default()
    });
    prefix
}

pub(in crate::domain::guard) fn failure(stages: &[Stage]) -> Denial {
    stages.iter().find_map(|s| s.parse_error.map(str::to_owned))
}
