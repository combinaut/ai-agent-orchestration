use super::*;

const ITEM: &str = "workspace-w1.md\0Deploy?";

fn tool_result(stopped: bool, size: usize) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = chat(root);
    fs::write(&path, "\n".repeat(300_000)).unwrap();
    hook(root, "A");
    let typed = json!({"type":"user","sessionId":SID,"promptId":"question","promptSource":"typed","timestamp":"2027-01-01T00:00:01Z","message":{"role":"user","content":"A"}});
    let tool = json!({"type":"user","sessionId":SID,"promptId":"question","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"x".repeat(size)}]}});
    let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
    writeln!(file, "{typed}\n{tool}\n{tool}").unwrap();
    if stopped {
        event(root, "Stop", "");
    }
    run(root, "todo");
    let state = review::read(root);
    assert!(state["review"]["holds"][ITEM].is_number());
    assert_eq!(state["review"]["chat_ready"][ITEM], stopped);
}

#[test]
fn tool_results_share_the_typed_prompt_id() {
    tool_result(false, 10);
    tool_result(true, 10);
}

#[test]
fn large_tool_output_keeps_the_owner_source() {
    tool_result(true, 1_100_000);
}

#[test]
fn queued_human_messages_without_submit_hold_at_their_own_time() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = chat(root);
    event(root, "SessionStart", "");
    for origin in ["peer", "system", "task-notification", "human"] {
        let row = json!({"type":"attachment","sessionId":SID,"isSidechain":false,"timestamp":"2027-01-01T00:00:01Z",
            "attachment":{"type":"queued_command","origin":{"kind":origin},"prompt":"A","commandMode":"prompt"}});
        fs::write(&path, format!("{row}\n")).unwrap();
        run(root, "todo");
        let at = &review::read(root)["review"]["holds"][ITEM];
        assert_eq!(
            at.as_i64(),
            (origin == "human").then_some(1_798_761_601),
            "{origin}"
        );
    }
    event(root, "Stop", "");
    run(root, "todo");
    assert_eq!(review::read(root)["review"]["chat_ready"][ITEM], true);
}

#[test]
fn owner_rows_survive_a_later_peer_submit() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = chat(root);
    hook(root, "Another Claude session sent a message: ready");
    let typed = json!({"type":"user","promptId":"earlier","promptSource":"typed","timestamp":"2027-01-01T00:00:01Z","message":{"content":"A"}});
    let peer = json!({"type":"user","promptId":"question","promptSource":"system","timestamp":"2027-01-01T00:00:02Z"});
    fs::write(path, format!("{typed}\n{peer}\n")).unwrap();
    run(root, "todo");
    assert_eq!(review::read(root)["review"]["holds"][ITEM], 1_798_761_601);
}

#[test]
fn pastes_require_owner_evidence() {
    for source in ["peer", "system", "typed", "human"] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let path = chat(root);
        if source != "typed" {
            event(root, "SessionStart", "");
        }
        let paste = "<pasted_content>yes</pasted_content>";
        hook(root, paste);
        let mut row = json!({"type":"user","promptId":"question","promptSource":source,"timestamp":"2027-01-01T00:00:01Z","message":{"content":paste}});
        if source != "typed" {
            row["type"] = json!("attachment");
            row["attachment"] =
                json!({"type":"queued_command","origin":{"kind":source},"prompt":paste});
        }
        fs::write(path, row.to_string()).unwrap();
        run(root, "todo");
        assert_eq!(
            review::read(root)["review"]["holds"][ITEM].is_number(),
            matches!(source, "typed" | "human"),
            "{source}"
        );
    }
}
