use super::{End, Stage, TokenizerError, parse};
use crate::domain::guard::Denial;

pub(in crate::domain::guard) fn script(code: &str) -> Vec<Stage> {
    match brush_parser::tokenize_str(code) {
        Ok(tokens) => super::stages(tokens),
        Err(error) => {
            if repair(code, error).is_none() {
                return rejected(code);
            }
            super::command(&code.replace(['"', '\'', '\\'], ""))
        }
    }
}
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
    let Some(mut result) = parse(&format!("{raw}{suffix}")) else {
        raw.rsplit_once("$(")?.1.strip_prefix('(')?;
        let mut stages = parse(&format!("{raw}))"))?;
        stages.pop();
        return Some(stages);
    };
    let tail = result.last_mut()?;
    if suffix == ")" {
        tail.open = tail.subs.pop();
    } else if suffix != "`" {
        tail.subs.clear();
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
