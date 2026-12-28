use super::{Groups, Session, Snapshot, io, json};
use crate::domain::agents::tags::{self, Update};
use std::path::Path;

const MAX_UPDATES: usize = 4;

impl Session {
    pub(super) fn restore_tags(&self, data: &Snapshot, groups: &mut Groups) -> io::Result<()> {
        let mut live = tags::capture(data, |path| {
            let path = Path::new(path);
            if !path.is_absolute() {
                return None;
            }
            path.canonicalize().ok()?.to_str().map(str::to_owned)
        });
        let updates = tags::restore(&groups.tags, &mut live);
        let complete = updates.len() <= MAX_UPDATES;
        for update in updates.into_iter().take(MAX_UPDATES) {
            let (method, params) = match update {
                Update::Role(id, role) => (
                    "pane.report_metadata",
                    json!({"pane_id":id,"source":"orchestrate","tokens":{"role":role}}),
                ),
                Update::Owner(id, owner) => (
                    "workspace.report_metadata",
                    json!({"workspace_id":id,"source":"orchestrate","tokens":{"owner":owner}}),
                ),
            };
            self.call(method, &params)?;
        }
        if complete {
            groups.tags = live;
        }
        Ok(())
    }
}
