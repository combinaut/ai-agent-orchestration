use super::{Error, Hooks, Path, Record, Value, array};
impl Record {
    pub(in crate::external::setup::uninstall) fn adopt_permissions(
        &mut self,
        settings: &Path,
        doc: &Value,
    ) -> Result<(), Error> {
        let bind = |dir: &str| {
            format!(
                "Bash(python3 {dir}/coordinator/watchers/bind-self.py --output {dir}/coordinator/watchers/bindings/*)"
            )
        };
        let claude = super::super::apply::parent(settings)?;
        let rules = [
            bind("~/.claude"),
            bind(&claude.to_string_lossy()),
            "Bash(heavy-slot stop *)".into(),
        ];
        let allow: Vec<_> = array(&doc["permissions"]["allow"])
            .filter(|v| rules.iter().any(|rule| *v == rule))
            .cloned()
            .collect();
        if allow.is_empty() {
            return Ok(());
        }
        let entry = self.hooks.get_or_insert(Hooks {
            path: settings.canonicalize()?,
            commands: vec![],
            allow: vec![],
            status: None,
            created: false,
        });
        for rule in allow {
            if !entry.allow.contains(&rule) {
                entry.allow.push(rule);
            }
        }
        Ok(())
    }
}
