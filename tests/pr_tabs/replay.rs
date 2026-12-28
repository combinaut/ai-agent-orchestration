use super::pr_tabs_fixture::{orch, setup};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

#[test]
fn host_logs_under_orch_home() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let out = orch(root)
        .args(["pr-tabs", "host"])
        .env("ORCH_HOME", root.join("kit"))
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(root.join("kit/logs/pr-tabs/host.log").is_file());
    assert!(!root.join(".claude/chrome-pr-tabs").exists());
}

#[derive(Deserialize)]
struct Case {
    #[serde(rename = "case")]
    name: String,
    body: String,
    #[serde(default)]
    gh: String,
    #[serde(default)]
    herdr: String,
    #[serde(default)]
    settings: BTreeMap<String, String>,
    wire: Option<String>,
    question: Option<String>,
    reply: Value,
    herdr_calls: Vec<String>,
    gh_variables: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Calls {
    herdr: Vec<String>,
    gh: Vec<String>,
}

#[test]
fn legacy_frames_and_dependency_calls_match() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup(root);
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../fixtures/pr_tabs/frames.json")).unwrap();
    for case in cases {
        question(root, case.question.as_deref());
        let (reply, calls) = run(root, &case, &frame(&case));
        assert_eq!(reply, case.reply, "{}", case.name);
        assert_eq!(calls.herdr, case.herdr_calls, "{}", case.name);
        assert_eq!(calls.gh, case.gh_variables, "{}", case.name);
    }
}

#[test]
fn stalled_herdr_is_terminated_after_the_discovery_deadline() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup(root);
    let mut case = case(
        "timeout",
        r#"{"type":"panes","prs":[{"repo":"acme/webapp","branch":"feature"}]}"#,
    );
    case.herdr = "timeout".into();
    let start = Instant::now();
    let (reply, calls) = run(root, &case, &frame(&case));
    assert_eq!(
        reply,
        json!({"ok": false, "error":"herdr timed out after 5s"})
    );
    assert_eq!(calls.herdr, ["|workspace list"]);
    assert!(start.elapsed() < Duration::from_secs(15));
}

#[test]
fn shared_owner_cache_reuses_failed_scans() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup(root);
    let mut case = case(
        "owner_cache",
        r#"{"type":"search","query":"is:pr","limit":1}"#,
    );
    case.gh = "search_empty".into();
    case.herdr = "no_agents".into();
    let bytes = frame(&case);
    let (reply, calls) = run(root, &case, &bytes);
    assert_eq!(reply["owners"], Value::Null);
    assert_eq!(
        calls.herdr,
        ["|workspace list", "|pane list", "|agent list"]
    );
    let (cached, calls) = run(root, &case, &bytes);
    assert_eq!(cached, reply);
    assert_eq!(calls.herdr, Vec::<String>::new());
}

fn case(label: &str, body: &str) -> Case {
    serde_json::from_value(
        json!({"case": label, "body": body, "reply":null,"herdr_calls":[],"gh_variables":[]}),
    )
    .unwrap()
}

fn question(root: &Path, kind: Option<&str>) {
    let path = root.join(".claude/coordinator/worker-signals/signal-test.json");
    let answer = path.with_extension("answer");
    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(&answer);
    if let Some(kind) = kind {
        fs::write(path, json!({"kind":"question","workspace":"wWork","pane":"wWork:p2","deadline":4_102_444_800_u64}).to_string()).unwrap();
        if kind == "answered" {
            fs::write(answer, "answer").unwrap();
        }
    }
}

fn framed(bytes: &[u8]) -> Vec<u8> {
    let size = u32::try_from(bytes.len()).unwrap();
    [size.to_ne_bytes().as_slice(), bytes].concat()
}

fn frame(case: &Case) -> Vec<u8> {
    let raw = case.body.as_bytes();
    match case.wire.as_deref() {
        Some("00") => vec![0],
        Some("truncated") => [10_u32.to_ne_bytes().as_slice(), b"{}"].concat(),
        Some("invalid") => framed(b"{"),
        Some("oversized") => 65_537_u32.to_ne_bytes().to_vec(),
        Some("exact") => {
            let mut body = raw.to_vec();
            body.resize(65_536, b' ');
            framed(&body)
        }
        Some("second") => framed(raw).repeat(2),
        None => framed(raw),
        Some(wire) => panic!("unrecognized frame variation {wire}"),
    }
}

fn run(root: &Path, case: &Case, frame: &[u8]) -> (Value, Calls) {
    let dir = root.join(&case.name);
    let mut child = orch(root)
        .args(["pr-tabs", "host"])
        .envs(&case.settings)
        .env("PR_TABS_FIXTURE", root)
        .env("HERDR_BIN_PATH", root.join("herdr"))
        .env("PR_TABS_LOG", dir.join("host.log"))
        .env("GITHUB_POLL_STATE_DIR", dir.join("github"))
        .env("GH_MODE", &case.gh)
        .env("HERDR_MODE", &case.herdr)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(frame).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}: {output:?}", case.name);
    let (header, body) = output.stdout.split_at(4);
    assert_eq!(
        u32::from_ne_bytes(header.try_into().unwrap()) as usize,
        body.len(),
        "{}",
        case.name
    );
    assert!(dir.join("host.log").is_file(), "{}", case.name);
    (serde_json::from_slice(body).unwrap(), calls(root))
}

fn calls(root: &Path) -> Calls {
    let read_calls = |file, skip| {
        let path = root.join(file);
        let content = fs::read_to_string(&path).unwrap_or_default();
        let _ = fs::remove_file(path);
        content.lines().skip(skip).map(str::to_owned).collect()
    };
    Calls {
        herdr: read_calls("herdr.calls", 0),
        gh: read_calls("gh.calls", 4),
    }
}
