use super::*;
use crate::domain::remote::agents::{AgentRow, AiFamily};
use serde_json::json;

fn identity(role: Role, workspace: &str, pane: &str, name: &str) -> Binding {
    let row = AgentRow {
        id: pane.into(),
        seat: String::new(),
        role,
        name: "display alias".into(),
        state: AgentState::Working,
        task: None,
        owner_name: None,
        family: AiFamily::Claude,
        model: None,
        band: 1,
    };
    let agent = json!({"workspace_id":workspace,"name":name,"agent":"claude","agent_session":{"value":"session"}});
    bind(&agent, &row).unwrap()
}

#[test]
fn roles_match_across_panes_only_in_the_same_workspace() {
    for role in [Role::Coordinator, Role::Architect, Role::Worker] {
        let old = identity(role, "w", "p", "first");
        let next = identity(role, "w", "q", "first");
        assert_eq!(old.role, next.role);
        assert_ne!(old.generation, next.generation);
        assert_ne!(old.role, identity(role, "x", "q", "first").role);
        assert_eq!(
            old.role == identity(role, "w", "q", "second").role,
            role != Role::Worker
        );
    }
}
