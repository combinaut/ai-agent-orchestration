use super::Alert;
use crate::{
    external::watch::read,
    watchers::{Error, Result},
};
use regex::Regex;
use std::{fs, io, path::Path};

pub(super) fn directory(cfg: &super::Values) -> Result<std::path::PathBuf> {
    let path = crate::paths::Paths::from_env().map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(match cfg["ORCH_HEAVY_SLOTS_DIR"].as_str() {
        "" => path.claude.root().join("heavy-slots"),
        dir => dir.into(),
    })
}
pub(super) fn take(dir: &Path, now: i64) -> Result<(Vec<Alert>, Option<std::path::PathBuf>)> {
    let claim = dir.join(".events.claim.orch");
    if !claim.try_exists()? {
        match fs::rename(dir.join(".events"), &claim) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((vec![], None)),
            Err(e) => return Err(e.into()),
        }
    }
    let data = read(&claim, 128 * 1024)?;
    let result = events(&data, now)?;
    Ok((result, Some(claim)))
}
fn events(text: &str, now: i64) -> Result<Vec<Alert>> {
    let pattern = Regex::new(
        r"^(\d{1,12}) (SLOT (?:WAIT|FAIL|KILLED|RUNLONG) [A-Za-z0-9_.-]+ pid=\S+ [ -~]*)$",
    )
    .map_err(|e| Error::Invalid(e.to_string()))?;
    let mut alerts = text
        .lines()
        .rev()
        .filter_map(|s| {
            let fields = pattern.captures(s)?;
            let at = fields[1].parse::<i64>().ok()?;
            (now.saturating_sub(at) <= 900).then(|| Alert::start(&fields[2]))
        })
        .take(100)
        .collect::<Vec<_>>();
    alerts.reverse();
    Ok(alerts)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uncommitted_slot_event_is_read_again() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join(".events"), "100 SLOT WAIT abc pid=3 test").unwrap();
        let (alerts, claim) = take(d.path(), 110).unwrap();
        assert_eq!(alerts.len(), 1);
        assert_eq!(take(d.path(), 111).unwrap().0, alerts);
        fs::remove_file(claim.unwrap()).unwrap();
        assert_eq!(take(d.path(), 112).unwrap().0, Vec::<Alert>::new());
    }
    #[test]
    fn events_during_sampling_survive() {
        let alerts = events(
            "1001 SLOT KILLED abc pid=3 test\n1002 SLOT RUNLONG abc pid=3 test",
            1000,
        )
        .unwrap();
        assert_eq!(alerts.len(), 2);
    }
    #[test]
    fn recent_events_only() {
        let data = "99 SLOT FAIL abc pid=3 test\n100 SLOT WAIT abc pid=3 test\n1000 SLOT KILLED abc pid=3 test";
        let alerts = events(data, 1000).unwrap();
        assert_eq!(alerts.len(), 2);
        assert_eq!(alerts[1].text, "SLOT KILLED abc pid=3 test");
    }
}
