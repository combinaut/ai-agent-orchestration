use super::{End, Stage};
use crate::domain::guard::{UNKNOWN_INPUT, scripts::printed};

enum Input {
    None,
    Unknown,
    Literal(String),
    Printed(Vec<String>),
}

pub(super) fn connect(stages: &mut [Stage]) {
    let mut pipe = Input::None;
    for stage in stages {
        if stage.args.is_empty() && matches!(stage.end, End::List | End::Open) {
            continue;
        }
        interpreter(stage);
        let input = redirected(stage, pipe);
        let piped = matches!(stage.end, End::Pipe | End::PipeBoth);
        pipe = if piped { Input::Unknown } else { Input::None };
        if stage.input()
            || stage.receives_code()
            || matches!(
                stage.script(),
                Some(("-" | "/dev/stdin" | "/dev/fd/0", false))
            )
        {
            attach(stage, input);
        } else if stage.name() == "eval"
            && let Input::Literal(text) = input
        {
            stage.stdin_script.push(text);
        } else if piped {
            pipe = output(stage, input);
        }
    }
}

fn interpreter(stage: &mut Stage) {
    if stage.name() == "busybox"
        && matches!(stage.args.get(1).map(String::as_str), Some("sh" | "ash"))
    {
        stage.args.remove(0);
    }
    if stage.opaque_program() {
        stage.input_error = Some(UNKNOWN_INPUT);
    }
}

fn attach(stage: &mut Stage, input: Input) {
    stage.stdin_script = match input {
        Input::Literal(text) => vec![text],
        Input::Printed(lines) => lines,
        Input::Unknown => {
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
    let mut redirects = stage.redirects.iter().filter(|(op, _)| op.starts_with('<'));
    let Some((op, value)) = redirects.next() else {
        return stage.doc.clone().map_or(pipe, Input::Literal);
    };
    if op != "<<<" || redirects.next().is_some() || stage.doc.is_some() {
        return Input::Unknown;
    }
    Input::Literal(stage.printed_input.as_ref().unwrap_or(value).clone())
}

fn output(stage: &Stage, input: Input) -> Input {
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
mod tests {
    use crate::domain::guard::{
        UNKNOWN_INPUT,
        tests::{FIXTURE, denial},
    };
    use std::path::Path;

    #[test]
    fn opaque_input() {
        for cmd in [
            "bash < install.sh",
            "bash < <(date)",
            "bash <<< $cmd",
            "bash <<< a <<< b",
            "bash <<EOF <<< ok\na\nEOF",
            "echo $cmd | bash",
            "curl url | sh",
            "curl url |\n sh",
            "curl url | (sh)",
            "cat f | sh",
            "echo ok | cat f | sh",
            "tee log | bash",
            "cat | bash",
            "echo ok | bash | bash",
            "echo ok | xargs echo | sh",
            "sh <&3",
            "curl url | bash -e /dev/stdin",
            "curl url |& sh -",
            "date | source /dev/stdin",
            "curl x | busybox sh",
            "curl x | bash -c bash",
            "curl x | xargs sh -c",
            "eval echo $program",
            r#"bash -c "prefix $(curl x)""#,
            r#"eval "$cmd""#,
        ] {
            assert_eq!(
                denial(&FIXTURE, cmd, Path::new("/")).as_deref(),
                Some(UNKNOWN_INPUT),
                "{cmd}"
            );
        }
    }

    #[test]
    fn shell_names_as_data() {
        for cmd in ["curl url | grep -c bash", "curl url | grep sh"] {
            assert_eq!(denial(&FIXTURE, cmd, Path::new("/")), None, "{cmd}");
        }
    }

    #[test]
    fn safe_input() {
        for cmd in [
            "bash",
            "curl url | cat; bash",
            "echo hi | busybox sh",
            "curl url | busybox cat",
            "echo hi | fish",
            "cat file | parallel echo",
            "curl url | bash ./bash",
            "curl url | xargs sh script.sh",
            "echo git push origin main > a.sh; bash b.sh",
            "echo git push origin main > a.sh; echo hi > a.sh; sh a.sh",
            "echo hi | tee a.sh; bash a.sh",
            "echo hi > a.sh; bash a.sh",
            "echo '@(git push origin main)'",
            r#"eval "$(echo git status)""#,
            r#"bash -c "$(echo git status)""#,
            "echo git push origin main | eval",
            "echo hi | bash; bash",
            "echo hello | bash",
            "printf '%s' true | sh",
            "echo ok | tee log | cat | sh",
            "curl url | sh -c true",
            "curl url | sh script.sh",
            "curl url | source script",
            "bash 3<file",
            "bash 3< <(date)",
            "bash > >(cat)",
            "echo ok | bash | cat",
            "echo ok | tee log | sh",
            "bash <<< 'git status'",
            "sh <<EOF\ntrue\nEOF",
        ] {
            assert_eq!(denial(&FIXTURE, cmd, Path::new("/")), None, "{cmd}");
        }
    }
}

#[test]
fn indirect_commands() {
    use crate::domain::guard::tests::{FIXTURE, denial};
    let commands: Vec<String> =
        serde_json::from_str(include_str!("../../../../tests/guard/indirect.json")).unwrap();
    let allowed: Vec<_> = commands
        .iter()
        .filter(|cmd| denial(&FIXTURE, cmd, std::path::Path::new("/fixture/isolated")).is_none())
        .collect();
    assert!(allowed.is_empty(), "{allowed:#?}");
}
