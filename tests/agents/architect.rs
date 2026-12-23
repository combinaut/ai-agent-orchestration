use super::{Command, Path, Result, fs, json, ok, start::worker};

pub(super) fn fake(words: &[&str]) -> serde_json::Value {
    match words {
        ["agent", "list"] => json!({"agents":[
            {"name":"coordinator","workspace_id":"w1","tokens":{"role":"coordinator"}},
            {"name":"arch-go-test","pane_id":"w3:p2","tokens":{"role":"architect"},
             "terminal_title_stripped":"Architect::Go-Test"}
        ]}),
        ["workspace", "create", ..] => json!({
            "workspace":{"workspace_id":"w2"},
            "tab":{"tab_id":"w2:t1"},
            "root_pane":{"pane_id":"w2:p1"}
        }),
        ["tab", "create", ..] => json!({
            "tab":{"tab_id":"w4:t2"},"root_pane":{"pane_id":"w4:p2"}
        }),
        ["tab" | "workspace", "rename", ..] | ["pane" | "workspace", "report-metadata", ..] => {
            json!({})
        }
        ["agent", "start", args @ ..] => {
            verify_launch(args);
            json!({})
        }
        _ => panic!("{words:?}"),
    }
}

fn verify_launch(args: &[&str]) {
    let (prompt, flags) = args.split_last().unwrap();
    match args[0] {
        "go" => {
            assert_eq!(
                flags.join(" "),
                "go --kind claude --pane w2:p1 -- --model opus --effort high --name Architect::Go --remote-control Architect::Go"
            );
            verify_prompt(prompt, "go", "w2");
        }
        "ai-tooling" => {
            assert_eq!(
                flags.join(" "),
                "ai-tooling --kind claude --pane w4:p2 -- --model opus --name Architect::AI::Tooling"
            );
            verify_prompt(prompt, "AI::tooling", "w4");
        }
        _ => panic!("{args:?}"),
    }
}

fn verify_prompt(prompt: &str, area: &str, workspace: &str) {
    assert_eq!(
        prompt.lines().next(),
        Some(format!("/architect {area}").as_str())
    );
    assert!(prompt.lines().any(|line| line == format!(
        "orch bind-self --output ~/.claude/coordinator/watchers/bindings/architect-{workspace}.json"
    )));
}

fn cmd(home: &Path) -> Result<Command> {
    let mut cmd = worker(home)?;
    cmd.arg("architect")
        .current_dir(home)
        .env("ARCHITECT_CASE", "yes")
        .env("HERDR_MARK", home.join("calls"))
        .env("ORCH_ARCHITECT_MODEL", "opus");
    Ok(cmd)
}

pub(super) fn checks() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    check_start(home)?;
    check_names(home)?;
    duplicate(home)
}

fn check_start(home: &Path) -> Result {
    let output = ok(cmd(home)?
        .args(["start", "go"])
        .env("ORCH_ARCHITECT_EFFORT", "high")
        .output()?)?;
    assert_eq!(output, "PANE w2:p1 SESSION Architect::Go\n");
    let output = ok(cmd(home)?
        .args(["start", "AI::tooling", "--workspace", "w4", "--cwd"])
        .arg(home.canonicalize()?)
        .env("ORCH_REMOTE_CONTROL_ARCHITECTS", "0")
        .output()?)?;
    assert_eq!(output, "PANE w4:p2 SESSION Architect::AI::Tooling\n");
    let log = fs::read_to_string(home.join("calls"))?;
    for call in [
        "workspace create --label Go",
        "tab rename w2:t1 Architect::Go",
        "workspace rename w4 AI::Tooling",
        "tab create --workspace w4 --label Architect::AI::Tooling",
        "pane report-metadata w2:p1 --source orchestrate --token role=architect",
        "pane report-metadata w4:p2 --source orchestrate --token role=architect",
        "workspace report-metadata w2 --source orchestrate --token owner=w1",
        "workspace report-metadata w4 --source orchestrate --token owner=w1",
    ] {
        assert!(log.contains(call), "{call}");
    }
    Ok(())
}

fn check_names(home: &Path) -> Result {
    for (input, expected) in [
        ("Go", "go Architect::Go\n"),
        ("Go::Test", "go-test Architect::Go::Test\n"),
        ("go-test", "go-test Architect::Go::Test\n"),
        ("GO_Test", "go-test Architect::GO::Test\n"),
        ("go Test", "go-test Architect::Go::Test\n"),
        ("AI::Setup", "ai-setup Architect::AI::Setup\n"),
        (
            "QA::Automation",
            "qa-automation Architect::QA::Automation\n",
        ),
        ("OneTrust", "onetrust Architect::OneTrust\n"),
    ] {
        assert_eq!(ok(cmd(home)?.args(["names", input]).output()?)?, expected);
    }
    let output = cmd(home)?
        .args([
            "names",
            "ai-setup",
            "--live-session",
            "Architect::AI::Setup",
        ])
        .output()?;
    assert_eq!(ok(output)?, "ai-setup Architect::AI::Setup\n");
    Ok(())
}

fn duplicate(home: &Path) -> Result {
    let log = home.join("calls");
    fs::write(&log, "")?;
    let out = cmd(home)?.args(["start", "Go::Test"]).output()?;
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8(out.stderr)?.contains("pane w3:p2"));
    assert_eq!(fs::read_to_string(log)?, "agent list\n");
    Ok(())
}
