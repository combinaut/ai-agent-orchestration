use super::{
    BTreeMap, Client, Duration, Error, Path, PathBuf, Result, Status, Submission, Values, watch,
};
use crate::domain::open_work::owners;
use std::time::Instant;
pub(super) fn owners(cfg: &Values) -> Result<BTreeMap<String, String>> {
    let client = Client::new(cfg, Some(Instant::now() + Duration::from_secs(10)));
    owners::architects(&client)
        .map(|mut a| {
            let stable = a
                .names
                .values()
                .filter_map(|id| {
                    crate::external::status_file::stem(id).map(|name| (name, id.clone()))
                })
                .collect::<Vec<_>>();
            a.names.extend(stable);
            a.names
        })
        .map_err(|e| Error::Invalid(e.to_string()))
}
pub(in crate::watchers::todo) fn directory(
    root: &Path,
    cfg: &Values,
    key: &str,
    name: &str,
) -> PathBuf {
    if cfg[key].is_empty() {
        root.join(name)
    } else {
        PathBuf::from(&cfg[key])
    }
}
pub(super) fn present(claude: &Path, cfg: &Values, row: &Submission) -> Result<bool> {
    let dir = crate::external::status_file::directory(claude, &cfg["ORCH_USER_TODO_STATUS_DIR"]);
    let text = watch::read(&dir.join(format!("{}.md", row.architect)), 256 * 1024)?;
    Ok(
        matches!(super::super::status::parse(&text),Status::Active(items) if items.contains(&row.text)),
    )
}
