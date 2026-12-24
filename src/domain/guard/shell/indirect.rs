use super::{End, Stage, WordPiece, WordPieceWithSource};
use crate::domain::guard::{scripts::printed, wrappers};
use std::collections::HashMap;

pub(super) fn resolve(stages: &mut [Stage]) {
    let mut names = HashMap::new();
    let mut left = 512 * 1024;
    for i in 0..stages.len() {
        let (before, rest) = stages.split_at_mut(i);
        let s = &mut rest[0];
        let function = function_name(before, s);
        if matches!(s.name(), "trap" | "eval") && s.args.get(1).is_some_and(|a| a == "--") {
            s.args.remove(1);
        }
        if s.name() == "trap" {
            s.subs.extend(s.args.get(1).cloned());
        }
        if s.xargs
            && !s.args.is_empty()
            && let Some(input) = before.last().and_then(piped)
        {
            feed(s, &input, &mut left);
        }
        if s.name() == "alias" {
            aliases(&mut names, s);
        } else if let Some(body) = s.args.first().and_then(|name| names.get(name)) {
            expand(s, body, &mut left);
        }
        if let Some(name) = function
            && let [prefix @ .., last] = s.args.as_slice()
            && last == "$@"
        {
            names.insert(name, prefix.to_vec());
        }
    }
}

fn function_name(before: &[Stage], s: &mut Stage) -> Option<String> {
    if let [keyword, name, brace, ..] = s.args.as_slice()
        && keyword == "function"
        && brace == "{"
    {
        let name = name.clone();
        s.args.drain(..3);
        wrappers::unwrap(s);
        return Some(name);
    }
    let [.., head, close] = before else {
        return None;
    };
    if head.end == End::Open && close.end == End::Close && close.args.is_empty() {
        return head.args.last().cloned();
    }
    None
}

fn aliases(names: &mut HashMap<String, Vec<String>>, s: &mut Stage) {
    for (name, value) in s.args[1..].iter().filter_map(|arg| arg.split_once('=')) {
        let Ok(words) = shell_words::split(value) else {
            s.unreadable();
            return;
        };
        names.insert(name.into(), words);
    }
}

fn expand(s: &mut Stage, prefix: &[String], left: &mut usize) {
    let bytes = prefix.iter().map(|v| v.len() + 1).sum();
    let Some(rest) = left.checked_sub(bytes) else {
        s.exhausted = true;
        return;
    };
    *left = rest;
    s.args.splice(..1, prefix.iter().cloned());
    wrappers::unwrap(s);
}

fn piped(s: &Stage) -> Option<String> {
    match s.end {
        End::Pipe | End::PipeBoth => output(s),
        _ => None,
    }
}

fn output(s: &Stage) -> Option<String> {
    printed(s)?.into_iter().nth(1)
}

fn feed(s: &mut Stage, input: &str, left: &mut usize) {
    let Some(marker) = &s.replacement else {
        match shell_words::split(input) {
            Ok(words) => s.args.extend(words),
            Err(_) => s.unreadable(),
        }
        return;
    };
    for arg in &mut s.args {
        let bytes = arg.matches(marker).count().saturating_mul(input.len());
        let Some(rest) = left.checked_sub(bytes) else {
            s.exhausted = true;
            return;
        };
        *left = rest;
        *arg = arg.replace(marker, input.trim_end());
    }
}

pub(super) fn substitution(parts: &[WordPieceWithSource], parent: &mut Stage) -> Option<String> {
    let [part] = parts else { return None };
    let code = match &part.piece {
        WordPiece::CommandSubstitution(code) | WordPiece::BackquotedCommandSubstitution(code) => {
            code
        }
        WordPiece::DoubleQuotedSequence(inner) => return substitution(inner, parent),
        _ => return None,
    };
    let Ok(args) = shell_words::split(code) else {
        if !has_document(code) {
            parent.unreadable();
        }
        return None;
    };
    let stage = Stage {
        args,
        ..Stage::default()
    };
    Some(output(&stage)?.trim_end_matches('\n').to_owned())
}

fn has_document(code: &str) -> bool {
    code.contains("<<") && super::tokenize_str(code).is_ok_and(|tokens| {
        tokens.iter().any(|t| matches!(t, brush_parser::Token::Operator(op, _) if matches!(op.as_str(), "<<" | "<<-")))
    })
}

#[cfg(test)]
mod tests {
    use crate::domain::guard::tests::{FIXTURE, denial};
    use std::path::Path;

    #[test]
    fn expansion_budget() {
        let data = "x".repeat(65536);
        for cmd in [
            format!("echo {data} | xargs -IX echo {}", "X".repeat(9)),
            format!("alias a='echo {data}'; {}", "a;".repeat(8)),
        ] {
            assert_eq!(
                denial(&FIXTURE, &cmd, Path::new("/")).as_deref(),
                Some("Shell expansion exceeds the scan budget.")
            );
        }
    }

    #[test]
    fn builtin_eval_reason() {
        let expected = format!(
            "{} Found inside an inline shell program.",
            crate::domain::guard::BROAD_KILL
        );
        assert_eq!(
            denial(&FIXTURE, "builtin eval 'kill -9 -1'", Path::new("/")),
            Some(expected)
        );
    }
}

#[test]
fn alias_budget_counts_word_terminators() {
    let mut left = 4;
    let mut stage = Stage {
        args: vec!["a".into()],
        ..Stage::default()
    };
    expand(&mut stage, &["git".into()], &mut left);
    assert_eq!(left, 0);
    assert_eq!(stage.name(), "git");
}

#[test]
fn functions_forward_only_explicit_arguments() {
    for cmd in [
        "f() { echo ok; }; f main",
        "function f { echo ok; }; f main",
        "f; true; echo git \"$@\"; f main",
        "f(foo) echo git \"$@\"; f main",
    ] {
        let stages = super::command(cmd);
        assert_eq!(stages.last().unwrap().words(), ["f", "main"], "{cmd}");
    }
}
