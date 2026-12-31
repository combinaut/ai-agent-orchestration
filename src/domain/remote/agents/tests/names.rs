use super::*;
use serde_json::json;

const NORMAL_CASES: &[&str] = &[
    "fix/reader",
    "PR::fix(ui): iOS/iPad tabs",
    "Basic setup",
    "PR::Fix basic layout",
    "PR::Fix token renewal",
    "token count",
    "A&B <row>",
    "feat/remote-screens",
    "iOS/iPadOS",
    "src/main.rs",
    "page=2",
    "v1.2.3 (rc/1)",
    "Bearer docs",
    "Basic Configuration",
    "Architect::Harbor",
    "user/repo#380",
    "GET /agents",
];

const PRIVATE_CASES: &[(&str, &str, &str, &str)] = &[
    (
        "/Users/Fixture/Documents/Example",
        "/Users/Fixture/Documents/Example",
        "Claude",
        "Fixture",
    ),
    ("Harbor", "fix /Users/me/secret bug", "fix bug", "/Users/me"),
    (
        "Harbor",
        "notes ~/Documents/private here",
        "notes here",
        "~/Documents",
    ),
    (
        "Harbor",
        "deploy API_KEY=ghp_1234567890 now",
        "deploy now",
        "ghp_1234567890",
    ),
    ("Harbor", "API_KEY=ghp_1234567890", "Harbor", "API_KEY"),
    (
        "Harbor",
        "review token:ghp_example ok",
        "review ok",
        "ghp_example",
    ),
    (
        "Harbor",
        "run (sk-1234567890abcdef) task",
        "run task",
        "sk-1234567890",
    ),
    (
        "Harbor",
        "check Basic dXNlcjpwYXNz ok",
        "check ok",
        "dXNlcjpwYXNz",
    ),
    (
        "Harbor",
        "auth Bearer eyJhbGciOiJIUzI1NiJ9.e30.sig123 now",
        "auth now",
        "eyJhbGci",
    ),
    (
        "Harbor",
        "db https://admin:s3cr3t@db.internal/app check",
        "db check",
        "s3cr3t",
    ),
    (
        "Harbor",
        "build C:\\Users\\alice\\work done",
        "build done",
        "alice",
    ),
    (
        "Harbor",
        "fix DB_PASSWORD=hunter2 fast",
        "fix fast",
        "hunter2",
    ),
];

fn single_name(workspace_label: &str, agent_name: &str) -> String {
    let data = snapshot_of(json!({
        "workspaces": [{"workspace_id": "w1", "label": workspace_label}],
        "panes": [],
        "agents": [{
            "workspace_id": "w1",
            "pane_id": "p1",
            "name": agent_name,
            "agent": "claude",
            "agent_status": "working",
            "tokens": {}
        }]
    }));
    let groups = Groups::resolve(&data, Groups::default());
    let snap = project(&data, &groups, &HashMap::new(), &HashSet::new(), 100, false);
    snap.others[0].name.clone()
}

#[test]
fn normal_sidebar_names_stay_intact() {
    for label in NORMAL_CASES {
        assert_eq!(single_name(label, label), *label, "normal label: {label}");
    }
}

#[test]
fn private_words_are_hidden_without_dropping_normal_words() {
    for (workspace, agent_name, expected, forbidden) in PRIVATE_CASES {
        let got = single_name(workspace, agent_name);
        assert_eq!(got, *expected, "input: {agent_name}");
        assert!(!got.contains(forbidden), "leaked {forbidden} in {got}");
    }
}
