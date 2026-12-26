use super::{BTreeMap, Status};
pub(super) fn with_live(
    dir: &std::path::Path,
    herdr: &str,
) -> super::Result<BTreeMap<String, Status>> {
    let mut statuses = super::collect(dir)?;
    for (source, questions) in crate::external::todo::live::read(herdr) {
        let status = statuses
            .entry(source)
            .or_insert_with(|| Status::Active(Vec::new()));
        if let Status::Active(items) = status {
            items.extend(questions);
        }
    }
    Ok(statuses)
}
