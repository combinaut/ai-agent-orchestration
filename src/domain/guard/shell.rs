use super::{Facts, base, path, wrappers};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Stage {
    pub assign: Vec<String>,
    pub args: Vec<String>,
    pub end: String,
    pub redirects: Vec<(String, String)>,
    pub subs: Vec<String>,
    pub doc: Option<String>,
    pub block: bool,
    pub wrapper: Option<String>,
    pub xargs: bool,
}
impl Stage {
    pub(super) fn words(&self) -> Vec<&str> {
        self.args.iter().map(String::as_str).collect()
    }
    pub(super) fn name(&self) -> &str {
        self.args.first().map_or("", |v| base(v))
    }
    fn word(&mut self, token: &str) -> Option<()> {
        let value = if token.contains('`') && !token.starts_with(['\'', '"']) {
            token.into()
        } else {
            split_word(token)?
        };
        if !token.starts_with('\'') {
            self.subs.extend(
                pattern!(r"\$\(([^()]*)\)|`([^`]*)`")
                    .captures_iter(token)
                    .filter_map(|m| m.get(1).or_else(|| m.get(2)).map(|s| s.as_str().into())),
            );
        }
        self.args.push(value);
        Some(())
    }
}
fn split_word(token: &str) -> Option<String> {
    let protected = if token.starts_with('"') {
        token.replace("\\\"", "\\\\\\\"")
    } else {
        token.to_owned()
    };
    shell_words::split(&protected).ok()?.into_iter().next()
}
pub(super) fn parse(raw: &str) -> Option<Vec<Stage>> {
    let input = heredocs(raw);
    let tokens = pattern!(
        r#"(?s)#[^\n]*|(?:\d+|\{\w+\})?(?:<<<|<<-?|<>|<&|&>>?|>>|>\||>&|[<>])|&&|\|\||\|&|[;&|()\n]|(?:'[^']*'|"(?:\\.|[^"\\])*"|`[^`]*(?:`|$)|\\.|[^ \t\r\n;&|()<>'"\\`]+)+|\S"#
    );
    let mut stage = Stage::default();
    let mut out = vec![];
    let mut redirect = None;
    for token in tokens.find_iter(&input).map(|m| m.as_str()).chain([";"]) {
        if token.starts_with('#') {
            continue;
        }
        if matches!(
            token,
            ";" | "&&" | "||" | "|" | "|&" | "&" | "(" | ")" | "\n"
        ) {
            stage.end = token.into();
            stage.block = matches!(
                stage.name(),
                "for" | "while" | "until" | "if" | "case" | "select"
            );
            wrappers::unwrap(&mut stage);
            out.push(std::mem::take(&mut stage));
            redirect = None;
        } else if let Some(op) = redirect.take() {
            stage.word(token)?;
            let value = stage.args.pop()?;
            stage.redirection(op, value);
        } else if let Some(op) = operator(token) {
            redirect = Some(op);
        } else {
            stage.word(token)?;
        }
    }
    Some(out)
}
fn operator(t: &str) -> Option<&str> {
    let op = t.trim_start_matches(|c: char| c.is_ascii_digit());
    let op = op
        .strip_prefix('{')
        .and_then(|v| v.split_once('}'))
        .map_or(op, |(_, tail)| tail);
    matches!(
        op,
        "<" | ">" | ">>" | "<>" | "<<<" | "<<" | "<<-" | "<&" | ">&" | ">|" | "&>" | "&>>"
    )
    .then_some(if op.starts_with('<') && t != op && !t.starts_with('0') {
        "fd"
    } else {
        op
    })
}
impl Stage {
    fn redirection(&mut self, op: &str, value: String) {
        if op == "<<" || op == "<<-" {
            self.doc = Some(value);
        } else {
            self.redirects.push((op.into(), value));
        }
    }
}
fn heredocs(raw: &str) -> std::borrow::Cow<'_, str> {
    if !raw.contains("<<") {
        return raw.into();
    }
    let mut rest = raw;
    let mut out = String::new();
    for _ in 0..64 {
        let Some(m) = pattern!(r#"<<(-?)[ \t]*['"]?([A-Za-z_]\w*)['"]?[^\n]*\n"#).captures(rest)
        else {
            break;
        };
        let Some(all) = m.get(0) else { break };
        let body = &rest[all.end()..];
        let Some((end, marker)) = body
            .match_indices('\n')
            .find_map(|(i, _)| terminator(body, i, &m[2]))
        else {
            break;
        };
        let text = if &m[1] == "-" {
            pattern!(r"(?m)^\t+").replace_all(&body[..end], "")
        } else {
            (&body[..end]).into()
        };
        out.push_str(&rest[..all.start()]);
        out.push_str(" << ");
        out.push_str(&shell_words::quote(&text));
        rest = &body[marker..];
    }
    out.push_str(rest);
    out.into()
}
fn terminator(body: &str, i: usize, marker: &str) -> Option<(usize, usize)> {
    let tail = body[i + 1..]
        .trim_start_matches('\t')
        .strip_prefix(marker)?;
    (tail.is_empty() || tail.starts_with(char::is_whitespace))
        .then_some((i, body.len() - tail.len()))
}
pub(super) struct Directories {
    pub current: Vec<PathBuf>,
    stack: Vec<Vec<PathBuf>>,
    conditional: Option<bool>,
    skip: bool,
}
impl Directories {
    pub(super) fn new(cwd: &Path) -> Self {
        Self {
            current: vec![cwd.into()],
            stack: vec![],
            conditional: None,
            skip: false,
        }
    }
    pub(super) fn advance(&mut self, f: &dyn Facts, s: &Stage) {
        let words = s.words();
        if let ["cd", args @ ..] = words.as_slice()
            && !self.skip
        {
            self.change(f, args);
        }
        match s.end.as_str() {
            "(" => self.stack.push(self.current.clone()),
            ")" => self.current = self.stack.pop().unwrap_or_else(|| self.current.clone()),
            _ => {}
        }
        self.skip = matches!((s.end.as_str(), s.name()), ("&&", "false") | ("||", "true"));
        self.conditional =
            matches!(s.end.as_str(), "&&" | "||").then_some(!matches!(s.name(), "true" | "false"));
    }
    fn change(&mut self, f: &dyn Facts, args: &[&str]) {
        let Some(name) = args.last() else { return };
        let mut next: Vec<_> = self
            .current
            .iter()
            .filter_map(|d| f.directory(&path(f, d, name)))
            .collect();
        if next.is_empty() {
            return;
        }
        if self.conditional == Some(true) {
            next.append(&mut self.current);
        }
        next.sort();
        next.dedup();
        self.current = next;
    }
}
