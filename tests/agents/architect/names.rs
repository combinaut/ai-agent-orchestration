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
        .env("LIVE_NAME", "ai-setup")
        .env("LIVE_TITLE", "Architect::AI::Setup")
        .args([
            "names",
            "ai-setup",
            "--live-session",
            "Architect::AI::Setup",
        ])
        .output()?;
    assert_eq!(ok(output)?, "ai-setup AI::Setup\n");
    changed_format(home)?;
    bare_recycle(home)
}

fn bare_recycle(home: &Path) -> Result {
    let mismatch = cmd(home)?
        .env("ORCH_ARCHITECT_NAME_FORMAT", "{name}")
        .env("LIVE_NAME", "agent-other")
        .env("LIVE_TITLE", "A::Agent::Tooling")
        .args([
            "names",
            "Agent::Tooling",
            "--live-session",
            "A::Agent::Tooling",
        ])
        .output()?;
    assert_eq!(mismatch.status.code(), Some(2));
    bare_names(home)
}

fn bare_names(home: &Path) -> Result {
    let output = cmd(home)?
        .env("ORCH_ARCHITECT_NAME_FORMAT", "{name}")
        .args([
            "names",
            "Architect::Tooling",
            "--live-session",
            "Architect::Tooling",
        ])
        .output()?;
    assert_eq!(ok(output)?, "architect-tooling Architect::Tooling\n");
    for (area, agent, title, separator) in [
        ("Agent::Tooling", "agent-tooling", "A::Agent::Tooling", "::"),
        ("Agent::Tooling", "agent-tooling", "A.Agent.Tooling", "."),
        (
            "Architect::Tooling",
            "architect-tooling",
            "Architect::Tooling",
            "::",
        ),
    ] {
        let output = cmd(home)?
            .env("ORCH_ARCHITECT_NAME_FORMAT", "{name}")
            .env("ORCH_ARCHITECT_NAME_SEPARATOR", separator)
            .env("LIVE_NAME", agent)
            .env("LIVE_TITLE", title)
            .args(["names", area, "--live-session", title])
            .output()?;
        assert_eq!(
            ok(output)?,
            format!("{agent} {}\n", area.replace("::", separator))
        );
    }
    Ok(())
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
    let overlap = "A.Agent.Agent.Tooling";
    assert_eq!(
        ok(recycle("architect", agent, overlap, overlap)?)?,
        "agent-tooling A.Agent.Tooling\n"
    );
    assert_eq!(
        ok(recycle("architect", agent, live, live)?)?,
        "agent-tooling A.Agent.Tooling\n"
    );
    for (role, name, title, session) in [
        ("", agent, live, live),
        ("architect", "agent-other", live, live),
        ("architect", agent, ">>Agent/Other", live),
        ("architect", agent, "", ""),
        ("architect", agent, "A.Agent.Tooling", "A.Agent.Other"),
        ("architect", "agent-other", "A.Agent.Other", "A.Agent.Other"),
    ] {
        let output = recycle(role, name, title, session)?;
        assert!(!output.status.success(), "{role} {name} {title}");
        assert!(String::from_utf8(output.stderr)?.contains("does not match area"));
    }
    Ok(())
}
