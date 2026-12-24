use super::{End, Stage, download};
use crate::domain::guard::{UNKNOWN_INPUT, scripts::printed};

pub(super) enum Input {
    None,
    Unknown,
    Download(String),
    Literal(String),
    Quoted(String),
    Printed(Vec<String>),
}

pub(super) fn connect(stages: &mut [Stage]) {
    let mut pipe = Input::None;
    download::processes(stages);
    for stage in stages {
        if stage.args.is_empty() && matches!(stage.end, End::List | End::Open) {
            continue;
        }
        let input = redirected(stage, pipe);
        interpreter(stage);
        super::interpreter::receive(stage, &input);
        stage.output_url = output_url(stage, &input);
        let piped = matches!(stage.end, End::Pipe | End::PipeBoth);
        pipe = if piped { Input::Unknown } else { Input::None };
        if accepts(stage) {
            attach(stage, input);
            stage.stdin_script.extend(stage.arguments());
        } else if stage.name() == "eval"
            && let Input::Literal(text) | Input::Quoted(text) = input
        {
            stage.stdin_script.push(text);
        } else if piped {
            pipe = output(stage, input);
        }
    }
}

fn output_url(stage: &Stage, input: &Input) -> Option<String> {
    match (stage.name(), input) {
        ("tee", Input::Download(url)) => Some(url.clone()),
        ("cat", Input::Download(url)) if stage.args.len() == 1 => Some(url.clone()),
        _ => super::transfer::address(stage),
    }
}

fn accepts(stage: &Stage) -> bool {
    stage.input()
        || stage.receives_code()
        || matches!(
            stage.script(),
            Some(("-" | "/dev/stdin" | "/dev/fd/0", false))
        )
}

fn literal_program(stage: &Stage) -> bool {
    stage.input() && stage.doc.as_ref().is_some_and(|doc| doc.quoted)
}

fn interpreter(stage: &mut Stage) {
    if stage.name() == "busybox"
        && matches!(stage.args.get(1).map(String::as_str), Some("sh" | "ash"))
    {
        stage.args.remove(0);
    }
    if stage.opaque_program() && !literal_program(stage) {
        stage.download = stage
            .program()
            .and_then(|code| download::substitution(stage, &code));
        if stage.download.is_none() {
            stage.input_error = Some(UNKNOWN_INPUT);
        } else if stage.name() != "eval" {
            stage.stdin_script.extend(stage.arguments());
        }
    }
}

fn attach(stage: &mut Stage, input: Input) {
    stage.stdin_script = match input {
        Input::Quoted(_) if literal_program(stage) => return,
        Input::Quoted(text) if stage.input() => {
            stage.stdin_script.push(text);
            return;
        }
        Input::Literal(text) | Input::Quoted(text) => vec![text],
        Input::Printed(lines) => lines,
        Input::Download(url) if !stage.xargs => {
            stage.download = Some(url);
            return;
        }
        Input::Download(_) | Input::Unknown => {
            stage.input_error = Some(UNKNOWN_INPUT);
            return;
        }
        Input::None => return,
    };
    if stage
        .stdin_script
        .iter()
        .any(|text| text.contains(['$', '`']))
    {
        stage.input_error = Some(UNKNOWN_INPUT);
    }
}

fn redirected(stage: &Stage, pipe: Input) -> Input {
    if let Some(url) = &stage.download {
        return Input::Download(url.clone());
    }
    let mut redirects = stage.redirects.iter().filter(|(op, _)| op.starts_with('<'));
    let Some((op, value)) = redirects.next() else {
        return match &stage.doc {
            Some(doc) if doc.quoted => Input::Quoted(doc.body.clone()),
            Some(doc) => Input::Literal(doc.body.clone()),
            None => pipe,
        };
    };
    if op != "<<<" || redirects.next().is_some() || stage.doc.is_some() {
        return Input::Unknown;
    }
    Input::Literal(stage.printed_input.as_ref().unwrap_or(value).clone())
}

fn output(stage: &Stage, input: Input) -> Input {
    if let Some(url) = &stage.output_url {
        return Input::Download(url.clone());
    }
    match stage.name() {
        "tee" | "cat" if stage.name() == "tee" || stage.args.len() == 1 => match input {
            Input::None => Input::Unknown,
            _ => input,
        },
        "echo" | "printf" if !stage.xargs => {
            let mut lines = printed(stage).unwrap_or_default();
            lines.sort();
            lines.dedup();
            Input::Printed(lines)
        }
        _ => Input::Unknown,
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod xargs;
