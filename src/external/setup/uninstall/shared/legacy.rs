use super::{Error, Hooks, Path, Record, Value, array, commands};

fn managed(hook: &Value) -> bool {
    const GUARD: &str = "python3 ~/.claude/hooks/guard-bash.py";
    let Some(cmd) = hook["command"].as_str() else {
        return false;
    };
    cmd == "bash ~/.claude/hooks/orch-update-check.sh"
        || cmd == GUARD
        || cmd.starts_with("ORCH_CONFIG=")
            && cmd
                .strip_suffix(GUARD)
                .is_some_and(|prefix| prefix.ends_with(' '))
}

fn permissions(claude: &Path, doc: &Value) -> Vec<Value> {
    let bind = |dir: &str| {
        format!(
            "Bash(python3 {dir}/coordinator/watchers/bind-self.py --output {dir}/coordinator/watchers/bindings/*)"
        )
    };
    let rules = [
        bind("~/.claude"),
        bind(&claude.to_string_lossy()),
        "Bash(heavy-slot stop *)".into(),
    ];
    array(&doc["permissions"]["allow"])
        .filter(|v| rules.iter().any(|rule| *v == rule))
        .cloned()
        .collect()
}

impl Record {
    pub(in crate::external::setup::uninstall) fn adopt_hooks(
        &mut self,
        settings: &Path,
        doc: &Value,
    ) -> Result<(), Error> {
        let commands: Vec<_> = commands(doc).filter(|v| managed(v)).cloned().collect();
        let allow = permissions(super::super::apply::parent(settings)?, doc);
        let status = doc
            .get("statusLine")
            .filter(|v| v["command"] == "bash ~/.claude/statusline-command.sh")
            .cloned();
        if !commands.is_empty() || !allow.is_empty() || status.is_some() {
            let path = settings.canonicalize()?;
            self.profiles.insert(
                path.clone(),
                Hooks {
                    path,
                    commands,
                    allow,
                    status,
                    created: false,
                    original: None,
                    added_keys: vec![],
                },
            );
        }
        Ok(())
    }
}
