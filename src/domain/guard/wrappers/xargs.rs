use super::Words;

pub(super) fn replacement(flag: &str, words: &mut Words) -> Option<String> {
    match flag {
        "-i" => Some("{}".into()),
        "-I" | "-J" => words.next(),
        "--replace" => optional_marker(words),
        _ => flag
            .strip_prefix("-i")
            .or_else(|| flag.strip_prefix("-I"))
            .or_else(|| flag.strip_prefix("--replace="))
            .map(str::to_owned),
    }
}

fn optional_marker(words: &mut Words) -> Option<String> {
    let default = words.clone().skip(1).any(|word| word.contains("{}"));
    words
        .next_if(|word| !default || word == "{}")
        .or_else(|| Some("{}".into()))
}
