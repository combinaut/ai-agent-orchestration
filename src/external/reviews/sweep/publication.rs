use super::{Outcome, fail, tree};
use crate::{
    domain::reviews::{
        Record,
        gate::{Pr, evidence::record_id, field},
        sweep::comment,
    },
    external::github::Client,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
pub(super) fn paths(pr: &Pr, head: &str, output: Option<&Path>) -> Outcome<Vec<PathBuf>> {
    let cache = super::super::cache_root().ok_or_else(|| fail("missing HOME"))?;
    let root = cache.join("review-prs/sweeps");
    let path = root
        .join(&pr.repo)
        .join(pr.number.to_string())
        .join(format!("{head}.json"));
    let top = env::current_dir()
        .map_err(fail)?
        .canonicalize()
        .map_err(fail)?;
    let output = output.map(resolve_parent).transpose()?;
    outside(&path, &top, "the record cache")?;
    if let Some(file) = &output {
        outside(file, &top, "--record")?;
        if file.starts_with(resolve(&root)?) {
            return Err(fail("--record must be outside the sweep cache"));
        }
    }
    Ok(std::iter::once(path).chain(output).collect())
}
fn resolve_parent(path: &Path) -> Outcome<PathBuf> {
    let parent = path.parent().ok_or_else(|| fail("missing parent"))?;
    let name = path.file_name().ok_or_else(|| fail("missing filename"))?;
    Ok(resolve(parent)?.join(name))
}
fn resolve(path: &Path) -> Outcome<PathBuf> {
    let existing = path
        .ancestors()
        .find(|p| p.exists())
        .ok_or_else(|| fail("missing parent"))?;
    let suffix = path.strip_prefix(existing).map_err(fail)?;
    Ok(existing.canonicalize().map_err(fail)?.join(suffix))
}
fn outside(path: &Path, top: &Path, label: &str) -> Outcome<()> {
    let parent = path.parent().ok_or_else(|| fail("missing parent"))?;
    if parent
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(fail("ambiguous output path"));
    }
    let existing = parent
        .ancestors()
        .find(|p| p.exists())
        .ok_or_else(|| fail("missing parent"))?;
    if existing.canonicalize().map_err(fail)?.starts_with(top)
        || path.canonicalize().is_ok_and(|p| p.starts_with(top))
    {
        return Err(fail(format!(
            "{label} {} is inside the checkout; write it outside",
            path.display()
        )));
    }
    Ok(())
}
pub(super) fn compare(before: &Value, when: &str) -> Outcome<()> {
    compare_tree(before, &tree()?, when)
}
fn compare_tree(before: &Value, after: &Value, when: &str) -> Outcome<()> {
    let moved = [
        "head",
        "status",
        "diff",
        "cached",
        "untracked",
        "untracked_hash",
    ]
    .into_iter()
    .filter(|k| after[*k] != before[*k])
    .collect::<Vec<_>>();
    if moved.is_empty() {
        return Ok(());
    }
    Err((
        2,
        format!(
            "the tree changed while the agents ran ({when}): {}; an agent broke the report-only rule",
            moved.join(", ")
        ),
    ))
}
fn stage(path: &Path, text: &str) -> Outcome<NamedTempFile> {
    let parent = path.parent().ok_or_else(|| fail("missing parent"))?;
    fs::create_dir_all(parent).map_err(fail)?;
    outside(path, &env::current_dir().map_err(fail)?, "record")?;
    let file = NamedTempFile::new_in(parent).map_err(fail)?;
    fs::write(file.path(), text).map_err(fail)?;
    Ok(file)
}
pub(super) fn publish(
    client: &Client,
    paths: &[PathBuf],
    record: &Value,
    post: Option<&Pr>,
) -> Outcome<()> {
    let path = save(paths, record, tree)?;
    println!("RECORD_ID {}", record_id(record));
    println!("RECORD {}", path.display());
    if let Some(pr) = post {
        post_comment(client, pr, record)?;
    }
    println!(
        "OK open_fix={} kept={} findings={}",
        record["open_fix"],
        record["items"].as_array().map_or(0, Vec::len),
        record["findings"]
    );
    Ok(())
}
fn post_comment(client: &Client, pr: &Pr, record: &Value) -> Outcome<()> {
    let trailer = super::super::attribution_trailer().map_err(fail)?;
    let body = comment::body(record, trailer).map_err(|s| (5, s))?;
    let endpoint = format!("repos/{}/issues/{}/comments", pr.repo, pr.number);
    let args = ["api", "-X", "POST", &endpoint, "--input", "-"].map(str::to_owned);
    let data = json!({"body":body}).to_string();
    let reply = client
        .write(&args, 240., Some(data.as_bytes()))
        .map_err(|e| (6, e.to_string()))?;
    if reply.code != 0 {
        return Err((
            6,
            format!("posting the sweep comment failed: {}", reply.stderr.trim()),
        ));
    }
    let response: Value = serde_json::from_slice(&reply.stdout).map_err(|e| (6, e.to_string()))?;
    println!("COMMENT {}", field(&response, "html_url"));
    Ok(())
}

fn save(
    paths: &[PathBuf],
    record: &Value,
    snapshot: impl FnOnce() -> Outcome<Value>,
) -> Outcome<PathBuf> {
    let text = serde_json::to_string_pretty(record).map_err(fail)? + "\n";
    Record::parse(&text).map_err(|e| fail(format!("the record fails its own check: {e}")))?;
    let cache = paths[0].with_file_name(format!("{}.json", record_id(record)));
    let file = stage(&cache, &text)?;
    let export = paths.get(1).map(|p| stage(p, &text)).transpose()?;
    compare_tree(&record["tree"], &snapshot()?, "record publication")?;
    match file.persist_noclobber(&cache) {
        Err(e) if e.error.kind() != std::io::ErrorKind::AlreadyExists => return Err(fail(e)),
        Err(_) if fs::read_to_string(&cache).map_err(fail)? != text => {
            return Err(fail("conflicting sweep cache record"));
        }
        Ok(_) | Err(_) => (),
    }
    if let Some(file) = export {
        file.persist(&paths[1]).map_err(fail)?;
        return Ok(paths[1].clone());
    }
    Ok(cache)
}

#[cfg(test)]
#[path = "publication_tests.rs"]
mod tests;
