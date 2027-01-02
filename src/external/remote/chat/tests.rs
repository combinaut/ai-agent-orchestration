mod large;
mod lookup;
mod messages;
mod shown;
use super::*;
use crate::domain::remote::{
    agents::AgentState,
    chat::{Binding, ChatKind},
};
use serde_json::json;
use std::{fs, os::unix::fs::symlink};

fn source(home: &std::path::Path, runtime: Runtime) -> Source {
    let binding = Binding {
        runtime,
        agent: "a".into(),
        role: 1,
        generation: 1,
        session: "sid".into(),
        state: AgentState::Working,
    };
    Source {
        home: home.to_str().unwrap().into(),
        root: home.canonicalize().unwrap(),
        binding,
    }
}

fn line(text: &str) -> String {
    let row = json!({"sessionId":"sid","type":"assistant","message":{"content":text}});
    format!("{row}\n")
}

#[test]
fn ambiguous_and_linked_transcripts_are_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path(), Runtime::Claude);
    let a = dir.path().join("projects/a");
    let b = dir.path().join("projects/b");
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    fs::write(a.join("sid.jsonl"), line("first")).unwrap();
    fs::write(b.join("sid.jsonl"), line("second")).unwrap();
    assert!(src.open().is_err());
    fs::remove_file(a.join("sid.jsonl")).unwrap();
    assert!(src.open().is_ok());
    fs::rename(b.join("sid.jsonl"), dir.path().join("other")).unwrap();
    symlink(dir.path().join("other"), b.join("sid.jsonl")).unwrap();
    assert!(src.open().is_err());
}

#[test]
fn bounded_frames_page_without_repeating_a_record() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path(), Runtime::Claude);
    let a = dir.path().join("projects/a");
    fs::create_dir_all(&a).unwrap();
    let mut log = (0..512)
        .map(|i| line(&format!("{i} \x1b[31m{}", "🌊".repeat(90))))
        .collect::<String>();
    log.push_str("{\"type\":");
    fs::write(a.join("sid.jsonl"), log).unwrap();
    let mut ids = HashSet::new();
    let mut cursor = None;
    for _ in 0..20 {
        let page = src.read(cursor.as_deref(), None).unwrap().page;
        let (items, bytes) = if cursor.is_none() {
            (128, 32 * 1024)
        } else {
            (512, 128 * 1024)
        };
        assert!(page.items.len() <= items);
        assert!(serde_json::to_vec(&page).unwrap().len() < bytes);
        page.items.into_iter().for_each(|item| {
            assert_eq!(item.kind, ChatKind::Agent);
            assert!(ids.insert(item.id));
        });
        cursor = page.before;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(ids.len(), 512);
}

#[test]
fn claude_joins_parallel_steps_and_omits_private_blocks() {
    let mut record = chat::Record::new(0);
    let blocks = json!([
        {"type":"thinking","thinking":"private"},
        {"type":"tool_use","id":"one","name":"Bash","input":{"command":"ls"}},
        {"type":"tool_use","id":"two","name":"Edit","input":{"old_string":"a","new_string":"b"}},
        {"type":"tool_result","tool_use_id":"two","content":"saved"},
        {"type":"text","text":"Continue?"}
    ]);
    let row = json!({"type":"assistant","sessionId":"sid","message":{"content":blocks}});
    record.claude(&row, "other");
    assert_eq!(record.items, vec![]);
    record.claude(&row, "sid");
    assert_eq!(record.items.len(), 4);
    assert_ne!(record.items[0].call, record.items[1].call);
    assert_eq!(record.items[1].kind, ChatKind::Diff);
    assert_eq!(record.items[1].call, record.items[2].call);
    assert_eq!(record.items[3].kind, ChatKind::Question);
}

#[test]
fn codex_checks_header_and_ignores_setup_reasoning_and_echoes() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path(), Runtime::Codex);
    let folder = dir.path().join("sessions/2026/11/19");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("rollout-date-sid.jsonl");
    let rows = [
        json!({"type":"session_meta","payload":{"id":"sid"}}),
        json!({"type":"event_msg","payload":{"message":"echo"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"text":"# AGENTS.md instructions for a project"}]}}),
        json!({"type":"response_item","payload":{"type":"reasoning","text":"private"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"developer","content":[{"text":"private"}]}}),
        json!({"type":"response_item","payload":{"type":"function_call","name":"exec_command","call_id":"c","arguments":r#"{"cmd":"pwd"}"#}}),
        json!({"type":"response_item","payload":{"type":"function_call_output","call_id":"c","output":"work"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"text":"Ready"}]}}),
    ];
    let log = rows
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&file, log.replace("sid", "other")).unwrap();
    assert!(src.open().is_err());
    fs::write(&file, log).unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(
        page.items
            .iter()
            .map(|i| i.text.as_str())
            .collect::<Vec<_>>(),
        ["pwd", "work", "Ready"]
    );
    assert_eq!(page.items[0].call, page.items[1].call);
}

#[test]
fn agy_shows_the_request_and_planner_without_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path(), Runtime::Agy);
    let folder = dir.path().join("brain/sid/.system_generated/logs");
    fs::create_dir_all(&folder).unwrap();
    let rows = [
        json!({"type":"USER_INPUT","content":"<USER_REQUEST>Check</USER_REQUEST><META>private</META>"}),
        json!({"type":"SYSTEM_MESSAGE","content":"private"}),
        json!({"type":"PLANNER_RESPONSE","content":"Checking","tool_calls":[{"name":"read","args":{"file_path":"main.rs"}}]}),
    ];
    let log = rows
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(folder.join("transcript_full.jsonl"), log).unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(
        page.items
            .iter()
            .map(|i| i.text.as_str())
            .collect::<Vec<_>>(),
        ["Check", "Checking", "read main.rs"]
    );
}

#[test]
fn partial_lines_wait_and_an_oversized_step_has_a_gap() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path(), Runtime::Claude);
    let a = dir.path().join("projects/a");
    fs::create_dir_all(&a).unwrap();
    let file = a.join("sid.jsonl");
    fs::write(&file, line("first") + line("unfinished").trim_end()).unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(page.items.len(), 1);
    let large = line(&"x".repeat(131_072)) + &line("next");
    fs::write(&file, large).unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(page.items[0].text, "next");
    let before = page.before.unwrap();
    assert_eq!(
        src.read(Some(&before), None).unwrap().page.items[0].kind,
        ChatKind::Gap
    );
    fs::rename(&file, a.join("old")).unwrap();
    fs::write(&file, line("another")).unwrap();
    assert!(src.read(Some(&before), None).is_none());
}

impl Hub {
    pub(in crate::external::remote) fn session_for(&self, id: &str) -> Option<String> {
        Some(self.lock().ok()?.source(id).ok()?.binding.session.clone())
    }
}
