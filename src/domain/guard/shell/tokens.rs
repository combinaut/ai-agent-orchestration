use super::{End, Stage};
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
            Token::Word(w, _) => {
                let value = s.word(&w);
                s.args.push(value);
            }
            Token::Operator(op, _) if op.contains(['<', '>']) => {
                redirect(&mut s, &op, true, &mut tokens);
            }
            Token::Operator(op, _) => out.push(std::mem::take(&mut s).finish(op.as_str().into())),
        }
    }
    out.push(s.finish(End::List));
    out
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
        return;
    };
    if op.starts_with("<<") && op != "<<<" {
        s.doc = tokens.next().map(|t| t.to_str().into());
        tokens.next();
        return;
    }
    let op = if !stdin && op.starts_with('<') {
        "fd"
    } else {
        op
    };
    let value = s.word(target.to_str());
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
