use super::{End, Stage, TokenizerError, parse};
use crate::domain::guard::Denial;

pub(super) fn recover(raw: &str, error: TokenizerError) -> Vec<Stage> {
    repair(raw, error).unwrap_or_else(|| rejected(raw))
}
fn repair(raw: &str, error: TokenizerError) -> Option<Vec<Stage>> {
    let suffix = match error {
        TokenizerError::UnterminatedSingleQuote(_) => "'",
        TokenizerError::UnterminatedDoubleQuote(_) => "\"",
        TokenizerError::UnterminatedBackquote(_) => "`",
        TokenizerError::UnterminatedExpansion | TokenizerError::UnterminatedCommandSubstitution => {
            ")"
        }
        TokenizerError::UnterminatedHereDocuments(tags, _) => {
            return parse(&format!("{raw}\n{}\n", tags.trim_matches('`')));
        }
        _ => return None,
    };
    let mut result = parse(&format!("{raw}{suffix}"))?;
    if matches!(suffix, "'" | "\"") {
        let tail = result.last_mut()?;
        if !tail.subs.is_empty() {
            return None;
        }
        tail.end = End::Incomplete;
    }
    Some(result)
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
