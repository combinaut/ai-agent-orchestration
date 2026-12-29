use super::{Output, Path, Result, cmd, ok};

pub(super) fn checks(home: &Path) -> Result {
    let output = cmd(home)?
        .env("ORCH_ARCHITECT_NAME_FORMAT", ">>{name}")
        .env("ORCH_ARCHITECT_NAME_SEPARATOR", "/")
        .args([
            "names",
            "ai-setup",
            "--live-session",
            "Architect::AI::Setup",
        ])
        .output()?;
    assert_eq!(ok(output)?, "ai-setup >>AI/Setup\n");
    let output = cmd(home)?
        .env("ORCH_ARCHITECT_NAME_FORMAT", "{name}")
        .args([
            "names",
            "ai-setup",
            "--live-session",
            "Architect::AI::Setup",
        ])
        .output()?;
    assert_eq!(ok(output)?, "ai-setup AI::Setup\n");
    changed_format(home)
}

fn changed_format(home: &Path) -> Result {
    let recycle = |role: &str, name: &str, title: &str, session: &str| -> Result<Output> {
        Ok(cmd(home)?
            .env("ORCH_ARCHITECT_NAME_FORMAT", "A.{name}")
            .env("ORCH_ARCHITECT_NAME_SEPARATOR", ".")
            .env("LIVE_ROLE", role)
            .env("LIVE_NAME", name)
            .env("LIVE_TITLE", title)
            .args(["names", "Agent::Tooling", "--live-session", session])
            .output()?)
    };
    let live = ">>Agent/Tooling";
    let agent = "agent-tooling";
    assert_eq!(
        ok(recycle("architect", agent, live, live)?)?,
        "agent-tooling A.Agent.Tooling\n"
    );
    for (role, name, title, session) in [
        ("", agent, live, live),
        ("architect", "agent-other", live, live),
        ("architect", agent, ">>Agent/Other", live),
        ("architect", agent, "", ""),
        ("architect", agent, "A.Agent.Other", "A.Agent.Other"),
    ] {
        let output = recycle(role, name, title, session)?;
        assert!(!output.status.success(), "{role} {name} {title}");
        assert!(String::from_utf8(output.stderr)?.contains("does not match area"));
    }
    Ok(())
}
