use super::*;
use guard::tests::{DATA, FIXTURE};

#[test]
fn agy_events() {
    let events = DATA[1][0].as_array().unwrap();
    assert_eq!(events.len(), 64);
    for row in events {
        let actual = match agy(&row[0]) {
            Some(Request::Skip) => Value::Null,
            Some(Request::Check(command, dir)) => {
                reply(guard::tests::denial(&FIXTURE, &command, &dir).as_deref())
            }
            None => reply(Some(EVENT)),
        };
        assert_eq!(actual, row[1], "{}", row[0]);
    }
}
#[test]
fn agy_replies() {
    let cases = DATA[1][1].as_array().unwrap();
    assert_eq!(cases.len(), 34);
    for row in cases {
        let status = serde_json::from_value(row[0].clone()).unwrap();
        let stdout = row[1].as_str().unwrap().as_bytes();
        let stderr = row[2].as_str().unwrap().as_bytes();
        let got = adapter::translate(status, stdout, stderr).unwrap_or_else(|| reply(Some(ERROR)));
        assert_eq!(got, row[3], "{row}");
    }
}

#[test]
fn agy_failure_reasons() {
    let timeout = Err(io::ErrorKind::TimedOut.into());
    assert_eq!(
        adapter::decision(&timeout).unwrap_err(),
        "The shared Bash guard timed out while checking the command."
    );
    let unavailable = Err(io::ErrorKind::NotFound.into());
    assert_eq!(adapter::decision(&unavailable).unwrap_err(), ERROR);
}

#[test]
fn bash_requires_a_valid_event() {
    let input = json!({"command":"echo ok"});
    for event in [
        json!({"tool_name":null,"cwd":"/","tool_input":input}),
        json!({"tool_name":" ","cwd":"/","tool_input":input}),
        json!({"cwd":"","tool_input":input}),
        json!({"cwd":"a\u{0}b","tool_input":input}),
        json!({"cwd":"/","tool_input":{"command":false}}),
    ] {
        assert!(bash(&event).is_none(), "{event}");
    }
    let event = json!({"tool_name":"Bash","cwd":"/","tool_input":input});
    assert!(
        matches!(bash(&event),Some(Request::Check(cmd,dir)) if cmd == "echo ok" && dir == Path::new("/"))
    );
    assert!(matches!(
        bash(&json!({"tool_name":"Read"})),
        Some(Request::Skip)
    ));
}

#[test]
fn directory_validation() {
    for name in [
        "a+b:v", "a-b:v", "a.b:v", "a2:v", "'name'", "\"broken", "a\nb",
    ] {
        assert!(directory(&json!(name)).is_none(), "{name}");
    }
    for name in ["2a:v", "a_b:v", "'name", "name'", "a/b"] {
        assert_eq!(directory(&json!(name)), Some(PathBuf::from(name)));
    }
}

#[test]
fn agy_strings() {
    assert_eq!(
        string(&json!(r#""git" "status""#)),
        Some(r#""git" "status""#.into())
    );
    assert_eq!(string(&json!(r#""git status""#)), Some("git status".into()));
    assert_eq!(string(&json!(r#""echo \udcff""#)), None);
    assert_eq!(string(&json!(r#""unterminated"#)), None);
}

#[test]
fn hook_log_records_one_line() {
    let root = std::env::temp_dir().join(format!("orch-log-{}", std::process::id()));
    let hooks = root.join(".claude/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    log(&root, "guard-bash fail-closed", "invalid\nevent");
    let text = std::fs::read_to_string(hooks.join("guard-bash.log")).unwrap();
    assert!(text.ends_with(" guard-bash fail-closed: invalid event\n"));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn directory_requires_nonempty_unpadded_paths() {
    for path in ["", " /repo", "/repo "] {
        assert_eq!(directory(&json!(path)), None);
    }
}

#[test]
fn malformed_task_actions_are_not_skipped() {
    for action in [" ", "send_input\""] {
        let call = json!({"name":"manage_task","args":{"Action":action}});
        assert!(agy(&json!({"toolCall":call})).is_none());
    }
}

#[test]
fn download_approval_maps_to_agy_denial() {
    let request = approval("x");
    assert_eq!(request["hookSpecificOutput"]["permissionDecision"], "ask");
    assert_eq!(
        adapter::translate(Some(0), request.to_string().as_bytes(), b""),
        Some(reply(Some(ASK_FIRST)))
    );
}

#[test]
fn blank_tool_names_are_invalid() {
    for name in ["", "  "] {
        assert!(agy(&json!({"toolCall":{"name":name}})).is_none());
    }
}

#[test]
fn directory_names_with_colons_and_quotes() {
    for path in ["9a:b", "a_b:c", "'a", "a'"] {
        assert_eq!(directory(&json!(path)), Some(PathBuf::from(path)));
    }
    assert_eq!(directory(&json!("a+b:c")), None);
}

#[test]
fn agy_rejects_modified_download_requests() {
    let mut event = approval("x");
    event["hookSpecificOutput"]["updatedInput"] = json!({});
    assert_eq!(
        adapter::translate(Some(0), event.to_string().as_bytes(), b""),
        None
    );
}
