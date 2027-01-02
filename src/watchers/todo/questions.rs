use super::{BTreeMap, Status};
pub(super) struct Snapshot {
    pub(super) corrections: super::corrections::Corrections,
    pub(super) statuses: BTreeMap<String, Status>,
    pub(super) agents: Option<Vec<serde_json::Value>>,
}

pub(super) fn with_live(dir: &std::path::Path, herdr: &str) -> super::Result<Snapshot> {
    let mut corrections = super::corrections::Corrections::default();
    let mut statuses = super::read_statuses(dir, &mut corrections)?;
    let agents = crate::external::todo::live::agents(herdr);
    for (source, questions) in
        crate::external::todo::live::read(agents.as_deref().unwrap_or_default())
    {
        let status = statuses
            .entry(source)
            .or_insert_with(|| Status::Active(Vec::new()));
        if let Status::Active(items) = status {
            items.extend(questions);
        }
    }
    Ok(Snapshot {
        corrections,
        statuses,
        agents,
    })
}
