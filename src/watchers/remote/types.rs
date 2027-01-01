use crate::domain::remote::{
    agents::AgentsSnapshot, machine::MachineSnapshot, prs::PrsSnapshot, todo::TodoSnapshot,
};
use std::sync::Arc;

#[cfg(test)]
pub(crate) type Source = Arc<dyn Fn(u64) -> Result<AgentsSnapshot, String> + Send + Sync>;
pub(crate) type MultiSource = Box<dyn FnMut(u64, bool) -> Collected + Send>;
pub(crate) type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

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
    pub(crate) todo: TodoSnapshot,
    pub(crate) prs: PrsSnapshot,
    pub(crate) machine: MachineSnapshot,
}
