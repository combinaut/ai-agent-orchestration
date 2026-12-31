use crate::domain::remote::{
    agents::{self, AgentGroup, AgentRow, AgentState, AiFamily, Role},
    machine::{self, HostMetric},
    prs::{self, PrGate, RawPr},
    todo::{self, TodoItem, TodoKind},
};
use serde::Serialize;
use serde_json::{Value, json};

const HOSTILE: &str = "</script>\n🦀\"\\";

fn decode(snapshot: &impl Serialize, kib: usize) -> Value {
    let bytes = serde_json::to_vec(snapshot).unwrap();
    assert!(bytes.len() <= kib * 1024);
    serde_json::from_slice(&bytes).unwrap()
}

fn check_rows(view: &Value, field: &str, total: usize, text: &str) {
    let rows = view[field].as_array().unwrap();
    assert!(!rows.is_empty() && rows.len() < total);
    assert_eq!(view["omitted"], total - rows.len());
    assert!(rows.iter().all(|row| row["title"] == text));
}

fn raw_pull() -> RawPr {
    RawPr {
        repo: "example/shop".into(),
        number: 1,
        title: "/home/private/<title>".into(),
        head: "a".repeat(40),
        base: "main".into(),
        owner: None,
        kinds: vec![],
        failures: vec![],
        gate: PrGate {
            review: true,
            defense: true,
        },
    }
}

fn pull() -> prs::PrItem {
    prs::project_one(&raw_pull()).unwrap()
}

#[test]
fn sixty_four_prs_with_the_longest_escaped_fields_fit() {
    let quotes = |count| "\"".repeat(count);
    let rows: Vec<_> = (1..=65)
        .map(|n| RawPr {
            repo: format!("a/{}", "b".repeat(254)),
            number: u64::MAX - n,
            title: quotes(prs::MAX_PR_TITLE),
            base: quotes(prs::MAX_BRANCH),
            owner: Some(quotes(todo::MAX_OWNER)),
            failures: vec![quotes(prs::MAX_CHECK_NAME); prs::MAX_FAILURES],
            ..raw_pull()
        })
        .collect();
    let view = decode(&prs::project(&rows, 1).unwrap(), 192);
    let items = view["items"].as_array().unwrap();
    assert_eq!((items.len(), &view["omitted"]), (64, &json!(1)));
    assert_eq!(items[63]["title"], quotes(prs::MAX_PR_TITLE));
    assert_eq!(items[63]["failures"].as_array().unwrap().len(), 4);
}

#[test]
fn sixty_four_prs_fit_and_stale_data_clears_gates() {
    let snapshot = prs::snapshot(vec![pull(); 64], 19);
    let live = decode(&snapshot, 192);
    assert_eq!(live["items"].as_array().unwrap().len(), 64);
    let item = &live["items"][0];
    assert_eq!(item["title"], "<title>");
    assert!(item.get("head").is_none());
    assert_eq!(item["head_short"], "aaaaaaaa");
    assert_eq!(item["gate"]["review"], true);
    let stale = decode(&prs::mark_stale(&snapshot, 20), 192);
    assert_eq!(
        stale["status"],
        json!({"kind":"Stale","data":{"last_ok_utc":19}})
    );
    assert_eq!(
        stale["items"][0]["gate"],
        json!({"review":false,"defense":false})
    );
    assert_eq!(
        decode(&prs::unconfigured(1), 192)["status"]["kind"],
        "Unconfigured"
    );
}

#[test]
fn pr_byte_limit_counts_whole_rows_alongside_projection_omissions() {
    let mut snapshot = prs::empty(1);
    snapshot.omitted = 3;
    let mut row = pull();
    row.title = HOSTILE.repeat(400);
    snapshot.items = vec![row.clone(); 64];
    let view = decode(&snapshot, 192);
    check_rows(&view, "items", 67, &row.title);
    assert!(view["omitted"].as_u64().unwrap() > 3);
}

#[test]
fn todo_counts_dropped_rows_across_sections() {
    let mut snapshot = todo::empty(1);
    let row = TodoItem {
        id: "q".into(),
        title: HOSTILE.repeat(220),
        owner: "owner".into(),
        age: None,
        reminder_due: false,
        kind: TodoKind::Question {
            choices: vec![],
            in_pane: false,
            queued: true,
        },
    };
    snapshot.questions = vec![row.clone(); 63];
    snapshot.stuck.push(row.clone());
    let view = decode(&snapshot, 96);
    check_rows(&view, "questions", 64, &row.title);
    assert_eq!(view["stuck"], json!([]));
    assert_eq!(view["questions"][0]["kind"]["data"]["queued"], true);
}

fn architect() -> AgentRow {
    AgentRow {
        id: "a".into(),
        name: format!("<x>{}", "🦀".repeat(61)),
        task: Some("/home/hidden/task".into()),
        role: Role::Architect,
        owner_name: Some("private".into()),
        state: AgentState::Unknown,
        family: AiFamily::Unknown,
        model: Some("/home/hidden/model".into()),
        band: 0,
    }
}

#[test]
fn agent_cap_keeps_group_order_and_only_visible_names() {
    let mut snapshot = agents::unavailable(1);
    snapshot.status = agents::SourceStatus::Live;
    let row = architect();
    let worker = AgentRow {
        task: Some("🦀".repeat(100)),
        role: Role::Worker,
        owner_name: Some("🦀".repeat(64)),
        model: Some("🦀".repeat(48)),
        ..row.clone()
    };
    snapshot.groups.push(AgentGroup {
        band: 0,
        architect: Some(row.clone()),
        workers: vec![worker; 255],
    });
    let view = decode(&snapshot, 64);
    let group = &view["groups"][0];
    let kept = group["workers"].as_array().unwrap().len();
    assert!(kept > 0 && kept < 127);
    assert_eq!(view["omitted"], 255 - kept);
    let first = &group["architect"];
    assert_eq!(first["name"], row.name);
    assert_eq!(first["state"]["kind"], "Unknown");
    assert_eq!(first["model"], "model");
    assert_eq!(first["task"], "task");
    assert_eq!(group["workers"][0]["task"], format!("{}…", "🦀".repeat(95)));
    assert!(first["owner_name"].is_null());
}

#[test]
fn machine_counts_missing_metrics_and_slots_separately() {
    let mut snapshot = machine::empty(1);
    let row = HostMetric {
        id: "load".into(),
        label: "load".into(),
        value_text: HOSTILE.repeat(80),
        detail_text: String::new(),
        bar: None,
    };
    snapshot.host = vec![row.clone(); 16];
    snapshot.active_slots = vec!["job".into(); 8];
    snapshot.slots_omitted = 4;
    let view = decode(&snapshot, 8);
    let kept = view["host"].as_array().unwrap();
    assert!(!kept.is_empty() && kept.len() < 16);
    assert_eq!(kept.last().unwrap()["value_text"], row.value_text);
    assert_eq!(view["omitted"], 16 - kept.len());
    assert_eq!(view["slots_omitted"], 12);
}

#[test]
fn short_rows_also_obey_screen_counts() {
    let mut snapshot = prs::empty(1);
    snapshot.items = vec![pull(); 128];
    let view = decode(&snapshot, 192);
    assert_eq!(view["items"].as_array().unwrap().len(), 64);
    assert_eq!(view["omitted"], 64);
}
