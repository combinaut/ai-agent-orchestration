use super::{Words, base};

enum Payload {
    Separator,
    Skip(usize),
    OptionalProxy,
}

const WRAPPERS: &[(&str, &[&str], Payload)] = &[
    ("heavy-slot", &["take"], Payload::Separator),
    ("orch", &["slot", "take"], Payload::Separator),
    ("mise", &["exec"], Payload::Separator),
    ("mise", &["x"], Payload::Separator),
    ("rtk", &[], Payload::OptionalProxy),
    ("direnv", &["exec"], Payload::Skip(1)),
];

pub(super) fn unwrap(words: &mut Words) -> Option<&'static str> {
    if !WRAPPERS
        .iter()
        .any(|(exe, _, _)| *exe == base(words.peek().map_or("", String::as_str)))
    {
        return None;
    }
    let mut rest = words.clone();
    let name = rest.next()?;
    let (wrapper, prefix, payload) = WRAPPERS.iter().find(|(exe, prefix, _)| {
        *exe == base(&name) && rest.clone().take(prefix.len()).eq(prefix.iter().copied())
    })?;
    for _ in *prefix {
        rest.next();
    }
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
            rest.next_if(|word| word == "proxy");
        }
    }
    *words = rest;
    Some(wrapper)
}
