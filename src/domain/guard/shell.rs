use super::{base, wrappers};
#[derive(Default)]
pub(super) struct Stage {
    pub assign: Vec<String>,
    pub args: Vec<String>,
    pub end: End,
    pub job: super::background::Job,
    pub redirects: Vec<(String, String)>,
    pub subs: Vec<String>,
    pub stdin_script: Vec<String>,
    pub output_url: Option<String>,
    pub download: Option<String>,
    pub input_error: Option<&'static str>,
    pub xargs_prefix: Option<usize>,
    pub printed_input: Option<String>,
    pub doc: Option<tokens::Document>,
    pub block: bool,
    pub direct_git: Option<super::git::Action>,
    pub wrapper: Option<String>,
    pub xargs: bool,
    pub exhausted: bool,
    parse_error: Option<&'static str>,
    pub replacement: Option<String>,
}
impl Stage {
    pub(super) fn candidates<'a>(
        &self,
        words: &'a [&'a str],
    ) -> impl Iterator<Item = &'a [&'a str]> {
        let explicit = self
            .xargs_prefix
            .and_then(|len| words.get(..len))
            .unwrap_or(words);
        (explicit != words)
            .then_some(words)
            .into_iter()
            .chain(wrappers::candidates(explicit, self.wrapper.is_some()))
    }
    pub(super) fn words(&self) -> Vec<&str> {
        self.args.iter().map(String::as_str).collect()
    }
    pub(super) fn name(&self) -> &str {
        self.args.first().map_or("", |v| base(v))
    }
    pub(super) fn unreadable(&mut self) {
        self.parse_error = Some("Cannot parse shell words safely. Simplify the command and retry.");
    }
    fn word(&mut self, token: &str) -> (String, Option<String>) {
        let mut printed = None;
        if token.contains(['$', '`']) {
            let Ok(parts) = word::parse(token, &ParserOptions::default()) else {
                self.unreadable();
                return (token.into(), None);
            };
            substitutions(token, &parts, None, self);
            printed = indirect::substitution(&parts, self);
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
        self.xargs_prefix = self.xargs.then_some(self.args.len());
        self
    }
}
use brush_parser::{
    ParserOptions, TokenizerError, TokenizerOptions, unquote_str,
    word::{self, DoubleQuotedTextKind as Quotes, WordPiece, WordPieceWithSource},
};
fn substitutions(
    source: &str,
    parts: &[WordPieceWithSource],
    quotes: Option<Quotes>,
    out: &mut Stage,
) {
    for part in parts {
        match &part.piece {
            WordPiece::CommandSubstitution(code)
            | WordPiece::BackquotedCommandSubstitution(code) => out.subs.push(code.clone()),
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
fn parameter(raw: &str, quotes: Option<Quotes>, out: &mut Stage) {
    if let Some(body) = raw.strip_prefix("${").and_then(|s| s.strip_suffix('}')) {
        expression(body, quotes, out);
    }
}
fn expression(body: &str, quotes: Option<Quotes>, out: &mut Stage) {
    let options = ParserOptions::default();
    let parsed = match quotes {
        Some(kind) => word::parse_double_quoted_text(body, kind, &options),
        None => word::parse(body, &options),
    };
    match parsed {
        Ok(parts) => substitutions(body, &parts, quotes, out),
        Err(_) => out.unreadable(),
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum End {
    #[default]
    List,
    Incomplete,
    Background,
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
            "&" => Self::Background,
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
mod download;
#[cfg(test)]
mod failures;
mod indirect;
mod input;
pub(super) mod interpreter;
mod recovery;
pub(super) use recovery::failure;
use recovery::recover;
mod tokens;
mod transfer;
use tokens::stages;
pub(super) use tokens::{positional_command, readings};
fn tokenize_str(raw: &str) -> Result<Vec<brush_parser::Token>, TokenizerError> {
    let options = TokenizerOptions {
        enable_extended_globbing: false,
        ..TokenizerOptions::default()
    };
    brush_parser::tokenize_str_with_options(raw, &options)
}
pub(super) fn parse(raw: &str) -> Option<Vec<Stage>> {
    tokenize_str(raw).ok().map(stages)
}

pub(super) fn command(raw: &str) -> Vec<Stage> {
    match tokenize_str(raw) {
        Ok(tokens) => stages(tokens),
        Err(error) => recover(raw, error).stages(),
    }
}
fn literal(token: &str, part: &WordPieceWithSource) -> String {
    match &part.piece {
        WordPiece::AnsiCQuotedText(text) => super::scripts::unescape(text, true),
        _ => unquote_str(&token[part.start_index..part.end_index]),
    }
}
#[test]
fn xargs_checks_explicit_and_expanded_commands() {
    let stages = command("echo feature | xargs git push origin");
    let stage = &stages[1];
    let words = stage.words();
    assert_eq!(
        stage.candidates(&words).collect::<Vec<_>>(),
        [&words[..], &words[..3]]
    );
}
