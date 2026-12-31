use super::*;
use serde_json::json;

const NORMAL_CASES: &[&str] = &[
    "sk-learn-pipeline-upgrade",
    "feat/sk-locale-translations",
    "sk-1234567890abcdef",
    "sk-ABCDEFGHIJKLMNOP",
    "task-update-popup-links",
    "disk-cleanup-for-builders",
    "risk-assessment-for-phones",
    "ask-sk-assessment-for-phones",
    "éghp_1234567890abcdef",
    "9AKIA1234567890abcdef",
    "_xoxb-1234567890abcdef",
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
    "PR::fix /agents/stream renewal",
    "PR::GET /api/users returns 410",
    "PR::GET /api/orders returns 410",
    "PR::fix Basic OAuth2Flow",
    "PR::fix basic HTML5Docs",
    "PR::fix Basic HTTP/1.1",
    "fix Basic HTTP/1.1 support",
    "PR::check npm_install",
    "PR::fix npm_install",
    "fix DB_PASSWORD=\"sample phrase\" now",
    "check DB_PASSWORD:sampleonly ok",
    "review token:sampleonly ok",
    "API_KEY=sampleonly",
    "Basic dXNlcjpwYXNz Bearer eyJhbGciOiJIUzI1NiJ9.e30.sig123",
    "token:ghp_123456789012345",
    "GET /api/users",
    "iOS/iPad",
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
    let snap = project(&data, &groups, &HashMap::new(), &HashSet::new(), 100, false).0;
    snap.others[0].name.clone()
}

const PREFIXES: &[&str] = &[
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "AKIA",
];

const MIXED_TOKENS: &[(&str, &str)] = &[
    ("sk-task-ghp_1234567890abcdef", "sk-task-[hidden]"),
    (
        "ghp_1234567890abcdef/sk-task-ghp_1234567890abcdef",
        "[hidden]/sk-task-[hidden]",
    ),
    ("ghp_1234567890abcdef-sk-task", "[hidden]"),
    ("sk-proj-Abc123-ghp_1234567890abcdef", "[hidden]"),
    (
        "sk-1234567890abcdef/sk-proj-abcDef012345",
        "sk-1234567890abcdef/[hidden]",
    ),
    (
        "sk-proj-abcDef012345/sk-1234567890abcdef",
        "[hidden]/sk-1234567890abcdef",
    ),
];

#[test]
fn labels_shorten_home_paths_and_mask_only_prefixed_tokens() {
    for label in NORMAL_CASES {
        assert_eq!(single_name(label, label), *label, "{label}");
    }
    for (input, expected) in [
        ("fix /Users/me/secret bug", "fix secret bug"),
        ("notes ~/Documents/private here", "notes private here"),
        ("/home/me/project/file.rs", "file.rs"),
        ("~/dir/sub/", "sub"),
        ("sk-proj-abcDef012345", "[hidden]"),
        ("sk-ant-api03-abcdefG", "[hidden]"),
        ("run (sk-1234567890abcdeF) task", "run ([hidden]) task"),
        ("key=sk-1234567890abcdeF", "key=[hidden]"),
        ("key:sk-1234567890abcdeF", "key:[hidden]"),
        ("key \"sk-1234567890abcdeF\"", "key \"[hidden]\""),
        ("key-ghp_1234567890abcdef", "key-[hidden]"),
        (
            "a=ghp_1234567890abcdef,AKIA1234567890abcdef!",
            "a=[hidden],[hidden]!",
        ),
    ]
    .into_iter()
    .chain(MIXED_TOKENS.iter().copied())
    {
        assert_eq!(single_name(input, input), expected, "{input}");
    }
    for prefix in PREFIXES {
        let token = format!("{prefix}0123456789ab_-cd");
        assert_eq!(single_name("Harbor", &token), "[hidden]", "{prefix}");
    }
}
