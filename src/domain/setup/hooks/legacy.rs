use super::{Event, Value, bash, commands};
use std::path::{Path, PathBuf};

pub(super) fn launcher(exe: &str) -> bool {
    let path = Path::new(exe);
    exe == "orch" || path.is_absolute() && path.ends_with("orch")
}

fn python(word: &str) -> bool {
    word.rsplit_once("python")
        .is_some_and(|(_, v)| v.bytes().all(|c| c.is_ascii_digit() || c == b'.'))
}

fn interpreter(words: &[String]) -> bool {
    let Some((exe, prefix)) = words.split_last() else {
        return true;
    };
    if !python(exe) {
        return false;
    }
    match prefix {
        [] => true,
        [config] if config.starts_with("ORCH_CONFIG=") => true,
        [env, options @ ..] if Path::new(env).ends_with("env") => options
            .iter()
            .all(|s| s.starts_with('-') || s.contains('=')),
        _ => false,
    }
}

pub(super) fn script(cmd: &str) -> Option<String> {
    if !cmd.contains("guard-bash.py")
        || cmd.contains("'$HOME/")
        || cmd.contains("\"~/")
        || cmd.contains("'~/")
    {
        return None;
    }
    let words = shlex::split(cmd)?;
    let (path, args) = words.split_last()?;
    let base = path.strip_suffix("/hooks/guard-bash.py")?;
    let known = matches!(base, "~/.claude" | "$HOME/.claude")
        || base.starts_with('/') && base.ends_with(".claude");
    (known && interpreter(args)).then(|| path.clone())
}

fn applies(group: &Value) -> bool {
    bash(group["matcher"].as_str().unwrap_or(""))
}

fn installed(groups: &[Value], guard: &str) -> bool {
    groups
        .iter()
        .filter_map(|g| commands(Event::Bash, g))
        .flatten()
        .any(|cmd| cmd == guard)
}

pub(in crate::domain::setup) fn prune(groups: &mut Vec<Value>, guard: Option<&str>) {
    let mut keep = guard.is_some_and(|g| !installed(groups, g));
    let obsolete =
        |cmd: &str| guard.map_or_else(|| super::codex::obsolete(cmd), |g| outdated(cmd, g));
    groups.retain_mut(|group| {
        if !applies(group) {
            return true;
        }
        let Some(hooks) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let empty = hooks.is_empty();
        hooks.retain(|hook| {
            !hook["command"].as_str().is_some_and(obsolete) || std::mem::take(&mut keep)
        });
        empty || !hooks.is_empty()
    });
}

pub(crate) fn scripts<'a>(doc: &'a Value, home: &'a Path) -> impl Iterator<Item = PathBuf> + 'a {
    doc["hooks"]["PreToolUse"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| commands(Event::Bash, g))
        .flatten()
        .filter_map(script)
        .chain(super::agy::scripts(doc))
        .map(|path| {
            if path.starts_with('/') {
                PathBuf::from(path)
            } else {
                home.join(path.split_once('/').map_or("", |(_, tail)| tail))
            }
        })
}
pub(in crate::domain::setup) fn outdated(cmd: &str, guard: &str) -> bool {
    if script(cmd).is_some() {
        return true;
    }
    if !cmd.starts_with("ORCH_CONFIG=") {
        return cmd == "orch guard";
    }
    cmd != guard
        && shlex::split(cmd).is_some_and(|args| {
            matches!(args.as_slice(), [_, exe, arg]
            if launcher(exe) && arg == "guard")
        })
}

#[test]
fn supported_guard_scripts() {
    for cmd in [
        "~/.claude/hooks/guard-bash.py",
        "$HOME/.claude/hooks/guard-bash.py",
        r#"python3 "$HOME/.claude/hooks/guard-bash.py""#,
        "/usr/bin/env -i LANG=C /usr/bin/python3.12 /home/work/.claude/hooks/guard-bash.py",
        "ORCH_CONFIG='/path with spaces' python3 ~/.claude/hooks/guard-bash.py",
        "python /home/work.claude/hooks/guard-bash.py",
    ] {
        assert!(script(cmd).is_some(), "{cmd}");
    }
    for cmd in [
        r#"python3 "~/.claude/hooks/guard-bash.py""#,
        "python3 '$HOME/.claude/hooks/guard-bash.py'",
        "ORCH_CONFIG=mine LANG=C python3 ~/.claude/hooks/guard-bash.py",
        "python3 ~/.claude/hooks/guard-bash.py custom",
        "python3 /mine/hooks/guard-bash.py",
    ] {
        assert!(script(cmd).is_none(), "{cmd}");
    }
}
