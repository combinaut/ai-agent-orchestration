use super::{End, Stage, indirect, recovery::Recovery};
use brush_parser::Token;
pub(in crate::domain::guard) fn positional_command(code: &str) -> bool {
    let Ok(tokens) = super::tokenize_str(code) else {
        return true;
    };
    let mut start = true;
    for token in tokens {
        match token {
            Token::Operator(_, _) => start = true,
            Token::Word(word, _) if start && positional(&brush_parser::unquote_str(&word)) => {
                return true;
            }
            Token::Word(..) => start = false,
        }
    }
    false
}

fn positional(word: &str) -> bool {
    let Some(var) = word.strip_prefix('$') else {
        return false;
    };
    let var = var.strip_prefix('{').unwrap_or(var);
    var.starts_with(['@', '*']) || var.starts_with(|c: char| c.is_ascii_digit())
}

pub(super) fn stages(tokens: Vec<Token>) -> Vec<Stage> {
    let mut tokens = tokens.into_iter().peekable();
    let mut out = vec![];
    let mut s = Stage::default();
    while let Some(token) = tokens.next() {
        match token {
            Token::Word(w, span) if descriptor(&w, span.end.byte_offset, tokens.peek()) => {
                descriptor_redirect(&mut s, w == "0", &mut tokens);
            }
            Token::Word(w, _) => argument(&mut s, &w),
            Token::Operator(op, _) if op.contains(['<', '>']) => {
                redirect(&mut s, &op, true, &mut tokens);
            }
            Token::Operator(op, _) => out.push(std::mem::take(&mut s).finish(op.as_str().into())),
        }
    }
    out.push(s.finish(End::List));
    indirect::resolve(&mut out);
    super::input::connect(&mut out);
    out
}
fn argument(s: &mut Stage, raw: &str) {
    let (word, printed) = s.word(raw);
    let Some(value) = printed else {
        s.args.push(word);
        return;
    };
    if s.args.is_empty() && !raw.starts_with('"') {
        s.args.extend(value.split_whitespace().map(str::to_owned));
    } else if s.args.is_empty()
        || matches!(s.name(), "eval" | "bash" | "sh" | "zsh" | "dash" | "ksh")
    {
        s.args.push(value);
    } else {
        s.args.push(word);
    }
}
fn descriptor(w: &str, end: usize, next: Option<&Token>) -> bool {
    matches!(next,Some(Token::Operator(op,span)) if op.contains(['<','>']) && span.start.byte_offset==end)
        && (w.parse::<u32>().is_ok() || w.starts_with('{') && w.ends_with('}'))
}
fn redirect(
    s: &mut Stage,
    op: &str,
    stdin: bool,
    tokens: &mut std::iter::Peekable<std::vec::IntoIter<Token>>,
) {
    let Some(target) = tokens.next_if(|t| matches!(t, Token::Word(..))) else {
        if stdin && op.starts_with('<') {
            s.redirects.push((op.into(), String::new()));
        }
        tokens.next_if(
            |t| matches!(t, Token::Operator(next, _) if matches!(next.as_str(), "<" | ">")),
        );
        if !matches!(tokens.peek(), Some(Token::Operator(next, _)) if next == "(") {
            s.unreadable();
        }
        return;
    };
    if op.starts_with("<<") && op != "<<<" {
        let Some(body) = tokens.next() else {
            s.unreadable();
            return;
        };
        document(s, stdin, target.to_str(), body.to_str());
        tokens.next();
        return;
    }
    let op = if !stdin && op.starts_with('<') {
        "fd"
    } else {
        op
    };
    let (value, printed) = s.word(target.to_str());
    if op == "<<<" {
        s.printed_input = printed;
    }
    s.redirects.push((op.into(), value));
}
fn descriptor_redirect(
    s: &mut Stage,
    stdin: bool,
    tokens: &mut std::iter::Peekable<std::vec::IntoIter<Token>>,
) {
    if let Some(op) = tokens.next() {
        redirect(s, op.to_str(), stdin, tokens);
    }
}

pub(in crate::domain::guard) struct Document {
    pub body: String,
    pub quoted: bool,
}

fn document(stage: &mut Stage, stdin: bool, tag: &str, body: &str) {
    let quoted = brush_parser::unquote_str(tag) != tag;
    if stdin {
        stage.doc = Some(Document {
            body: body.into(),
            quoted,
        });
    }
    if quoted {
        return;
    }
    match brush_parser::word::parse_heredoc(body, &brush_parser::ParserOptions::default()) {
        Ok(parts) => super::substitutions(
            body,
            &parts,
            Some(super::Quotes::WordInHereDocOrPrompt),
            stage,
        ),
        Err(_) => stage.parse_error = Some("Cannot parse shell expansions in the here document."),
    }
}

pub(in crate::domain::guard) fn readings<T>(
    raw: &str,
    check: impl FnMut(Vec<Stage>) -> Option<T>,
) -> Option<T> {
    match super::tokenize_str(raw) {
        Ok(tokens) => check_tokens(tokens, check),
        Err(error) => match super::recover(raw, error) {
            Recovery::Document(tokens) => check_tokens(tokens, check),
            Recovery::Stages(stages) => check_recovered(raw, stages, check),
        },
    }
}

fn check_recovered<T>(
    raw: &str,
    stages: Vec<Stage>,
    mut check: impl FnMut(Vec<Stage>) -> Option<T>,
) -> Option<T> {
    if raw.contains("\\\n") && stages.iter().any(|s| s.end == End::Incomplete) {
        let compact = crate::domain::guard::patterns::CONTINUATION.replace_all(raw, "");
        return check(stages).or_else(|| check(super::command(&compact)));
    }
    check(stages)
}

fn check_tokens<T>(
    tokens: Vec<Token>,
    mut check: impl FnMut(Vec<Stage>) -> Option<T>,
) -> Option<T> {
    if !tokens
        .iter()
        .any(|t| matches!(t, Token::Operator(op, _) if op.starts_with("&>")))
    {
        return check(stages(tokens));
    }
    check(stages(tokens.clone())).or_else(|| check(stages(separate(tokens))))
}

fn separate(tokens: Vec<Token>) -> Vec<Token> {
    let mut split = Vec::with_capacity(tokens.len());
    for token in tokens {
        match token {
            Token::Operator(op, span) if op.starts_with("&>") => {
                split.push(Token::Operator(";".into(), span.clone()));
                split.push(Token::Operator(op[1..].into(), span));
            }
            other => split.push(other),
        }
    }
    split
}
