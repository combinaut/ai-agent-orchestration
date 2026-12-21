use super::{
    Denial, Scan,
    reasons::{AGY, CODEX, CURSOR, PANE_TOO_LARGE, PI},
};
use std::path::Path;
impl Scan<'_> {
    pub(super) fn agent(
        &mut self,
        name: &str,
        args: &[&str],
        cwd: &Path,
        depth: u8,
        strict: bool,
    ) -> Denial {
        match (name, args) {
            ("herdr", _) => self.herdr(args, cwd, depth),
            ("agy", _) => agy(args).then(|| AGY.into()),
            ("cursor", ["agent", rest @ ..]) => (!info(rest)).then(|| CURSOR.into()),
            ("cursor-agent" | "agent", _) => (!info(args)).then(|| CURSOR.into()),
            ("pi", _) => (!info(args)
                && (strict
                    || deep(args)
                    || !args
                        .iter()
                        .any(|a| matches!(a.split('=').next(), Some("--model" | "--provider")))))
            .then(|| PI.into()),
            _ => None,
        }
    }
    fn herdr(&mut self, mut args: &[&str], cwd: &Path, depth: u8) -> Denial {
        while let Some((flag, tail)) = args
            .split_first()
            .filter(|(a, _)| a.starts_with(['-', '$', '`']))
        {
            args = if matches!(
                *flag,
                "--machine" | "--remote" | "--remote-keybindings" | "--session" | "--socket"
            ) {
                tail.get(1..)?
            } else {
                tail
            };
        }
        match args {
            ["agent", "start", rest @ ..] => start(rest),
            ["pane", "run" | "send-text", _, rest @ ..] => self.pane(rest, cwd, depth),
            ["agent", "prompt", _, rest @ ..] => prompt(&text(rest), true),
            _ => None,
        }
    }
    fn pane(&mut self, args: &[&str], cwd: &Path, depth: u8) -> Denial {
        let value = text(args);
        let reason = prompt(&value, false).or_else(|| self.check(&value, cwd, depth + 1, true));
        if reason.is_some() || depth >= 3 {
            return reason;
        }
        let body = value
            .trim_start()
            .strip_prefix("$(")
            .and_then(|v| v.split_once(')').map(|p| p.0))
            .or_else(|| value.trim().strip_prefix('`')?.strip_suffix('`'))?;
        let stages = super::shell::parse(body)?;
        stages.iter().find_map(|s| {
            let readings = super::scripts::printed(s)?;
            if readings.iter().any(|s| s.len() > 65536) {
                return Some(PANE_TOO_LARGE.into());
            }
            readings
                .iter()
                .find_map(|v| self.check(v, cwd, depth + 1, true))
        })
    }
}
fn text(args: &[&str]) -> String {
    args.strip_prefix(&["--"]).unwrap_or(args).join(" ")
}
fn prompt(s: &str, agent: bool) -> Denial {
    if pattern!(r"(?i)^\s*/(?:model|models|scoped-models|settings)\b").is_match(s) {
        return Some(PI.into());
    }
    (agent && s.split_whitespace().next() == Some("agy")).then(|| AGY.into())
}
fn agy(args: &[&str]) -> bool {
    !matches!(
        args.first(),
        Some(&"--version" | &"--help" | &"-h" | &"help" | &"models")
    ) || args.iter().any(|s| {
        pattern!(r"^-+(?:dangerously-skip-permissions|remote-agent|remote-control)(?:=|$)")
            .is_match(s)
    })
}
fn info(args: &[&str]) -> bool {
    matches!(
        args.first(),
        Some(&"--list-models" | &"--help" | &"-h" | &"--version" | &"-v")
    )
}
fn deep(args: &[&str]) -> bool {
    args.iter()
        .any(|a| a.to_ascii_lowercase().contains("deepseek"))
}
fn check_name(args: &[&str]) -> Denial {
    let mut iter = args.iter().copied().take_while(|s| *s != "--");
    while let Some(a) = iter.next() {
        if matches!(a, "--kind" | "--pane" | "--timeout") {
            iter.next();
            continue;
        }
        if a.starts_with('-') {
            continue;
        }
        if a.to_ascii_lowercase().contains("architect") {
            return Some("Herdr agent names cannot contain 'architect'; choose a job name.".into());
        }
        break;
    }
    None
}
fn start(args: &[&str]) -> Denial {
    if let Some(r) = check_name(args) {
        return Some(r);
    }
    let kinds: Vec<_> = args
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            if *a == "--kind" {
                args.get(i + 1).copied()
            } else {
                a.strip_prefix("--kind=")
            }
        })
        .map(|v| v.trim().to_ascii_lowercase())
        .collect();
    let has = |name: &str| kinds.iter().any(|k| k == name);
    if has("cursor") {
        return Some(CURSOR.into());
    }
    if has("agy") || has("gemini") {
        return Some(AGY.into());
    }
    let agent = args.splitn(2, |s| *s == "--").nth(1).unwrap_or_default();
    if has("codex") && (widened(agent) || agent.iter().any(|s| s.contains(['$', '`']))) {
        return Some(CODEX.into());
    }
    let risky = kinds
        .iter()
        .any(|k| k.contains(['$', '`']) || k.contains("deepseek"));
    let model = model_argument(agent);
    (has("pi") || risky || model).then(|| PI.into())
}
fn model_argument(agent: &[&str]) -> bool {
    agent.iter().enumerate().any(|(i, s)| {
        !s.starts_with("--cd=")
            && (i == 0 || !matches!(agent[i - 1], "--cd" | "-C"))
            && s.to_ascii_lowercase().contains("deepseek")
    })
}
fn widened(args: &[&str]) -> bool {
    let mut it = args.iter().copied();
    while let Some(a) = it.next() {
        let unsafe_flag = match a {
            "--cd" | "-C" | "--model" | "-m" => {
                it.next();
                false
            }
            "--disable" => it
                .next()
                .is_some_and(|s| s.to_ascii_lowercase().contains("hook")),
            "-c" | "--config" => it.next().is_some_and(key),
            _ if a.starts_with("-c") => key(&a[2..]),
            _ if a.starts_with("--config=") => key(&a[9..]),
            _ => restricted(a),
        };
        if unsafe_flag {
            return true;
        }
    }
    false
}
fn key(arg: &str) -> bool {
    let key = arg
        .trim_start_matches(['=', ' ', '\t'])
        .split('=')
        .next()
        .unwrap_or_default();
    key.split('.').any(|part| {
        pattern!(r"(?i)^(?:sandbox|approval|default_permissions|permissions|profiles|hooks)")
            .is_match(part.trim_matches([' ', '\t', '"', '\'']))
    })
}

fn restricted(a: &str) -> bool {
    pattern!(r"^(?:-[sap]|--(?:dangerously-bypass-(?:hook-trust|approvals-and-sandbox)|yolo|full-auto|approve-for-me|ask-for-approval|add-dir|sandbox|profile|disable=hook))").is_match(a)
}
