use super::{Stage, download, input::Input};

enum Source<'a> {
    Stdin,
    Expression(&'a str),
    File(&'a str),
}

fn parse(stage: &Stage) -> Option<(Source<'_>, usize)> {
    let expression = match stage.name() {
        "python" | "python3" => "-c",
        "perl" | "ruby" | "node" => "-e",
        _ => return None,
    };
    let mut args = stage.args.iter().skip(1).map(String::as_str);
    let mut source = Source::Stdin;
    while let Some(arg) = args.next() {
        source = match arg {
            "--" => operand(args.next()),
            "-m" if expression == "-c" => return None,
            "--eval" => Source::Expression(args.next()?),
            value if value == expression => Source::Expression(args.next()?),
            value if value != "-" && value.starts_with('-') => continue,
            value => operand(Some(value)),
        };
        break;
    }
    Some((source, stage.args.len() - args.len()))
}

fn operand(arg: Option<&str>) -> Source<'_> {
    match arg {
        None | Some("-" | "/dev/stdin" | "/dev/fd/0") => Source::Stdin,
        Some(path) => Source::File(path),
    }
}

pub(in crate::domain::guard) fn reads_stdin(stage: &Stage) -> bool {
    matches!(parse(stage), Some((Source::Stdin, _)))
}

impl Stage {
    pub(in crate::domain::guard) fn interpreter_arguments(&self) -> Option<usize> {
        Some(parse(self)?.1)
    }

    pub(in crate::domain::guard) fn interpreter_file(&self) -> Option<&str> {
        match parse(self)?.0 {
            Source::File(path) => Some(path),
            _ => None,
        }
    }
}

pub(super) fn receive(stage: &mut Stage, input: &Input) {
    let url = match (parse(stage).map(|(source, _)| source), input) {
        (Some(Source::Stdin), Input::Download(url)) => Some(url.clone()),
        (Some(Source::Expression(code)), _) => download::substitution(stage, code),
        _ => None,
    };
    if let Some(url) = url {
        stage.download = Some(url);
        stage.stdin_script.extend(stage.arguments());
    }
}
