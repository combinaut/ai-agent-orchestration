use super::*;
use crate::domain::agents::COORDINATOR_BAND;
use serde_json::json;

fn twin_snapshot(include_first: bool) -> Snapshot {
    let mut workspaces = vec![json!({"workspace_id": "w-a", "label": "Harbor"})];
    let mut agents = vec![
        json!({"workspace_id": "w-a", "pane_id": "p-a", "name": "Harbor", "agent": "claude", "agent_status": "working", "tokens": {"role": "architect"}}),
    ];
    if include_first {
        workspaces.push(json!({"workspace_id": "w-1", "label": "t1", "tokens": {"owner": "w-a"}}));
        agents.push(json!({"workspace_id": "w-1", "pane_id": "pane-twin-1", "name": "Twin", "agent": "claude", "agent_status": "working", "tokens": {}}));
    }
    workspaces.push(json!({"workspace_id": "w-2", "label": "t2", "tokens": {"owner": "w-a"}}));
    agents.push(json!({"workspace_id": "w-2", "pane_id": "pane-twin-2", "name": "Twin", "agent": "claude", "agent_status": "working", "tokens": {}}));
    snapshot_of(json!({
        "workspaces": workspaces,
        "panes": [{"workspace_id": "w-a", "pane_id": "p-a", "tokens": {"role": "architect"}}],
        "agents": agents
    }))
}

#[test]
fn stable_pane_keys_survive_sibling_removal_without_leaking_pane_id() {
    let models = HashMap::from([
        ("pane-twin-1".into(), "model-3".into()),
        ("pane-twin-2".into(), "model-4".into()),
    ]);
    let snap1 = twin_snapshot(true);
    let groups1 = Groups::resolve(&snap1, Groups::default());
    let before = project(&snap1, &groups1, &models, &HashSet::new(), 100, false).0;
    let (w1, w2) = (&before.groups[0].workers[0], &before.groups[0].workers[1]);
    assert_ne!(w1.id, w2.id);
    assert!(!w2.id.contains("pane-twin-2"));

    let snap2 = twin_snapshot(false);
    let groups2 = Groups::resolve(&snap2, Groups::default());
    let after = project(&snap2, &groups2, &models, &HashSet::new(), 100, false).0;
    assert_eq!(after.groups[0].workers[0].id, w2.id);
    assert_eq!(after.groups[0].workers[0].model.as_deref(), Some("model-4"));
}

#[test]
fn pinned_worker_cannot_displace_coordinator() {
    let data = snapshot_of(json!({
        "workspaces": [{"workspace_id": "w-coord", "label": "Coordinator"}],
        "panes": [
            {"workspace_id": "w-coord", "pane_id": "p-worker", "tokens": {"role": "worker"}},
            {"workspace_id": "w-coord", "pane_id": "p-coord", "tokens": {"role": "coordinator"}}
        ],
        "agents": [
            {"workspace_id": "w-coord", "pane_id": "p-worker", "name": "helper", "agent": "codex", "agent_status": "working", "tokens": {}},
            {"workspace_id": "w-coord", "pane_id": "p-coord", "name": "Coordinator", "agent": "claude", "agent_status": "working", "tokens": {"role": "coordinator"}}
        ]
    }));
    let groups = Groups::resolve(&data, Groups::default());
    let snap = project(&data, &groups, &HashMap::new(), &HashSet::new(), 100, false).0;
    let coord = snap.coordinator.as_ref().unwrap();
    assert_eq!(coord.name, "Coordinator");
    assert_eq!(coord.role, Role::Coordinator);
    assert_eq!(coord.band, u8::try_from(COORDINATOR_BAND).unwrap());
    assert_eq!(snap.others.len(), 1);
    assert_eq!(snap.others[0].name, "helper");
    assert_eq!(snap.others[0].role, Role::Worker);
    assert_eq!(snap.others[0].band, ORPHAN_BAND);
    let coord_count = snap
        .all_rows()
        .filter(|r| r.role == Role::Coordinator)
        .count();
    assert_eq!(coord_count, 1);
}

#[test]
fn remote_labels_keep_basenames_and_surrounding_text() {
    let data = snapshot_of(json!({
        "workspaces": [
            {"workspace_id": "w1", "label": "/Users/Fixture/Documents/Example"},
            {"workspace_id": "w2", "label": "Harbor"},
            {"workspace_id": "w3", "label": "Harbor"},
            {"workspace_id": "w4", "label": "Safe"}
        ],
        "panes": [],
        "agents": [
            {"workspace_id": "w1", "pane_id": "p1", "name": "/Users/Fixture/Documents/Example", "agent": "claude", "agent_status": "working", "tokens": {}},
            {"workspace_id": "w2", "pane_id": "p2", "name": "tide-fix", "terminal_title": "/Users/me/secret", "agent": "codex", "agent_status": "working", "tokens": {}},
            {"workspace_id": "w3", "pane_id": "p3", "name": "API_KEY=ghp_1234567890abcdef", "agent": "claude", "agent_status": "working", "tokens": {}},
            {"workspace_id": "w4", "pane_id": "p4", "name": "A&B <row>", "agent": "claude", "agent_status": "working", "tokens": {}}
        ]
    }));
    let groups = Groups::resolve(&data, Groups::default());
    let snap = project(&data, &groups, &HashMap::new(), &HashSet::new(), 100, false).0;
    assert_eq!(snap.others[0].name, "Example");
    assert!(!snap.others[0].name.contains("Fixture"));
    assert_eq!(snap.others[1].name, "secret");
    assert_eq!(snap.others[2].name, "API_KEY=[hidden]");
    assert_eq!(snap.others[3].name, "A&B <row>");
}

#[test]
fn tagged_coordinator_wins_over_earlier_roleless_name_match() {
    let data = snapshot_of(json!({
        "workspaces": [{"workspace_id": "w-coord", "label": "Coordinator"}],
        "panes": [
            {"workspace_id": "w-coord", "pane_id": "p-real", "tokens": {"role": "coordinator"}}
        ],
        "agents": [
            {"workspace_id": "w-coord", "pane_id": "p-fake", "name": "Coordinator", "agent": "claude", "agent_status": "idle", "tokens": {}},
            {"workspace_id": "w-coord", "pane_id": "p-real", "name": "Lead", "agent": "claude", "agent_status": "working", "tokens": {"role": "coordinator"}}
        ]
    }));
    let models = HashMap::from([
        ("p-fake".into(), "wrong-model".into()),
        ("p-real".into(), "real-model".into()),
    ]);
    let groups = Groups::resolve(&data, Groups::default());
    let snap = project(&data, &groups, &models, &HashSet::new(), 100, false).0;
    let coord = snap.coordinator.as_ref().unwrap();
    assert_eq!(coord.model.as_deref(), Some("real-model"));
    assert_eq!(coord.state, AgentState::Working);
    assert_eq!(snap.others.len(), 1);
    assert_eq!(snap.others[0].model.as_deref(), Some("wrong-model"));

    let no_tagged = snapshot_of(json!({
        "workspaces": [{"workspace_id": "w-fake", "label": "Other"}],
        "panes": [{"workspace_id": "w-fake", "pane_id": "p-fake", "tokens": {"role": "worker"}}],
        "agents": [{"workspace_id": "w-fake", "pane_id": "p-fake", "name": "Coordinator", "agent": "claude", "agent_status": "idle", "tokens": {}}]
    }));
    let g2 = Groups::resolve(&no_tagged, Groups::default());
    let s2 = project(&no_tagged, &g2, &models, &HashSet::new(), 100, false).0;
    assert!(s2.coordinator.is_none());
    assert_eq!(s2.others.len(), 1);
    assert_eq!(s2.others[0].role, Role::Worker);
}

#[test]
fn projected_model_and_family_are_capped_in_characters() {
    let mut data = sample_snapshot();
    data.agents[3]["agent"] = json!("界".repeat(60));
    let models = HashMap::from([("p3".into(), "界".repeat(60))]);
    let groups = Groups::resolve(&data, Groups::default());
    let snap = project(&data, &groups, &models, &HashSet::new(), 100, false).0;
    assert_eq!(snap.others[0].model, Some(format!("{}…", "界".repeat(47))));
    assert_eq!(
        snap.others[0].family,
        AiFamily::Other(format!("{}…", "界".repeat(23)))
    );
}
