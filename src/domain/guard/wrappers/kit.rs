use super::{Words, base};

enum Payload {
    Separator,
    Skip(usize),
    OptionalProxy,
    Mise,
}

const WRAPPERS: &[(&str, &[&str], Payload)] = &[
    ("heavy-slot", &["take"], Payload::Separator),
    ("orch", &["slot", "take"], Payload::Separator),
    ("mise", &["exec"], Payload::Mise),
    ("mise", &["x"], Payload::Mise),
    ("rtk", &[], Payload::OptionalProxy),
    ("direnv", &["exec"], Payload::Skip(1)),
];

pub(super) fn unwrap(words: &mut Words) -> Option<()> {
    if !WRAPPERS
        .iter()
        .any(|(exe, _, _)| *exe == base(words.peek().map_or("", String::as_str)))
    {
        return None;
    }
    let mut rest = words.clone();
    let name = rest.next()?;
    if base(&name) == "mise" {
        skip_flags(
            &mut rest,
            &["-E", "--env", "-C", "--cd", "-j", "--jobs", "--config"],
        );
    }
    let (_, prefix, payload) = WRAPPERS.iter().find(|(exe, prefix, _)| {
        *exe == base(&name) && rest.clone().take(prefix.len()).eq(prefix.iter().copied())
    })?;
    for _ in *prefix {
        rest.next();
    }
    *words = payload_words(rest, payload)?;
    Some(())
}

fn payload_words(mut rest: Words, payload: &Payload) -> Option<Words> {
    match payload {
        Payload::Separator => {
            if !rest.any(|word| word == "--") {
                return None;
            }
        }
        Payload::Skip(count) => {
            rest.nth(count - 1);
        }
        Payload::OptionalProxy => {
            skip_flags(&mut rest, &[]);
            if rest.next_if(|word| word == "proxy").is_some() {
                skip_flags(&mut rest, &[]);
            }
        }
        Payload::Mise => {
            return mise_payload(rest);
        }
    }
    Some(rest)
}

fn skip_flags(words: &mut Words, valued: &[&str]) {
    while let Some(flag) = words.next_if(|arg| arg.starts_with('-')) {
        if flag == "--" {
            break;
        }
        if valued.contains(&flag.as_str()) {
            words.next();
        }
    }
}

fn mise_payload(mut words: Words) -> Option<Words> {
    while let Some(word) = words.next() {
        let code = match word.as_str() {
            "--" => return Some(words),
            "-c" | "--command" => words.next()?,
            _ => match word.strip_prefix("--command=") {
                Some(code) => code.to_owned(),
                None => continue,
            },
        };
        return Some(vec!["sh".into(), "-c".into(), code].into_iter().peekable());
    }
    None
}
