use serde::Deserialize;

use super::{Agent, Coverage, Error, Result, Role, Script};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    worker_session: String,
    head: String,
    nonce: String,
    base: String,
    pr: String,
    #[serde(default, deserialize_with = "job_field")]
    sweep_agents: Option<usize>,
    #[serde(default, deserialize_with = "job_field")]
    sweep_index: Option<usize>,
}

fn job_field<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<usize>, D::Error> {
    usize::deserialize(d).map(Some)
}

impl Agent<'_> {
    pub(super) fn binding(
        &self,
        script: &Script,
        brief: &str,
        seen: &Coverage,
    ) -> Result<Option<usize>> {
        let mut lines = brief.lines().skip(1);
        let head = self.record.head.as_str();
        let marker = format!("finalize-sweep {} {head}", self.role.name());
        if lines.next() != Some(marker.as_str()) {
            return Err(Error::Marker);
        }
        let raw = lines
            .next()
            .and_then(|s| s.strip_prefix("Sweep binding: "))
            .ok_or(Error::Binding("line is missing"))?;
        let binding: Binding =
            serde_json::from_str(raw).map_err(|e| Error::BindingJson(e.to_string()))?;
        for (actual, expected, reason) in [
            (
                binding.worker_session.as_str(),
                self.session,
                "worker_session differs",
            ),
            (&binding.head, head, "head differs"),
            (&binding.nonce, script.nonce.as_str(), "nonce differs"),
            (&binding.base, self.record.base.as_str(), "base differs"),
            (&binding.pr, script.pr.as_str(), "PR differs"),
        ] {
            if actual != expected {
                return Err(Error::Binding(reason));
            }
        }
        match self.role {
            Role::Validator if binding.sweep_agents.is_some() || binding.sweep_index.is_some() => {
                Err(Error::Binding("contains sweep job fields for a validator"))
            }
            Role::Validator => Ok(None),
            Role::Sweep => job_index(&binding, script, seen).map(Some),
        }
    }
}

fn job_index(binding: &Binding, script: &Script, seen: &Coverage) -> Result<usize> {
    if binding.sweep_agents != Some(script.agents.len()) {
        return Err(Error::JobCount);
    }
    let index = binding.sweep_index.ok_or(Error::JobIndex)?;
    if index >= script.agents.len() {
        return Err(Error::JobIndex);
    }
    if seen.jobs.contains(&index) {
        return Err(Error::RepeatedJob);
    }
    Ok(index)
}
