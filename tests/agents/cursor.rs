use super::super::start::cursor_bin;
use super::{Path, Result, launch, ok, refused};
pub(super) fn check(home: &Path) -> Result {
    refuses_wrong_cursor_link(home)?;
    for layout in ["versions/1.0", "Caskroom/cursor-cli/1.0/dist-package"] {
        let root = tempfile::tempdir_in(home)?;
        let bin = cursor_bin(root.path(), layout)?;
        starts_with_models(home, &bin)?;
    }
    refusals(home)
}

fn starts_with_models(home: &Path, bin: &Path) -> Result {
    for tier in ["worker", "smart"] {
        let mut cmd = launch(home, "cursor", tier)?;
        cmd.env("PATH", bin)
            .env("ORCH_CURSOR_SMART_MODEL", "smart")
            .env("ORCH_PROVIDERS", "");
        let prefix = "agent start fix-login-bug --kind cursor --pane p -- --model";
        assert_eq!(ok(cmd.output()?)?, format!("{prefix} smart --trust\n"));
        cmd.env("ORCH_CURSOR_WORKER_MODEL", "worker");
        assert_eq!(ok(cmd.output()?)?, format!("{prefix} {tier} --trust\n"));
        assert_eq!(
            ok(cmd.arg("--no-trust").output()?)?,
            format!("{prefix} {tier}\n")
        );
    }
    Ok(())
}

fn refusals(home: &Path) -> Result {
    for args in [
        &["--sandbox", "disabled"][..],
        &["--model=x"],
        &["--model"],
        &["-f"],
        &["--force"],
        &["--yolo"],
        &["--resume"],
        &["--continue"],
        &["-pf"],
        &["-fw"],
        &["--approve-mcps"],
        &["--print"],
        &["--workspace"],
        &["--plugin-dir"],
        &["--unknown"],
        &["--no-trust", "--no-trust"],
        &["--no-trust", "--yolo"],
        &["--no-trust", "-pf"],
        &["--trust"],
        &["--no-trust", "--model"],
        &["--no-trust", "--trust"],
    ] {
        refused(
            launch(home, "cursor", "worker")?
                .env("ORCH_CURSOR_WORKER_MODEL", "m")
                .args(args),
            2,
            "except --no-trust",
        )?;
    }
    Ok(())
}

fn refuses_wrong_cursor_link(home: &Path) -> Result {
    let bin = tempfile::tempdir()?;
    let mut cmd = launch(home, "cursor", "worker")?;
    cmd.env("ORCH_CURSOR_WORKER_MODEL", "m")
        .env("PATH", bin.path());
    super::symlink(std::env::current_exe()?, bin.path().join("cursor-agent"))?;
    refused(&mut cmd, 1, "cursor-agent update --channel cursor")
}
