use super::{Result, cmd, env, fs, json, ok, verify_launch};
use serde_json::Value;

pub(super) fn fake(words: &[&str]) -> Value {
    match words {
        ["agent", "get", "w2:p1"] => json!({}),
        ["agent", "start", args @ ..] => {
            verify_launch(args);
            start();
            json!({})
        }
        [
            "pane",
            "read",
            "w2:p1",
            "--source",
            "visible",
            "--format",
            "text",
        ] => screen(),
        _ => panic!("{words:?}"),
    }
}

fn start() {
    let Ok(case) = env::var("FAIL_START") else {
        return;
    };
    let code = if case == "refused" {
        "invalid_request"
    } else {
        "agent_not_ready"
    };
    eprintln!(
        "{}",
        json!({"error":{"code":code,"message":"Herdr could not start the agent"}})
    );
    std::process::exit(1);
}

fn screen() -> ! {
    if env::var("FAIL_START").as_deref() == Ok("trust") {
        println!(" │ Trust this folder?\n │ ❯ No, exit");
    } else {
        println!("Sign in to Claude");
    }
    std::process::exit(0)
}

pub(super) fn checks() -> Result {
    check("trust", true)?;
    check("login", false)?;
    check("refused", false)
}

fn check(case: &str, trust: bool) -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path().canonicalize()?;
    let out = cmd(&home)?
        .args(["start", "go"])
        .env("ORCH_ARCHITECT_EFFORT", "high")
        .env("FAIL_START", case)
        .output()?;
    let calls = fs::read_to_string(home.join("calls"))?;
    assert_eq!(calls.contains("pane read w2:p1"), case != "refused");
    assert_eq!(calls.ends_with("pane close w2:p1\n"), !trust);
    if trust {
        assert_eq!(
            ok(out)?,
            format!(
                "Pane w2:p1: Claude asks whether you trust {}. Answer in that window to continue.\n",
                home.display()
            )
        );
    } else {
        assert_eq!(out.status.code(), Some(1));
        assert!(String::from_utf8(out.stderr)?.contains("Herdr could not start the agent"));
    }
    Ok(())
}
