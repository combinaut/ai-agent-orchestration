use crate::domain::remote::{
    agents::AgentsSnapshot, machine::MachineSnapshot, prs::PrsSnapshot, todo::TodoSnapshot,
};
use std::sync::Arc;

#[cfg(test)]
pub(crate) type Source = Arc<dyn Fn(u64) -> Result<AgentsSnapshot, String> + Send + Sync>;
pub(crate) type MultiSource = Box<dyn FnMut(u64, bool) -> Collected + Send>;
pub(crate) type Render = Arc<dyn Fn(&AgentsSnapshot) -> String + Send + Sync>;
pub(crate) type TodoRender = Arc<dyn Fn(&TodoSnapshot) -> String + Send + Sync>;
pub(crate) type PrsRender = Arc<dyn Fn(&PrsSnapshot) -> String + Send + Sync>;
pub(crate) type MachineRender = Arc<dyn Fn(&MachineSnapshot) -> String + Send + Sync>;
pub(crate) type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

pub(crate) struct Renderers {
    pub(crate) agents: Render,
    pub(crate) todo: TodoRender,
    pub(crate) prs: PrsRender,
    pub(crate) machine: MachineRender,
}

pub(crate) type Medium<T> = Option<Result<T, (&'static str, u64)>>;
pub(crate) struct Collected {
    pub(crate) agents: Result<AgentsSnapshot, String>,
    pub(crate) todo: Result<TodoSnapshot, String>,
    pub(crate) prs: Medium<PrsSnapshot>,
    pub(crate) machine: Medium<MachineSnapshot>,
}

#[derive(Clone, Debug)]
pub(crate) struct Published {
    pub(crate) snapshot: AgentsSnapshot,
    pub(crate) fragment: String,
    pub(crate) todo: TodoSnapshot,
    pub(crate) todo_fragment: String,
    pub(crate) prs: PrsSnapshot,
    pub(crate) prs_fragment: String,
    pub(crate) machine: MachineSnapshot,
    pub(crate) machine_fragment: String,
}
