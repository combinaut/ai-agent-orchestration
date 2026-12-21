use super::{End, Stage};

pub(super) fn url(stage: &Stage) -> Option<String> {
    if !matches!(stage.name(), "curl" | "wget") {
        return None;
    }
    let args = &stage.args[1..];
    let address = args
        .iter()
        .find(|arg| arg.contains("://"))
        .or_else(|| args.iter().rev().find(|arg| !arg.starts_with('-')))?;
    Some(address.trim_start_matches("--url=").to_owned())
}

pub(super) fn processes(stages: &mut [Stage]) {
    for index in 1..stages.len() {
        let (before, rest) = stages.split_at_mut(index);
        let receiver = &mut before[index - 1];
        let producer = &rest[0];
        if receiver.end == End::Open
            && producer.end == End::Close
            && matches!(receiver.redirects.as_slice(), [(op, target)] if op == "<" && target.is_empty())
            && (receiver.input() || receiver.receives_code())
        {
            receiver.download = url(producer);
            if receiver.download.is_some() {
                process_arguments(receiver, &rest[1..]);
            }
        }
    }
}

pub(super) fn substitution(stage: &Stage) -> Option<String> {
    let [body] = stage.subs.as_slice() else {
        return None;
    };
    let program = stage.program()?;
    if program != format!("$({body})") && program != format!("`{body}`") {
        return None;
    }
    let args = super::tokenize_str(body)
        .ok()?
        .into_iter()
        .map(|token| match token {
            brush_parser::Token::Word(value, _) => Some(super::unquote_str(&value)),
            brush_parser::Token::Operator(..) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    url(&Stage {
        args,
        ..Stage::default()
    }
    .finish(End::List))
}

fn process_arguments(receiver: &mut Stage, mut stages: &[Stage]) {
    while let [head, body, tail @ ..] = stages {
        if head.end != End::Open || body.end != End::Close || !head.args.is_empty() {
            break;
        }
        if let Some(mut lines) = crate::domain::guard::scripts::printed(body) {
            lines.sort();
            lines.dedup();
            receiver.stdin_script.extend(lines);
        }
        stages = tail;
    }
}
