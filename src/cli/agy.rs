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
        return Some(ExitCode::from(2));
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
