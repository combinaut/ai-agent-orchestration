use super::{Denial, Facts, path, reasons::SEARCH_ROOT};
use std::path::{Component, Path, PathBuf};

pub(super) fn check(f: &dyn Facts, cwd: &Path, name: &str, args: &[&str]) -> Denial {
    let (base, roots) = match name {
        "find" => (None, find(args)),
        "rg" | "fd" => paths(name, args),
        _ => return None,
    };
    let home = f.home();
    let broad =
        |root: &Path| root == home || matches!(root.to_str(), Some("/" | "/Users" | "/Volumes"));
    let directory = resolve(f, cwd, base.unwrap_or("."));
    let blocked = (base.is_some() || roots.is_empty()) && broad(&directory)
        || roots
            .iter()
            .any(|root| broad(&resolve(f, &directory, root)));
    blocked.then(|| SEARCH_ROOT.into())
}

fn resolve(f: &dyn Facts, cwd: &Path, word: &str) -> PathBuf {
    let (first, rest) = word.split_once('/').unwrap_or((word, ""));
    let absolute = match first {
        "$HOME" | "${HOME}" | "~" => f.home().join(rest.trim_start_matches('/')),
        _ => path(f, cwd, word),
    };
    let mut result = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                result.pop();
            }
            Component::CurDir => {}
            _ => result.push(component),
        }
    }
    result
}

fn find<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut words = args.iter().copied().peekable();
    let mut roots = Vec::new();
    while let Some(option) = words.next_if(|word| word.starts_with('-')) {
        match option {
            "-f" => roots.extend(words.next()),
            "-D" => {
                words.next();
            }
            "--" => break,
            "-H" | "-L" | "-P" => {}
            _ if option.starts_with("-O") => {}
            _ if option.len() > 1 && option[1..].chars().all(|c| "EXdxs".contains(c)) => {}
            _ => return roots,
        }
    }
    roots.extend(words.take_while(|word| !word.starts_with('-')));
    roots
}

fn paths<'a>(name: &str, args: &[&'a str]) -> (Option<&'a str>, Vec<&'a str>) {
    let mut words = args.iter().copied();
    let mut base = None;
    let mut roots = Vec::new();
    let mut positional_pattern = true;
    let mut positional = Vec::new();
    while let Some(word) = words.next() {
        if word == "--" {
            positional.extend(words);
            break;
        }
        let Some((option, value)) = option(name, word, &mut words) else {
            positional.push(word);
            continue;
        };
        match (name, option) {
            ("rg", "-e" | "-f" | "--file" | "--regexp" | "--files") => positional_pattern = false,
            ("fd", "--base-directory") => base = value,
            ("fd", "--search-path") => roots.extend(value),
            _ => {}
        }
    }
    roots.extend(positional.into_iter().skip(usize::from(positional_pattern)));
    (base, roots)
}

fn option<'a>(
    name: &str,
    word: &'a str,
    words: &mut impl Iterator<Item = &'a str>,
) -> Option<(&'a str, Option<&'a str>)> {
    if word == "-" || !word.starts_with('-') {
        return None;
    }
    if word.starts_with("--") {
        if let Some((key, value)) = word.split_once('=') {
            return Some((key, Some(value)));
        }
        let values = if name == "rg" {
            "--regexp --file --glob --iglob --type --type-not --max-count --after-context --before-context --context --threads --max-filesize --pre --pre-glob --replace --sort --sortr --type-add --color --colors --engine --path-separator"
        } else {
            "--extension --exclude --glob --type --max-depth --min-depth --size --changed-within --changed-before --owner --exec --search-path --base-directory"
        };
        let value = if values.split_whitespace().any(|key| key == word) {
            words.next()
        } else {
            None
        };
        return Some((word, value));
    }
    Some(short_option(name, word, words))
}

fn short_option<'a>(
    name: &str,
    word: &'a str,
    words: &mut impl Iterator<Item = &'a str>,
) -> (&'a str, Option<&'a str>) {
    let values = if name == "rg" {
        "efgtTmABCjdME"
    } else {
        "eEgt"
    };
    for (index, flag) in word.char_indices().skip(1) {
        if values.contains(flag) {
            let key = match flag {
                'e' => "-e",
                'f' => "-f",
                _ => word,
            };
            if index + 1 == word.len() {
                words.next();
            }
            return (key, None);
        }
    }
    (word, None)
}

#[cfg(test)]
mod tests;
