use crate::domain::setup::Repair;
pub(super) fn cleanup(args: &[String]) -> bool {
    args == ["prune-slots"]
        || matches!(args, [kind, _, hash] if matches!(kind.as_str(), "prune" | "retire") && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(super) fn approved(args: &[String]) -> bool {
    if cleanup(args) || repair(args).is_some() {
        return true;
    }
    let Some((exe, rest)) = args.split_first() else {
        return false;
    };
    if !std::path::Path::new(exe).is_absolute() {
        return false;
    }
    let words = rest.iter().map(String::as_str).collect::<Vec<_>>();
    match words.as_slice() {
        ["update"]
        | ["update", "--handoff"]
        | [
            "install",
            "-g",
            "@openai/codex@latest" | "@anthropic-ai/claude-code@latest",
        ] => true,
        ["upgrade", "--cask" | "--formula", name] => !name.starts_with('-') && !name.contains('/'),
        _ => false,
    }
}

pub(super) fn repair(args: &[String]) -> Option<Repair> {
    let [name, id] = args else {
        return None;
    };
    if name != "setup" {
        return None;
    }
    Repair::ALL.into_iter().find(|step| step.id() == id)
}
