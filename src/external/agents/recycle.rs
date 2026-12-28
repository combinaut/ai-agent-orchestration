use super::{Result, Value, Values};
use crate::domain::agents::recycle::{Policy, decide};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

pub(crate) fn run(settings: &Values, home: &Path) -> Result<()> {
    let mut bytes = vec![];
    io::stdin()
        .lock()
        .take(1024 * 1024)
        .read_to_end(&mut bytes)?;
    let input: Value = serde_json::from_slice(&bytes)?;
    let cache = if input["value"]["model"]
        .as_str()
        .is_some_and(|s| s.starts_with("gpt-"))
    {
        fs::read(home.join(".codex/models_cache.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    } else {
        Value::Null
    };
    println!(
        "{}",
        decide(&Policy::try_from(settings)?, &input, &cache).label()
    );
    Ok(())
}
