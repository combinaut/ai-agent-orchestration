use super::*;
use serde_json::Value;

fn view(data: &Snapshot) -> Value {
    let groups = Groups::resolve(data, Groups::default());
    let snap = project(data, &groups, &HashMap::new(), &HashSet::new(), 100, false).0;
    serde_json::to_value(snap).unwrap()
}

fn worker(label: Option<&str>) -> Value {
    let mut data = sample_snapshot();
    data.workspaces[1].label = label.map(String::from);
    data.agents[0]["terminal_title_stripped"] = json!("Ignore this title");
    view(&data)["groups"][0]["workers"][0].take()
}

#[test]
fn worker_task_drops_only_numeric_review_prefixes() {
    for (label, expected) in [
        ("PR 384 · native look", "native look"),
        ("#12 · fix · review", "fix · review"),
        (" PR list · refresh ", "PR list · refresh"),
        ("Building the date picker", "Building the date picker"),
    ] {
        assert_eq!(worker(Some(label))["task"], expected);
    }
}

#[test]
fn worker_task_needs_a_distinct_label() {
    assert_eq!(worker(Some("tide"))["task"], "tide");
    for label in [
        None,
        Some(" "),
        Some("w-work"),
        Some("#1 · "),
        Some("PR 384 ·"),
        Some("PR 2 · Tide-Fix"),
    ] {
        assert!(worker(label).get("task").is_none(), "{label:?}");
    }
}

#[test]
fn leads_use_the_stripped_terminal_title_then_the_raw_title() {
    let mut data = sample_snapshot();
    data.agents[1]["terminal_title"] = json!("Assigning reviews");
    data.agents[2]["terminal_title"] = json!("Other");
    data.agents[2]["terminal_title_stripped"] = json!("Planning the release");
    let v = view(&data);
    assert_eq!(v["coordinator"]["task"], "Assigning reviews");
    assert_eq!(v["groups"][0]["architect"]["task"], "Planning the release");
}

#[test]
fn leads_omit_names_and_program_titles() {
    let mut data = sample_snapshot();
    for title in ["", "Coordinator", "CLAUDE", "Claude Code", "p0", "w-coord"] {
        data.agents[1]["terminal_title_stripped"] = json!(title);
        let row = &view(&data)["coordinator"];
        assert!(row.get("task").is_none(), "{title}");
    }
}

#[test]
fn task_redacts_paths_replaces_controls_and_caps_unicode() {
    let label = format!("PR 2 · ~/private/file\n\u{202e}{}", "界".repeat(120));
    assert_eq!(
        worker(Some(&label))["task"],
        format!("file��{}…", "界".repeat(89))
    );
}

#[test]
fn the_page_tests_read_what_the_server_sends() {
    let mut data = sample_snapshot();
    data.workspaces[1].label = Some("PR 12 · Building the date picker".into());
    let file = include_str!("../../../../../tests/fixtures/remote/agents.json");
    assert_eq!(view(&data), serde_json::from_str::<Value>(file).unwrap());
}
