use super::{End, Stage, indirect};
use brush_parser::Token;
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
    connect_inputs(&mut out);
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
        if !matches!(tokens.peek(), Some(Token::Operator(next, _)) if matches!(next.as_str(), "(" | "<" | ">"))
        {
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

fn document(stage: &mut Stage, stdin: bool, tag: &str, body: &str) {
    if stdin {
        stage.doc = Some(body.into());
    }
    if brush_parser::unquote_str(tag) != tag {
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

fn connect_inputs(stages: &mut [Stage]) {
    let mut pipe = None;
    for stage in stages {
        let input = stage
            .doc
            .as_ref()
            .or_else(|| {
                stage
                    .redirects
                    .iter()
                    .find(|(op, _)| op == "<<<")
                    .map(|(_, v)| stage.printed_input.as_ref().unwrap_or(v))
            })
            .cloned()
            .or(pipe);
        if stage.input() || stage.name() == "eval" {
            stage.stdin_script = input;
            pipe = None;
            continue;
        }
        pipe = match (stage.name(), stage.end) {
            ("cat" | "tee", End::Pipe | End::PipeBoth) => input,
            _ => None,
        };
    }
}
