use super::{Context, DoneCheck, Exec};
use subprocess::Redirection;

pub(super) fn check_gh(ctx: &Context) -> DoneCheck {
    if which::which("gh").is_err() {
        return DoneCheck::bad(
            "Watchers cannot reach GitHub",
            if cfg!(target_os = "macos") {
                "Run `brew install gh` and `gh auth login`."
            } else {
                "Run `sudo apt-get install gh` and `gh auth login`."
            },
        );
    }
    if ctx.run(Exec::cmd("gh").args(["auth", "status"])).is_ok() {
        DoneCheck::good("Watchers can reach GitHub")
    } else {
        DoneCheck::pending("GitHub: not signed in yet, the PR watchers need it. Enter signs you in")
    }
}

pub(super) fn check_one_tool(ctx: &Context, id: &str, name: &str) -> DoneCheck {
    let (program, args): (&str, &[&str]) = match id {
        "claude" => ("claude", &["auth", "status"]),
        "codex" => ("codex", &["login", "status"]),
        _ => ("agy", &["usage", "--json"]),
    };
    let command = Exec::cmd(program).args(args).stdin(Redirection::Null);
    if ctx
        .probes
        .run(command, crate::external::setup::child::LIMIT)
        .is_ok_and(|output| output.status.success())
    {
        DoneCheck::good(format!("{name} signed in"))
    } else {
        DoneCheck::pending(format!("{name}: sign-in needed"))
    }
}
