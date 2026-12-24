use super::{
    Content, Denial, Facts, base, path,
    reasons::{ATTR, FILE_NONREGULAR, FILE_TOO_LARGE, GITHUB_WRITE_OPTION, PUSH},
};
use crate::domain::guard::patterns;
use std::path::Path;
fn bad(text: &str) -> bool {
    patterns::ATTRIBUTION.is_match(text)
}
pub(super) fn fallback(raw: &str) -> Denial {
    if patterns::PUSH_COMMAND.is_match(raw) {
        return Some(PUSH.into());
    }
    (bad(raw) && patterns::MESSAGE_COMMAND.is_match(raw)).then(|| ATTR.into())
}
pub(super) fn github(f: &dyn Facts, cwd: &Path, w: &[&str], raw: &str) -> Denial {
    let (exe, args) = w.split_first()?;
    let mut args = match base(exe) {
        "gh" | "github-write" | "github_write.py" => args,
        "orch" if args.starts_with(&["github", "write"]) => &args[2..],
        name if name.starts_with("python") => match python(args) {
            Ok(rest) => rest,
            Err(true) => return Some(GITHUB_WRITE_OPTION.into()),
            Err(false) => return None,
        },
        _ => return None,
    };
    let wrapper = base(exe) != "gh";
    while let Some((flag, tail)) = args.split_first().filter(|(s, _)| s.starts_with('-')) {
        let name = flag.split('=').next()?;
        if wrapper && name != "--timeout" {
            return github_option(exe, args);
        }
        args = if matches!(*flag, "-R" | "--repo" | "--hostname" | "--timeout") {
            tail.get(1..)?
        } else {
            tail
        };
    }
    message(f, cwd, args, raw)
}
fn github_option(exe: &str, args: &[&str]) -> Denial {
    let help = matches!(base(exe), "orch" | "github-write") && matches!(args, ["-h" | "--help"]);
    (!help).then(|| GITHUB_WRITE_OPTION.into())
}
fn python<'a>(args: &'a [&str]) -> Result<&'a [&'a str], bool> {
    let mut words = args.iter().copied();
    while let Some(a) = words.next() {
        if base(a) == "github_write.py" {
            return Ok(&args[args.len() - words.len()..]);
        }
        if !a.starts_with('-') || patterns::PYTHON_CODE.is_match(a) {
            return Err(false);
        }
        if a == "--check-hash-based-pycs" || patterns::PYTHON_VALUE.is_match(a) {
            words.next();
            continue;
        }
        if a != "--" && !patterns::PYTHON_FLAGS.is_match(a) {
            return Err(words.any(|a| base(a) == "github_write.py"));
        }
    }
    Err(false)
}
fn values<'a>(args: &[&'a str], flags: &[&str]) -> Vec<&'a str> {
    args.iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let (name, v) = a.split_once('=').unwrap_or((a, ""));
            if flags.contains(&name) {
                return a
                    .contains('=')
                    .then_some(v)
                    .or_else(|| args.get(i + 1).copied());
            }
            if !a.starts_with('-') || a.starts_with("--") {
                return None;
            }
            let pos = a
                .char_indices()
                .find(|(_, c)| flags.iter().any(|s| s.len() == 2 && s.ends_with(*c)))?
                .0;
            if pos + 1 == a.len() {
                args.get(i + 1).copied()
            } else {
                Some(&a[pos + 1..])
            }
        })
        .collect()
}
fn resource(args: &[&str]) -> bool {
    let method = values(args, &["-X", "--method"]);
    let write = method
        .last()
        .is_none_or(|s| matches!(s.to_ascii_uppercase().as_str(), "POST" | "PATCH" | "PUT"));
    write
        && args
            .iter()
            .any(|a| *a == "graphql" || patterns::RESOURCE.is_match(a))
}
fn fields<'a>(args: &[&'a str], graphql: bool) -> Vec<&'a str> {
    values(args, &["-f", "-F", "--raw-field", "--field"])
        .into_iter()
        .filter_map(|a| a.split_once('='))
        .filter(|(k, _)| graphql || matches!(*k, "body" | "title"))
        .map(|(_, v)| v)
        .collect()
}
pub(super) fn message(f: &dyn Facts, cwd: &Path, args: &[&str], raw: &str) -> Denial {
    let graphql = endpoint(args) == Some("graphql");
    let mut files = match args {
        ["commit", ..] => values(args, &["-F", "--file"]),
        ["pr", "edit" | "merge" | "create", ..] => values(args, &["-F", "--body-file"]),
        ["api", ..] if resource(args) => values(args, &["--input"]),
        _ => return None,
    };
    if args[0] == "api" {
        files.extend(
            fields(args, graphql)
                .into_iter()
                .filter_map(|s| s.strip_prefix('@')),
        );
    }
    let mut update = !graphql || raw.contains("updatePullRequest");
    let mut found = super::shell::command(raw).iter().any(suspicious);
    for name in files {
        let text = match read(f, cwd, name) {
            Ok(v) => v,
            Err(reason) => return Some(reason.into()),
        };
        update |= text.contains("updatePullRequest");
        found |= bad(&text);
    }
    (update && found).then(|| ATTR.into())
}
fn endpoint<'a>(args: &[&'a str]) -> Option<&'a str> {
    let start = args.iter().position(|a| *a == "api")?;
    let mut it = args[start + 1..].iter().copied();
    while let Some(a) = it.next() {
        if matches!(
            a,
            "-X" | "--method"
                | "-H"
                | "--header"
                | "-f"
                | "--raw-field"
                | "-F"
                | "--field"
                | "--input"
                | "-q"
                | "--jq"
                | "-t"
                | "--template"
                | "--hostname"
                | "-p"
                | "--preview"
                | "--cache"
        ) {
            it.next();
        } else if !a.starts_with('-') {
            return Some(a);
        }
    }
    None
}
fn suspicious(s: &super::shell::Stage) -> bool {
    let args = s.words();
    let api = endpoint(&args)
        .unwrap_or_default()
        .split('?')
        .next()
        .unwrap_or_default();
    let comment = patterns::COMMENT.is_match(api)
        || api == "graphql" && !args.iter().any(|a| a.contains("updatePullRequest"));
    let gh = matches!(s.name(), "gh" | "github-write" | "github_write.py")
        || (s.name() == "orch" && matches!(args.as_slice(), [_, "github", "write", ..]))
        || s.name().starts_with("python");
    if gh
        && (comment
            || args
                .windows(2)
                .any(|w| matches!(w, ["pr", "comment" | "review"] | ["issue", "comment"])))
    {
        return false;
    }
    bad(&args.join(" "))
        || s.doc.as_ref().is_some_and(|doc| bad(&doc.body))
        || s.redirects.iter().any(|(_, v)| bad(v))
}
fn read(f: &dyn Facts, cwd: &Path, name: &str) -> Result<String, &'static str> {
    if matches!(name, "-" | "/dev/stdin" | "/dev/fd/0") {
        return Ok(String::new());
    }
    match f.file(&path(f, cwd, name), 1_048_577) {
        Content::Missing => Ok(String::new()),
        Content::Special => Err(FILE_NONREGULAR),
        Content::Text(s) if s.len() > 1_048_576 => Err(FILE_TOO_LARGE),
        Content::Text(s) => Ok(s),
    }
}
