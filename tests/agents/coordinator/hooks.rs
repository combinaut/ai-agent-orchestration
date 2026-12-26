#[path = "hooks/restore.rs"]
mod restore;
use super::*;
pub(super) use restore::restored_chat;
use std::io::Write;
pub(super) fn question_hook() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let sessions = home.join(".claude/sessions");
    fs::create_dir_all(&sessions)?;
    let file = sessions.join(format!("{}.json", std::process::id()));
    fs::write(&file, json!({"sessionId":"sid","startedAt":1}).to_string())?;
    let mut agent = worker(home)?;
    agent.env("START_CASE", "question").arg("agents");
    let hook = |event: &str| question(home, event);
    fs::create_dir(home.join("status"))?;
    hook("PreToolUse")?;
    check_repair(home, &mut agent)?;
    hook("PreToolUse")?;
    check_todo(home)?;
    for end in [
        "PostToolUse",
        "PostToolUseFailure",
        "Stop",
        "SessionStart",
        "SessionEnd",
    ] {
        hook("PreToolUse")?;
        assert!(ok(agent.output()?)?.contains("blocked"));
        hook(end)?;
        assert!(ok(agent.output()?)?.contains("idle"));
    }
    check_cancel(home, &mut agent)?;
    hook("PreToolUse")?;
    fs::remove_file(file)?;
    assert!(ok(agent.output()?)?.contains("idle"));
    check_new_session(home)
}

fn check_new_session(home: &Path) -> Result {
    let record = home.join(".orch/state/questions/p.json");
    assert!(record.exists());
    send_hook(home, "new", "SessionStart")?;
    assert!(!record.exists());
    Ok(())
}

fn check_todo(home: &Path) -> Result {
    let live = todo(home)?;
    assert!(live.contains("Which fruit?"));
    assert_eq!(todo_command(home, false)?, live);
    let status = home.join("status/workspace-w2.md");
    fs::write(&status, "## Waits on the user\n- Which fruit? -> fruit\n")?;
    let both = todo(home)?;
    assert_eq!(both.matches("Which fruit?").count(), 2);
    assert_eq!(todo_command(home, false)?, both);
    assert!(live.contains("Enter to answer in the pane"));
    let mut agent = worker(home)?;
    agent.env("START_CASE", "question").arg("agents");
    check_cancel(home, &mut agent)?;
    let remaining = todo(home)?;
    assert!(remaining.contains("Which fruit? -> fruit"));
    assert!(!remaining.contains("Enter to answer in the pane"));
    assert_eq!(todo_command(home, false)?, remaining);
    fs::remove_file(home.join("cancelled"))?;
    fs::remove_file(status)?;
    Ok(())
}

fn check_repair(home: &Path, agent: &mut std::process::Command) -> Result {
    let mut repair = worker(home)?;
    repair
        .env("START_CASE", "question")
        .args(["repair-remote-control", "p"]);
    assert_eq!(repair.output()?.status.code(), Some(3));
    assert!(!home.join("sent").exists());
    check_cancel(home, agent)?;
    fs::write(home.join("race"), "")?;
    assert_eq!(repair.output()?.status.code(), Some(3));
    assert!(!home.join("sent").exists());
    fs::remove_file(home.join("race"))?;
    fs::remove_file(home.join(".orch/state/questions/p.json"))?;
    ok(repair.output()?)?;
    assert!(home.join("sent").exists());
    fs::remove_file(home.join("cancelled"))?;
    Ok(())
}

fn question_frame(home: &Path) {
    if home.join("race").exists() {
        fs::write(home.join(".orch/state/questions/p.json"), "{}").unwrap();
    }
    if home.join("cancelled").exists() {
        println!("───\n❯\n───");
    } else {
        println!("Ask · Which fruit?");
    }
}
fn todo(home: &Path) -> Result<String> {
    todo_command(home, true)
}

fn todo_command(home: &Path, watch: bool) -> Result<String> {
    let mut cmd = worker(home)?;
    cmd.env("START_CASE", "question")
        .env("ORCH_USER_TODO_STATUS_DIR", home.join("status"))
        .env("ORCH_USER_TODO_OUTPUT", home.join("output"))
        .env("ORCH_USER_TODO_STATE", home.join("state"));
    if watch {
        cmd.args(["watch", "todo", "--once", "--state-dir"])
            .arg(home.join("watch"));
    } else {
        cmd.arg("todo");
    }
    ok(cmd.output()?)?;
    Ok(fs::read_to_string(home.join("output"))?)
}

fn question(home: &Path, event: &str) -> Result {
    send_hook(home, "sid", event)
}

fn send_hook(home: &Path, session: &str, event: &str) -> Result {
    let mut child = worker(home)?
        .arg("claude-event")
        .env("HERDR_PANE_ID", "p")
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    write!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"session_id":session,"hook_event_name":event,"tool_name":"AskUserQuestion","tool_use_id":"tool1","tool_input":{"questions":[{"question":"Which fruit?"}]}})
    )?;
    assert!(child.wait()?.success());
    Ok(())
}

fn check_cancel(home: &Path, agent: &mut std::process::Command) -> Result {
    question(home, "PreToolUse")?;
    let question = home.join(".orch/state/questions/p.json");
    fs::File::open(question)?
        .set_times(fs::FileTimes::new().set_modified(std::time::SystemTime::UNIX_EPOCH))?;
    assert!(ok(agent.output()?)?.contains("blocked"));
    fs::write(home.join("cancelled"), "")?;
    assert!(ok(agent.output()?)?.contains("idle"));
    Ok(())
}

pub(super) fn read_frame(words: &[&str], case: &str, home: &Path) {
    match words {
        ["pane", "read", "t", ..] => {
            println!("user@host ~ %");
        }
        ["pane", "read", "p", ..] if case == "question" => {
            question_frame(home);
        }
        ["pane", "read", "p", ..] if case == "resume" => {
            if home.join("draft").exists() {
                fs::write(home.join("read-draft"), "").unwrap();
                println!("───\n❯ draft\n───");
            } else {
                println!("───\n❯\n───");
            }
        }
        ["pane", "read", "p" | "n", ..] => {
            println!("{}", prompt(case));
        }
        _ => panic!("{words:?}"),
    }
}
