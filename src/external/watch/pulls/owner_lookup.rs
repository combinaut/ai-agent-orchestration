use super::{BTreeMap, Local, Path, Result, agents, invalid, open_work, owners, statuses};
pub(super) fn resolve_owners(
    client: &agents::Client,
    work: &open_work::Work,
    git: &Local,
    status: &Path,
) -> Result<BTreeMap<String, String>> {
    let architects = owners::architects(client).map_err(invalid)?;
    let mut owners = statuses(status, &architects).map_err(invalid)?.names;
    owners.extend(owners::branch_ids(work, git).map_err(invalid)?);
    Ok(owners)
}
