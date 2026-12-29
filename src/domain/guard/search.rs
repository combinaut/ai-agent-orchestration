use super::{Denial, Facts, path, reasons::SEARCH_ROOT};
use clap_lex::{ParsedArg, RawArgs};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

const RG_SHORT: &str = "efEmjgGdtTABCMr";
const RG_LONG: &str = concat!(
    "regexp file in in0 pre pre-glob dfa-size-limit encoding ",
    "engine max-bytes max-count regex-size-limit threads glob ",
    "glob-not iglob ignore-file max-depth max-filesize type ",
    "type-not type-add type-clear after-context before-context color ",
    "colors context context-separator field-context-separator ",
    "field-match-separator hostname-bin hyperlink-format max-columns ",
    "path-separator replace sort sortr generate",
);
const FD_SHORT: &str = "xXdEteSocjC";
const FD_LONG: &str = concat!(
    "and max-depth min-depth exact-depth exclude type extension ",
    "size changed-within changed-before owner format batch-size ",
    "ignore-file color ignore-contain threads max-results ",
    "base-directory path-separator search-path",
    " maxdepth mindepth change-newer-than newer changed-after ",
    "change-older-than older",
);

pub(super) fn check(f: &dyn Facts, cwd: Option<&Path>, name: &str, args: &[&str]) -> Denial {
    let raw;
    let (base, roots) = match name {
        "find" => (None, find(args)),
        "rg" | "fd" => {
            raw = RawArgs::new(args);
            paths(name, &raw)
        }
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

fn paths<'a>(name: &str, args: &'a RawArgs) -> (Option<&'a str>, Vec<&'a str>) {
    let mut cursor = args.cursor();
    let mut words = std::iter::from_fn(|| args.next(&mut cursor));
    let mut base = None;
    let mut roots = Vec::new();
    let mut positional_pattern = true;
    let mut positional = Vec::new();
    while let Some(arg) = words.next() {
        if arg.is_escape() {
            positional.extend(words.filter_map(|word| word.to_value().ok()));
            break;
        }
        let Some((key, value)) = flag(name, &arg, || words.next().map(|word| word.to_value_os()))
        else {
            positional.extend(arg.to_value().ok());
            continue;
        };
        match (name, key) {
            ("rg", "file" | "regexp" | "files") => positional_pattern = false,
            ("fd", "base-directory") => base = value,
            ("fd", "search-path") => roots.extend(value),
            ("fd", "exec" | "exec-batch") => {
                words.find(|word| word.to_value_os() == ";");
            }
            _ => {}
        }
    }
    roots.extend(positional.into_iter().skip(usize::from(positional_pattern)));
    (base, roots)
}

fn flag<'a>(
    name: &str,
    arg: &ParsedArg<'a>,
    next: impl FnOnce() -> Option<&'a OsStr>,
) -> Option<(&'a str, Option<&'a str>)> {
    let (short, long) = if name == "rg" {
        (RG_SHORT, RG_LONG)
    } else {
        (FD_SHORT, FD_LONG)
    };
    if let Some((Ok(key), attached)) = arg.to_long() {
        let value = if long.split_whitespace().any(|word| word == key) {
            attached.or_else(next)
        } else {
            attached
        };
        return Some((key, value.and_then(OsStr::to_str)));
    }
    let mut flags = arg.to_short()?;
    let Some(flag) = flags
        .by_ref()
        .filter_map(Result::ok)
        .find(|c| short.contains(*c))
    else {
        return Some(("", None));
    };
    let key = match flag {
        'e' => "regexp",
        'f' => "file",
        'C' => "base-directory",
        'x' | 'X' => "exec",
        _ => "",
    };
    Some((
        key,
        flags.next_value_os().or_else(next).and_then(OsStr::to_str),
    ))
}

#[cfg(test)]
mod tests;
