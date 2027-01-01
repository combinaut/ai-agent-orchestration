mod pairing;
use super::super::{BUSY, Id, Instant, Runtime};
use super::*;
use crate::domain::remote::{agents::AgentState, chat::Binding};

fn add(hub: &Hub, index: u8, role: u8) -> Result<DeviceId> {
    let device = DeviceId::from_random([index; 16]);
    let id = Id(i128::from(index));
    let lease = hub.connect(device, id)?;
    let agent = format!("a{role}");
    let generation = u64::from(role);
    let target = Target {
        selected: agent.clone(),
        role: generation,
        generation,
        agent: agent.clone(),
        changed: false,
    };
    let binding = Binding {
        agent: agent.clone(),
        role: generation,
        generation,
        runtime: Runtime::Claude,
        session: "s".into(),
        state: AgentState::Working,
    };
    let mut state = hub.lock()?;
    state.refreshed = Some(Instant::now());
    state.sources.insert(
        agent,
        Source {
            binding,
            root: "".into(),
        },
    );
    drop(state);
    hub.install(device, id, &lease, 0, target)?;
    Ok(device)
}

#[test]
fn eight_phones_share_one_log_read_and_release_it() {
    let hub = Hub::default();
    let phones: Vec<_> = (0..8).map(|i| add(&hub, i, 1).unwrap()).collect();
    assert_eq!(hub.work().unwrap().logs.len(), 1);
    assert_eq!(add(&hub, 9, 1), Err(BUSY));
    for d in phones {
        hub.disconnect(d);
    }
    assert!(hub.work().unwrap().logs.is_empty());
}

#[test]
fn fifth_role_waits_for_a_departure() {
    let hub = Hub::default();
    for i in 1..5 {
        add(&hub, i, i).unwrap();
    }
    for i in 5..9 {
        assert_eq!(add(&hub, i, i), Err(BUSY));
    }
    assert_eq!(hub.work().unwrap().logs.len(), 4);
    hub.disconnect(DeviceId::from_random([1; 16]));
    add(&hub, 10, 5).unwrap();
    assert_eq!(hub.work().unwrap().logs.len(), 4);
}

#[test]
fn occupant_swap_discards_an_inflight_read() {
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    let (source, _) = hub.work().unwrap().logs.remove(0);
    hub.lock()
        .unwrap()
        .sources
        .get_mut("a1")
        .unwrap()
        .binding
        .role = 9;
    assert_eq!(hub.store(&source, None), Err(STALE));
    assert!(hub.work().unwrap().logs.is_empty());
    assert_eq!(hub.event(device).unwrap().page.items, vec![]);
}

#[test]
fn four_busy_logs_keep_eight_phones_isolated() {
    let dir = tempfile::tempdir().unwrap();
    let hub = Hub::default();
    let phones = (0..8)
        .map(|i| add(&hub, i, i % 4).unwrap())
        .collect::<Vec<_>>();
    seed_logs(&hub, &dir);
    let logs = hub.work().unwrap().logs;
    assert_eq!(logs.len(), 4);
    for (source, stamp) in logs {
        let capture = source.read(None, stamp);
        hub.store(&source, capture).unwrap();
    }
    for phone in phones {
        let event = hub.event(phone).unwrap();
        assert!(event.page.before.is_some());
        assert!(
            event
                .page
                .items
                .iter()
                .all(|i| i.text.starts_with(&event.agent))
        );
        assert!(serde_json::to_vec(&event).unwrap().len() < 32_768);
    }
    assert!(hub.work().unwrap().logs.iter().all(|(_, s)| s.is_some()));
}
fn seed_logs(hub: &Hub, dir: &tempfile::TempDir) {
    use std::fs;
    for source in hub.lock().unwrap().sources.values_mut() {
        source.root = dir
            .path()
            .canonicalize()
            .unwrap()
            .join(&source.binding.agent);
        let folder = source.root.join("projects/test");
        fs::create_dir_all(&folder).unwrap();
        let words = format!("{} {}", source.binding.agent, "🌊".repeat(100));
        let row =
            serde_json::json!({"sessionId":"s","type":"assistant","message":{"content":words}});
        fs::write(folder.join("s.jsonl"), format!("{row}\n").repeat(4096)).unwrap();
    }
}
fn successor(hub: &Hub, agent: &str, generation: u64) {
    let mut state = hub.lock().unwrap();
    let mut source = state.sources.get("a1").unwrap().clone();
    source.binding.agent = agent.into();
    source.binding.generation = generation;
    state.sources.insert(agent.into(), source);
}

#[test]
fn overlap_follows_the_original_until_the_pane_closes() {
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    successor(&hub, "new", 10);
    let work = hub.work().unwrap();
    assert_eq!(work.logs[0].0.binding.agent, "a1");
    assert!(work.changes.is_empty());
    hub.lock().unwrap().sources.remove("a1");
    hub.lock().unwrap().present.insert("a1".into());
    assert_eq!(hub.event(device).unwrap().row.as_deref(), Some("a1"));
    assert!(hub.work().unwrap().changes.is_empty());
    hub.lock().unwrap().present.clear();
    assert_eq!(hub.work().unwrap().changes.len(), 1);
    let event = hub.event(device).unwrap();
    assert_eq!(event.agent, "a1");
    assert_eq!(event.row.as_deref(), Some("a1"));
    hub.lock().unwrap().refreshed = None;
    assert_eq!(hub.event(device).unwrap().row.as_deref(), Some("a1"));
}

#[test]
fn ambiguous_successors_produce_no_reads_or_moves() {
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    successor(&hub, "new", 10);
    successor(&hub, "other", 11);
    hub.lock().unwrap().sources.remove("a1");
    let work = hub.work().unwrap();
    assert!(work.changes.is_empty());
    assert!(work.logs.is_empty());
    assert_eq!(hub.event(device).unwrap().page.status, "Agent is gone");
    let event = serde_json::to_value(hub.event(device).unwrap()).unwrap();
    assert_eq!(event.get("row"), Some(&serde_json::Value::Null));
}

#[test]
fn same_session_reconnects_to_the_moved_pane_only() {
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    successor(&hub, "q", 10);
    let mut state = hub.lock().unwrap();
    state.sources.remove("a1");
    let phone = state.phones.get_mut(&device).unwrap();
    let target = phone.target.as_mut().unwrap();
    target.agent = "q".into();
    target.generation = 10;
    target.changed = true;
    drop(state);
    let event = serde_json::to_value(hub.event(device).unwrap()).unwrap();
    assert_eq!(event["row"], "q");
    hub.disconnect(device);
    let state = hub.lock().unwrap();
    let current = state
        .selection(device, Id(1), event["row"].as_str().unwrap())
        .unwrap();
    assert_eq!(current.selected, "q");
    assert_eq!(current.agent, "q");
    let resumed = state.selection(device, Id(1), "a1").unwrap();
    assert_eq!(resumed.agent, "q");
    assert!(resumed.changed);
    assert!(state.selection(device, Id(2), "a1").is_err());
    assert!(state.source("a1").is_err());
}
