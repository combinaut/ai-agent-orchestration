use super::{base, wrappers};

#[derive(Default)]
pub(super) struct Stage {
    pub assign: Vec<String>,
    pub args: Vec<String>,
    pub end: End,
    pub redirects: Vec<(String, String)>,
    pub subs: Vec<String>,
    pub stdin_script: Option<String>,
    pub printed_input: Option<String>,
    pub open: Option<String>,
    pub doc: Option<String>,
    pub block: bool,
    pub wrapper: Option<String>,
    pub xargs: bool,
    pub exhausted: bool,
    pub replacement: Option<String>,
}
impl Stage {
    pub(super) fn words(&self) -> Vec<&str> {
        self.args.iter().map(String::as_str).collect()
    }
    pub(super) fn name(&self) -> &str {
        self.args.first().map_or("", |v| base(v))
    }
    fn word(&mut self, token: &str) -> (String, Option<String>) {
        let mut printed = None;
        if token.contains(['$', '`'])
            && let Ok(parts) = word::parse(token, &ParserOptions::default())
        {
            substitutions(token, &parts, None, &mut self.subs);
            printed = indirect::substitution(&parts);
            if token.contains("$'") {
                return (
                    parts.iter().map(|part| literal(token, part)).collect(),
                    printed,
                );
            }
        }
        if let Some(body) = token.strip_prefix("${ ").and_then(|s| s.strip_suffix('}')) {
            self.subs.push(body.into());
        }
        if token.starts_with('"') {
            return (unquote_str(&token.replace("\\\"", "\\\\\\\"")), printed);
        }
        (unquote_str(token), printed)
    }
    fn finish(mut self, end: End) -> Self {
        self.end = end;
        self.block = matches!(
            self.name(),
            "for" | "while" | "until" | "if" | "case" | "select"
        );
        wrappers::unwrap(&mut self);
        self
    }
}
use brush_parser::{
    ParserOptions, TokenizerError, tokenize_str, unquote_str,
    word::{self, DoubleQuotedTextKind as Quotes, WordPiece, WordPieceWithSource},
};

fn substitutions(
    source: &str,
    parts: &[WordPieceWithSource],
    quotes: Option<Quotes>,
    out: &mut Vec<String>,
) {
    for part in parts {
        match &part.piece {
            WordPiece::CommandSubstitution(code)
            | WordPiece::BackquotedCommandSubstitution(code) => out.push(code.clone()),
            WordPiece::DoubleQuotedSequence(inner)
            | WordPiece::GettextDoubleQuotedSequence(inner) => {
                substitutions(source, inner, Some(Quotes::WordInDoubleQuotes), out);
            }
            WordPiece::ParameterExpansion(_) => {
                parameter(&source[part.start_index..part.end_index], quotes, out);
            }
            WordPiece::ArithmeticExpression(expr) => {
                expression(&expr.value, Some(Quotes::HereDoc), out);
            }
            _ => {}
        }
    }
}

fn parameter(raw: &str, quotes: Option<Quotes>, out: &mut Vec<String>) {
    if let Some(body) = raw.strip_prefix("${").and_then(|s| s.strip_suffix('}')) {
        expression(body, quotes, out);
    }
}

fn expression(body: &str, quotes: Option<Quotes>, out: &mut Vec<String>) {
    let options = ParserOptions::default();
    let parsed = match quotes {
        Some(kind) => word::parse_double_quoted_text(body, kind, &options),
        None => word::parse(body, &options),
    };
    if let Ok(parts) = parsed {
        substitutions(body, &parts, quotes, out);
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum End {
    #[default]
    List,
    Incomplete,
    And,
    Or,
    Pipe,
    PipeBoth,
    Open,
    Close,
}
impl From<&str> for End {
    fn from(op: &str) -> Self {
        match op {
            "&&" => Self::And,
            "||" => Self::Or,
            "|" => Self::Pipe,
            "|&" => Self::PipeBoth,
            "(" => Self::Open,
            ")" => Self::Close,
            _ => Self::List,
        }
    }
}
mod indirect;
mod tokens;
use tokens::stages;
pub(super) fn parse(raw: &str) -> Option<Vec<Stage>> {
    tokenize_str(raw).ok().map(stages)
}

pub(super) fn command(raw: &str) -> Vec<Stage> {
    match tokenize_str(raw) {
        Ok(tokens) => stages(tokens),
        Err(error) => recover(raw, error).unwrap_or_else(|| fragments(raw)),
    }
}
fn recover(raw: &str, error: TokenizerError) -> Option<Vec<Stage>> {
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
fn fragments(raw: &str) -> Vec<Stage> {
    raw.split([';', '\n'])
        .flat_map(|line| {
            parse(line).unwrap_or_else(|| {
                let args = line.split_whitespace().map(str::to_owned).collect();
                vec![
                    Stage {
                        args,
                        ..Stage::default()
                    }
                    .finish(End::Incomplete),
                ]
            })
        })
        .collect()
}

fn literal(token: &str, part: &WordPieceWithSource) -> String {
    match &part.piece {
        WordPiece::AnsiCQuotedText(text) => super::scripts::unescape(text, true),
        _ => unquote_str(&token[part.start_index..part.end_index]),
    }
}
