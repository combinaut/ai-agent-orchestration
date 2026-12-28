use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::{Number, Value};

use super::findings::{Entries, Finding, Verdict, findings};
use super::plan::{Slice, check_plan};
use super::record::{PullRequest, lower_hex};
use super::{Error, Result, Runtime, Sha};

#[derive(Deserialize)]
struct Tree {
    head: String,
    status: String,
    diff: String,
    cached: String,
    untracked: HashMap<String, Value>,
    untracked_hash: String,
}

impl Tree {
    fn clean(&self, head: &Sha) -> bool {
        const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        self.head == head.as_str()
            && self.status == EMPTY
            && self.diff == EMPTY
            && self.cached == EMPTY
            && self.untracked.is_empty()
            && self.untracked_hash
                == "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
    }
}

#[derive(Deserialize)]
pub(super) struct Manifest {
    clean: bool,
    mode: String,
    slices: usize,
    sweep_agents: usize,
    validators: usize,
    verdicts: HashMap<Verdict, usize>,
    version: Number,
    run_nonce: String,
    pr: String,
    runtime: Runtime,
    model: String,
    kind: String,
    tree: Tree,
    plan: Vec<Slice>,
    pr_text: Number,
    sweep_agent_ids: Vec<String>,
    items: Vec<Finding>,
    dropped: Vec<Finding>,
    open_fix: usize,
    deviation: Value,
}

pub(super) struct Script {
    pub(super) nonce: String,
    pub(super) pr: PullRequest,
    pub(super) runtime: Runtime,
    pub(super) agents: Vec<String>,
    pub(super) entries: Entries,
}

fn distinct(ids: &[String], count: usize) -> bool {
    ids.len() == count
        && ids.iter().all(|id| !id.is_empty())
        && ids.iter().collect::<HashSet<_>>().len() == count
}

impl Manifest {
    pub(super) fn validate(
        self,
        head: &Sha,
        validators: &[String],
        count: usize,
    ) -> Result<Script> {
        self.check_header(head)?;
        let pr = PullRequest::try_from(self.pr)?;
        if self.model.is_empty() {
            return Err(Error::Model);
        }
        check_plan(&self.plan, self.slices)?;
        check_agents(
            self.sweep_agents,
            self.slices,
            &self.sweep_agent_ids,
            validators,
            self.validators,
        )?;
        let entries = findings(
            self.items,
            self.dropped,
            self.verdicts,
            self.open_fix,
            count,
        )?;
        Ok(Script {
            nonce: self.run_nonce,
            pr,
            runtime: self.runtime,
            agents: self.sweep_agent_ids,
            entries,
        })
    }

    fn check_header(&self, head: &Sha) -> Result<()> {
        if self.version.as_u64() != Some(1) {
            return Err(Error::Version);
        }
        if self.kind != "full" {
            return Err(Error::Kind);
        }
        if self.mode != "agents" {
            return Err(Error::Mode);
        }
        if self.pr_text.as_u64() != Some(1) {
            return Err(Error::PrText);
        }
        if !self.deviation.is_null() {
            return Err(Error::Deviation);
        }
        if !self.clean || !self.tree.clean(head) {
            return Err(Error::DirtyTree);
        }
        if !lower_hex(&self.run_nonce, 32) {
            return Err(Error::Nonce);
        }
        Ok(())
    }
}

fn check_agents(
    count: usize,
    slices: usize,
    ids: &[String],
    validators: &[String],
    expected: usize,
) -> Result<()> {
    if count != 2 * slices + 1 || !distinct(ids, count) {
        return Err(Error::Agents);
    }
    let agents: HashSet<_> = ids.iter().collect();
    if !distinct(validators, expected) || validators.iter().any(|id| agents.contains(id)) {
        return Err(Error::Validators);
    }
    Ok(())
}
