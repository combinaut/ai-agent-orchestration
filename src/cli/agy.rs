use std::{
    env,
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, ExitCode},
};

fn valid(args: &[&str]) -> bool {
    let text = |s: &str| !s.starts_with('-');
    match args {
        ["heartbeat"] | ["heartbeat", "--new-job"] => true,
        [
            "done",
            "--outcome",
            "succeeded" | "failed",
            "--report",
            report,
            "--summary",
            summary,
        ] => text(report) && text(summary),
        ["ask", "--question", q, "--options", o] => text(q) && text(o),
        ["ask", "--question", q, "--options", o, "--timeout", t] => {
            text(q)
                && text(o)
                && !t.is_empty()
                && t.bytes().all(|b| b.is_ascii_digit())
                && t.parse::<u64>().is_ok()
        }
        _ => false,
    }
}

pub(super) fn entry() -> Option<ExitCode> {
    let mut args = env::args_os();
    let exe = args.next()?;
    let path = Path::new(&exe);
    if path.file_name()? != "orch-signal-agy" {
        return None;
    }
    let args: Vec<_> = args.collect();
    let words = args.iter().map(|s| s.to_str()).collect::<Option<Vec<_>>>();
    if !path.is_absolute()
        || !path.ends_with(".local/bin/orch-signal-agy")
        || !words.is_some_and(|w| valid(&w))
    {
        eprintln!("orch-signal-agy: invalid invocation");
        return Some(ExitCode::from(super::USAGE_ERROR));
    }
    let home = path.ancestors().nth(3)?;
    let Some(mut cmd) = restricted_command(home, &args) else {
        return Some(ExitCode::FAILURE);
    };
    Some(super::report_error(ExitCode::FAILURE, cmd.exec()))
}
fn restricted_command(home: &Path, args: &[std::ffi::OsString]) -> Option<Command> {
    let mut cmd = Command::new(env::current_exe().ok()?);
    cmd.arg0("orch")
        .arg("signal")
        .args(args)
        .current_dir("/")
        .env_clear()
        .env("HOME", home)
        .env("LANG", "en_US.UTF-8")
        .env(
            "PATH",
            format!(
                "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin:{}/.local/bin",
                home.display()
            ),
        );
    for key in [
        "HERDR_ENV",
        "HERDR_TAB_ID",
        "HERDR_WORKSPACE_ID",
        "HERDR_SOCKET_PATH",
        "TMPDIR",
    ] {
        if let Some(v) = env::var_os(key) {
            cmd.env(key, v);
        }
    }
    Some(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forwarding() {
        for raw in [
            "heartbeat",
            "heartbeat --new-job",
            "ask --question q --options a,b",
            "ask --question q --options a,b --timeout 600",
            "done --outcome succeeded --report /r --summary passed",
            "done --outcome failed --report /r --summary failed",
        ] {
            forwards(&raw.split_whitespace().collect::<Vec<_>>());
        }
        forwards(&[
            "ask",
            "--question",
            "$(touch pwned); | * && >file",
            "--options",
            "a b,\"c\",'d'\nline",
        ]);
        forwards(&[
            "done",
            "--outcome",
            "failed",
            "--report",
            "/r",
            "--summary",
            "",
        ]);
    }

    fn forwards(words: &[&str]) {
        assert!(valid(words));
        let args = words
            .iter()
            .map(std::ffi::OsString::from)
            .collect::<Vec<_>>();
        let cmd = restricted_command(Path::new("/home/test"), &args).unwrap();
        assert_eq!(cmd.get_current_dir(), Some(Path::new("/")));
        assert!(
            cmd.get_args()
                .eq(std::iter::once("signal").chain(words.iter().copied()))
        );
    }

    #[test]
    fn malformed() {
        for line in [
            "",
            "list",
            "heartbeat --bad",
            "heartbeat --new-job --bad",
            "ask --question q",
            "ask --options a --question q",
            "ask --question q --options a --timeout",
            "ask --question q --options a --timeout 5 more",
            "ask --question q --bad a",
            "ask --question q --options -a",
            "done --outcome failed --report x",
            "done --report x --outcome failed --summary s",
            "done --outcome failed --report x --summary s --bad",
            "done --outcome other --report x --summary s",
            "done --outcome failed --report --bad --summary s",
        ] {
            assert!(
                !valid(&line.split_whitespace().collect::<Vec<_>>()),
                "{line}"
            );
        }
        for t in ["", "abc", "5x", "-1", "1.5"] {
            assert!(!valid(&[
                "ask",
                "--question",
                "q",
                "--options",
                "a",
                "--timeout",
                t
            ]));
        }
    }
    #[test]
    fn restricted() {
        assert!(valid(&["heartbeat", "--new-job"]));
        assert!(valid(&[
            "ask",
            "--question",
            "a",
            "--options",
            "a|b",
            "--timeout",
            "10"
        ]));
        assert!(!valid(&["ask", "--question", "-a", "--options", "x"]));
        assert!(!valid(&["answer", "q", "a"]));
        assert!(!valid(&[
            "done",
            "--outcome",
            "failed",
            "--report",
            "a",
            "--summary",
            "-a"
        ]));
    }
}
