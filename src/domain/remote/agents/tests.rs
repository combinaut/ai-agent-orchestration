mod guards;
mod names;
use super::*;
use crate::domain::agents::COORDINATOR_BAND;
use serde_json::json;

fn snapshot_of(value: serde_json::Value) -> Snapshot {
    serde_json::from_value(value).unwrap()
}

#[test]
fn sanitize_marks_controls_bidi_and_caps_length() {
    assert_eq!(
        sanitize("a\x1b[31mb\r\nc\0d", 64),
        "a\u{fffd}[31mb\u{fffd}\u{fffd}c\u{fffd}d"
    );
    assert_eq!(
        sanitize("hi\u{061c}\u{202e}evil\u{200b}ok", 64),
        "hi\u{fffd}\u{fffd}evil\u{fffd}ok"
    );
    let capped = sanitize(&"x".repeat(100), MAX_NAME);
    assert_eq!(capped.chars().count(), MAX_NAME);
    assert!(capped.ends_with('…'));
    assert_eq!(sanitize("short", MAX_NAME), "short");
}

fn sample_snapshot() -> Snapshot {
    snapshot_of(json!({
        "workspaces": [
            {"workspace_id": "w-arch", "label": "Harbor"},
            {"workspace_id": "w-work", "label": "tide", "tokens": {"owner": "w-arch"}},
            {"workspace_id": "w-coord", "label": "Coordinator"},
            {"workspace_id": "w-orphan", "label": "lone"}
        ],
        "panes": [
            {"workspace_id": "w-coord", "pane_id": "p0", "tokens": {"role": "coordinator"}},
            {"workspace_id": "w-arch", "pane_id": "p1", "tokens": {"role": "architect"}}
        ],
        "agents": [
            {"workspace_id": "w-work", "pane_id": "p2", "name": "tide-fix", "agent": "codex", "agent_status": "working", "cwd": "/secret/path", "tokens": {}},
            {"workspace_id": "w-coord", "pane_id": "p0", "name": "Coordinator", "agent": "claude", "agent_status": "working", "tokens": {"role": "coordinator"}},
            {"workspace_id": "w-arch", "pane_id": "p1", "name": "Architect::Harbor", "agent": "claude", "agent_status": "blocked", "tokens": {"role": "architect"}},
            {"workspace_id": "w-orphan", "pane_id": "p3", "name": "lone-bot", "agent": "agy", "agent_status": "bogus", "tokens": {}}
        ]
    }))
}

#[test]
fn projects_coordinator_architects_workers_bands_and_models() {
    let data = sample_snapshot();
    let groups = Groups::resolve(&data, Groups::default());
    let models = HashMap::from([
        ("p0".into(), "claude-opus-4-6".into()),
        ("p2".into(), "gpt-5.4".into()),
    ]);
    let snap = project(&data, &groups, &models, &HashSet::new(), 1700, false);
    assert_coord_and_group(&snap);
    assert_eq!(snap.others.len(), 1);
    assert_eq!(snap.others[0].band, ORPHAN_BAND);
    assert_eq!(snap.others[0].family, AiFamily::Gemini);
    assert_eq!(snap.others[0].state, AgentState::Unknown);
    assert_eq!((snap.working_count(), snap.total_shown()), (2, 4));
}

fn assert_coord_and_group(snap: &AgentsSnapshot) {
    let coord = snap.coordinator.as_ref().unwrap();
    assert_eq!(coord.name, "Coordinator");
    assert_eq!(coord.band, u8::try_from(COORDINATOR_BAND).unwrap());
    assert_eq!(coord.model_text(), "claude-opus-4-6");
    let group = &snap.groups[0];
    let arch = group.architect.as_ref().unwrap();
    assert_eq!(
        (arch.name.as_str(), arch.state),
        ("Architect::Harbor", AgentState::Waiting)
    );
    assert_eq!(arch.model_text(), "Model unknown");
    assert_eq!(group.workers[0].name, "tide-fix");
    assert_eq!(group.workers[0].band, arch.band);
    assert_eq!(
        group.workers[0].owner_name.as_deref(),
        Some("Architect::Harbor")
    );
    assert_eq!(group.workers[0].family, AiFamily::Codex);
}

#[test]
fn asking_signal_promotes_worker_to_waiting() {
    let data = snapshot_of(json!({
        "workspaces": [{"workspace_id": "a"}, {"workspace_id": "w", "tokens": {"owner": "a"}}],
        "panes": [{"workspace_id": "a", "pane_id": "p0", "tokens": {"role": "architect"}}],
        "agents": [
            {"workspace_id": "a", "pane_id": "p0", "name": "Arch", "agent": "claude", "agent_status": "idle", "tokens": {"role": "architect"}},
            {"workspace_id": "w", "pane_id": "p1", "name": "w1", "agent": "codex", "agent_status": "idle", "tokens": {}}
        ]
    }));
    let groups = Groups::resolve(&data, Groups::default());
    let asking = HashSet::from([(Some("w".into()), Some("p1".into()))]);
    let snap = project(&data, &groups, &HashMap::new(), &asking, 100, false);
    assert_eq!(snap.groups[0].workers[0].state, AgentState::Waiting);
}

#[test]
fn caps_at_max_agents_and_tracks_omitted() {
    let workspaces: Vec<_> = (0..150)
        .map(|i| json!({"workspace_id": format!("w{i}"), "label": format!("A{i}")}))
        .collect();
    let panes: Vec<_> = (0..150)
        .map(|i| json!({"workspace_id": format!("w{i}"), "pane_id": format!("p{i}"), "tokens": {"role": "architect"}}))
        .collect();
    let agents: Vec<_> = (0..150)
        .map(|i| json!({"workspace_id": format!("w{i}"), "pane_id": format!("p{i}"), "name": format!("Arch{i}"), "agent": "claude", "agent_status": "working", "tokens": {"role": "architect"}}))
        .collect();
    let data = snapshot_of(json!({"workspaces": workspaces, "panes": panes, "agents": agents}));
    let groups = Groups::resolve(&data, Groups::default());
    let snap = project(&data, &groups, &HashMap::new(), &HashSet::new(), 100, false);
    assert_eq!(snap.total_shown(), MAX_AGENTS);
    assert_eq!(snap.omitted, 150 - MAX_AGENTS);
}

#[test]
fn stale_preserves_last_ok_and_differs_from_live_view() {
    let live = AgentsSnapshot {
        rev: 1,
        captured_utc: 1200,
        status: SourceStatus::Live,
        coordinator: None,
        groups: Vec::new(),
        others: Vec::new(),
        omitted: 0,
        order_degraded: false,
    };
    let stale = mark_stale(&live, 1220);
    assert_eq!(stale.status, SourceStatus::Stale { last_ok_utc: 1200 });
    assert!(stale.is_stale());
    assert!(!live.same_view(&stale));
    let next_minute = AgentsSnapshot {
        captured_utc: 1260,
        ..live.clone()
    };
    assert!(!live.same_view(&next_minute));
    let same_minute = AgentsSnapshot {
        rev: 2,
        captured_utc: 1205,
        ..live.clone()
    };
    assert!(live.same_view(&same_minute));
    let down = unavailable(1300);
    assert_eq!(down.status, SourceStatus::Unavailable { since_utc: 1300 });
    assert!(down.is_stale());
}

#[test]
fn state_and_family_labels_are_fixed_plain_words() {
    for (state, text, dot) in [
        (AgentState::Working, "Working", "g"),
        (AgentState::Waiting, "Waiting for answer", "o"),
        (AgentState::Done, "Done", ""),
        (AgentState::Idle, "Idle", ""),
        (AgentState::Unknown, "Status unknown", ""),
    ] {
        assert_eq!((state.label(), state.dot_class()), (text, dot));
    }
    for (family, label, class) in [
        (AiFamily::Claude, "Claude", "ai-claude"),
        (AiFamily::Codex, "Codex", "ai-codex"),
        (AiFamily::Gemini, "Gemini", "ai-gemini"),
        (AiFamily::Pi, "Pi", "ai-pi"),
        (AiFamily::Cursor, "Cursor", "ai-other"),
        (AiFamily::Other("Custom".into()), "Custom", "ai-other"),
        (AiFamily::Unknown, "Unknown AI", "ai-other"),
    ] {
        assert_eq!((family.label(), family.css_class()), (label, class));
    }
}

#[test]
fn role_labels_and_model_caps_hold() {
    let row = |role, owner: Option<&str>| AgentRow {
        id: "a0".into(),
        name: "n".into(),
        role,
        owner_name: owner.map(str::to_owned),
        state: AgentState::Working,
        family: AiFamily::Claude,
        model: None,
        band: 0,
    };
    assert_eq!(row(Role::Coordinator, None).role_text(), "Coordinator");
    assert_eq!(row(Role::Architect, None).role_text(), "Architect");
    assert_eq!(
        row(Role::Worker, Some("Harbor")).role_text(),
        "Worker of Harbor"
    );
    assert_eq!(row(Role::Worker, None).role_text(), "Worker");
    assert_eq!(
        (sanitize("x", MAX_MODEL), sanitize("y", MAX_FAMILY)),
        ("x".into(), "y".into())
    );
}
