use super::{Error, Result};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;

#[derive(Deserialize)]
struct File {
    path: String,
    lines: Option<u64>,
}
#[derive(Deserialize)]
pub(super) struct Slice {
    name: Option<Value>,
    lines: u64,
    files: Vec<File>,
}

pub(super) fn check_plan(plan: &[Slice], count: usize) -> Result<()> {
    if plan.is_empty() || plan.len() != count {
        return Err(Error::PlanCount);
    }
    let mut paths = HashSet::new();
    plan.iter().try_for_each(|slice| slice.check(&mut paths))
}

impl Slice {
    fn check<'a>(&'a self, paths: &mut HashSet<&'a str>) -> Result<()> {
        let binary = self.name.as_ref().and_then(Value::as_str) == Some("binary");
        let lines = self.files.iter().try_fold(0_u64, |sum, file| {
            sum.checked_add(file.check(binary, paths)?)
                .ok_or(Error::Overflow)
        })?;
        if self.files.is_empty() || lines != self.lines {
            return Err(Error::LineTotal);
        }
        if lines > 400 && self.files.len() > 1 {
            return Err(Error::Oversized);
        }
        Ok(())
    }
}

impl File {
    fn check<'a>(&'a self, binary: bool, paths: &mut HashSet<&'a str>) -> Result<u64> {
        if !paths.insert(&self.path) {
            return Err(Error::DuplicatePath(self.path.clone()));
        }
        if binary != self.lines.is_none() {
            return Err(Error::Binary);
        }
        Ok(self.lines.unwrap_or_default())
    }
}
