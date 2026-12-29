use super::{Denial, Facts, path, reasons::SEARCH_ROOT};
use std::path::{Component, Path, PathBuf};

const RG_SHORT: &str = "efEmjgGdtTABCMr";
const RG_LONG: &str = concat!(
    "--regexp --file --in --in0 --pre --pre-glob --dfa-size-limit --encoding ",
    "--engine --max-bytes --max-count --regex-size-limit --threads --glob ",
    "--glob-not --iglob --ignore-file --max-depth --max-filesize --type ",
    "--type-not --type-add --type-clear --after-context --before-context --color ",
    "--colors --context --context-separator --field-context-separator ",
    "--field-match-separator --hostname-bin --hyperlink-format --max-columns ",
    "--path-separator --replace --sort --sortr --generate",
);
const FD_SHORT: &str = "xXdEteSocjC";
const FD_LONG: &str = concat!(
    "--and --max-depth --min-depth --exact-depth --exclude --type --extension ",
    "--size --changed-within --changed-before --owner --format --batch-size ",
    "--ignore-file --color --ignore-contain --threads --max-results ",
    "--base-directory --path-separator --search-path",
    " --maxdepth --mindepth --change-newer-than --newer --changed-after ",
    "--change-older-than --older",
);

pub(super) fn check(f: &dyn Facts, cwd: Option<&Path>, name: &str, args: &[&str]) -> Denial {
    let (base, roots) = match name {
        "find" => (None, find(args)),
        "rg" | "fd" => paths(name, args),
        _ => return None,
    };
    let home = f.home();
    let broad =
        |root: &Path| root == home || matches!(root.to_str(), Some("/" | "/Users" | "/Volumes"));
    let directory = resolve(f, cwd.unwrap_or(Path::new("")), base.unwrap_or("."));
    let blocked = roots.is_empty() && broad(&directory)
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
            ("fd", "-C" | "--base-directory") => base = value,
            ("fd", "--search-path") => roots.extend(value),
            ("fd", "-x" | "-X" | "--exec" | "--exec-batch") => {
                words.find(|arg| *arg == ";");
            }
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
        let values = if name == "rg" { RG_LONG } else { FD_LONG };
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
    let values = if name == "rg" { RG_SHORT } else { FD_SHORT };
    let Some((index, flag)) = word
        .char_indices()
        .skip(1)
        .find(|(_, flag)| values.contains(*flag))
    else {
        return (word, None);
    };
    let attached = &word[index + 1..];
    let value = if attached.is_empty() {
        words.next()
    } else {
        Some(attached)
    };
    let key = match flag {
        'e' => "-e",
        'f' => "-f",
        'C' => "-C",
        'x' => "-x",
        'X' => "-X",
        _ => word,
    };
    (key, value)
}

#[cfg(test)]
mod tests;
