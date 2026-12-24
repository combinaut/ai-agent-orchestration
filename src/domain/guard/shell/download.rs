use super::{End, Stage};

use super::transfer::address as url;

pub(super) fn processes(stages: &mut [Stage]) {
    for index in 1..stages.len() {
        let (before, rest) = stages.split_at_mut(index);
        let receiver = &mut before[index - 1];
        let producer = &rest[0];
        if receiver.end == End::Open
            && producer.end == End::Close
            && matches!(receiver.redirects.as_slice(), [(op, target)] if op == "<" && target.is_empty())
            && (receiver.input()
                || receiver.receives_code()
                || super::interpreter::reads_stdin(receiver))
            && let Some(address) = url(producer)
        {
            receiver.download = Some(address);
            process_arguments(receiver, &rest[1..]);
        }
    }
}

pub(super) fn substitution(stage: &Stage, program: &str) -> Option<String> {
    let [body] = stage.subs.as_slice() else {
        return None;
    };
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

fn process_arguments(receiver: &mut Stage, stages: &[Stage]) {
    let mut rest = stages.iter();
    while let Some(head) = rest.next() {
        if head.end != End::Open {
            break;
        }
        process_output(receiver, &mut rest);
    }
}

fn process_output(receiver: &mut Stage, stages: &mut std::slice::Iter<'_, Stage>) {
    for body in stages {
        if let Some(mut lines) = crate::domain::guard::scripts::printed(body) {
            lines.sort();
            lines.dedup();
            receiver.stdin_script.extend(lines);
        }
        if body.end == End::Close {
            break;
        }
    }
}

#[cfg(test)]
mod tests;
