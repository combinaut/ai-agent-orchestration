use super::{base, shell::Stage};
use crate::domain::guard::patterns;
fn options(wrapper: &str) -> Option<&'static str> {
    match wrapper {
        "env" => Some(" -u --unset -C --chdir -S --split-string -P -a --argv0 --env0-from "),
        "builtin" | "command" | "nohup" => Some(""),
        "exec" => Some(" -a "),
        "time" => Some(" -f --format -o --output "),
        "timeout" => Some(" -k --kill-after -s --signal "),
        "nice" => Some(" -n --adjustment "),

        "sudo" => Some(
            " -u --user -g --group -C --close-from -D --chdir -R --chroot -h --host -p --prompt -r --role -t --type -T --command-timeout -U --other-user ",
        ),
        "xargs" => Some(
            " -a --arg-file -d --delimiter -E --eof -I --replace -J -L --max-lines -n --max-args -P --max-procs -R -S -s --max-chars --process-slot-var ",
        ),
        _ => None,
    }
}
pub(super) fn unwrap(stage: &mut Stage) {
    let mut words = std::mem::take(&mut stage.args).into_iter().peekable();
    while words
        .next_if(|a| {
            matches!(
                a.as_str(),
                "then" | "do" | "else" | "elif" | "if" | "while" | "until" | "!" | "{" | "}"
            )
        })
        .is_some()
    {}
    coproc(&mut words);
    let mut prefix = vec![];
    loop {
        if let Some(var) = words.next_if(|a| patterns::ASSIGNMENT.is_match(a)) {
            prefix.push(var);
            continue;
        }
        let Some(opts) = words.peek().and_then(|s| options(base(s))) else {
            break;
        };
        let name = words.next().unwrap_or_default();
        let wrapper = base(&name);

        stage.wrapper.get_or_insert_with(|| wrapper.to_owned());
        stage.xargs |= wrapper == "xargs";
        flags(&mut words, opts, wrapper, stage);
        if wrapper == "timeout" {
            words.next();
        }
    }
    stage.assign = prefix;
    stage.args = words.collect();
}
type Words = std::iter::Peekable<std::vec::IntoIter<String>>;
fn flags(words: &mut Words, opts: &str, wrapper: &str, stage: &mut Stage) {
    while let Some(flag) = words.next_if(|arg| arg.starts_with('-')) {
        if flag == "--" {
            break;
        }
        let flag = cluster(&flag, opts, wrapper);
        if wrapper == "xargs"
            && let Some(marker) = replacement(&flag, words)
        {
            stage.replacement = Some(marker);
            continue;
        }
        if wrapper == "env" && split_env(&flag, words, stage) {
            break;
        }
        if opts.split_whitespace().any(|f| flag == f) {
            words.next();
        }
    }
}
fn split_env(flag: &str, words: &mut Words, stage: &mut Stage) -> bool {
    let value = match flag {
        "-S" | "--split-string" => {
            let Some(value) = words.next() else {
                stage.unreadable();
                return true;
            };
            value
        }
        _ => {
            let Some(v) = flag
                .strip_prefix("-S")
                .or_else(|| flag.strip_prefix("--split-string="))
            else {
                return false;
            };
            v.into()
        }
    };
    let Ok(mut args) = shell_words::split(&value) else {
        stage.unreadable();
        return true;
    };
    args.extend(words.by_ref());
    *words = args.into_iter().peekable();
    true
}
pub(super) fn candidates<'a>(
    words: &'a [&'a str],
    wrapped: bool,
) -> impl Iterator<Item = &'a [&'a str]> {
    let mut plain = words
        .first()
        .is_some_and(|a| matches!(base(a), "grep" | "echo" | "printf" | "ps" | "pgrep"));
    words.iter().enumerate().filter_map(move |(i, w)| {
        let name = base(w);
        let guarded = guarded(name);
        if matches!(*w, "then" | "do" | "else" | "elif" | "{" | "}" | "!") {
            plain = false;
        }
        let argument = plain && matches!(name, "pi" | "agy");
        (i == 0 || wrapped && guarded && !argument).then_some(&words[i..])
    })
}
pub(super) fn quiet(raw: &str) -> bool {
    let invalid = &patterns::INVALID_LOOKUP;
    if invalid.is_match(raw) {
        return false;
    }
    let rest = patterns::QUIET_REDIRECT.replace_all(raw, " ");
    let lookup = &patterns::LOOKUP;
    patterns::SEPARATOR
        .split(&rest)
        .all(|part| lookup.is_match(part.trim()))
}

fn cluster(flag: &str, opts: &str, wrapper: &str) -> String {
    let valid = match wrapper {
        "env" => "i0v",
        "xargs" => "0oprtx",
        "time" => "apvqlhV",
        "timeout" => "fpv",
        "sudo" => "ABbEHiKknPSselNVv",
        "exec" => "cl",
        _ => "",
    };
    for (i, c) in flag.char_indices().skip(1) {
        if opts
            .split_whitespace()
            .any(|o| o.len() == 2 && o.ends_with(c))
        {
            return format!("-{}", &flag[i..]);
        }
        if !valid.contains(c) {
            break;
        }
    }
    flag.into()
}

#[test]
fn flag_clusters() {
    assert_eq!(cluster("--split-string", " -S ", "env"), "--split-string");
    assert_eq!(cluster("-S", " -S ", "env"), "-S");
    assert_eq!(cluster("--", " -- ", "env"), "--");
}

#[test]
fn agent_names_after_keywords() {
    let args = ["echo", "pi", "then", "agy"];
    assert_eq!(
        candidates(&args, true).collect::<Vec<_>>(),
        [&args[..], &args[3..]]
    );
}

fn replacement(flag: &str, words: &mut Words) -> Option<String> {
    match flag {
        "-i" => Some("{}".into()),
        "-I" | "-J" | "--replace" => words.next(),
        _ => flag
            .strip_prefix("-i")
            .or_else(|| flag.strip_prefix("-I"))
            .or_else(|| flag.strip_prefix("--replace="))
            .map(str::to_owned),
    }
}

fn coproc(words: &mut Words) {
    if words.next_if(|a| a == "coproc").is_some() {
        if words.clone().nth(1).as_deref() == Some("{") {
            words.next();
        }
        words.next_if(|a| a == "{");
    }
}

pub(super) fn guarded(name: &str) -> bool {
    matches!(
        name,
        "herdr" | "pi" | "agy" | "git" | "gh" | "pkill" | "killall" | "rg" | "find" | "fd"
    )
}
