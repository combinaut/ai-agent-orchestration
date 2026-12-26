use super::*;

#[test]
fn old_hooks_upgrade_without_blocking_prompts() {
    let old = json!({"hooks":{
        "SessionStart":[{"hooks":[{"type":"command","command":"orch update hook"}]}],
        "Stop":[{"matcher":"","hooks":[{"type":"command","command":"orch claude-event"}]}]
    }});
    let doc = installed(old, 294);
    for event in ["SessionStart", "Stop"] {
        let groups = doc["hooks"][event].as_array().unwrap();
        assert_eq!(groups.len(), if event == "Stop" { 1 } else { 2 });
        assert!(groups.iter().all(|group| {
            group["hooks"][0]["command"]
                .as_str()
                .unwrap()
                .ends_with(" || true")
        }));
    }
}
