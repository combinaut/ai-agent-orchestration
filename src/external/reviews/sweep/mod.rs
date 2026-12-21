use super::{approval::git_text, post::Outcome};
use crate::{
    domain::reviews::sweep::{Change, Slice, plan},
    external::git,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, env, fs, os::unix::fs::MetadataExt};

pub(crate) fn fail(e: impl std::fmt::Display) -> (u8, String) {
    (1, e.to_string())
}
pub(crate) fn root() -> Outcome<()> {
    let path = git_text(&["rev-parse", "--show-toplevel"]).map_err(fail)?;
    env::set_current_dir(path.trim_end()).map_err(fail)
}
pub(crate) fn slices(base: &str, head: &str) -> Outcome<Vec<Slice>> {
    let diff = |flag: &str| {
        let bytes = raw(&[
            "diff",
            "--no-textconv",
            "--no-ext-diff",
            flag,
            "-z",
            "-M",
            "--end-of-options",
            base,
            head,
            "--",
        ])?;
        String::from_utf8(bytes).map_err(|_| fail("git diff printed a path that is not UTF-8"))
    };
    let files = Change::parse(&diff("--name-status")?, &diff("--numstat")?)
        .ok_or_else(|| fail("invalid git diff"))?;
    plan(files).map_err(fail)
}
fn hash(data: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(data))
}
fn untracked(path: &str) -> Outcome<String> {
    let info = fs::symlink_metadata(path).map_err(fail)?;
    let digest = if info.is_symlink() {
        hash(
            fs::read_link(path)
                .map_err(fail)?
                .as_os_str()
                .as_encoded_bytes(),
        )
    } else if info.is_file() {
        file_hash(path)?
    } else {
        return Err(fail(format!("unsupported file {path}")));
    };
    Ok(format!("{:o}:{digest}", info.mode()))
}
pub(super) fn raw(args: &[&str]) -> Outcome<Vec<u8>> {
    use subprocess::Redirection;
    let mut job = git::command()
        .map_err(fail)?
        .args(args.iter().copied())
        .stdin(Redirection::Null)
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Null)
        .start()
        .map_err(fail)?;
    let cap = 64 * 1024 * 1024;
    let limit = std::time::Duration::from_secs(30);
    let result = job
        .communicate()
        .map_err(fail)?
        .limit_size(cap)
        .limit_time(limit)
        .read();
    if let Ok((bytes, _)) = result
        && bytes.len() < cap
        && job
            .wait_timeout(limit)
            .map_err(fail)?
            .is_some_and(|s| s.success())
    {
        return Ok(bytes);
    }
    let _ = job.kill();
    let _ = job.wait();
    Err(fail(format!("git {} failed", args.join(" "))))
}
pub(crate) fn tree() -> Outcome<Value> {
    let files = git_text(&["ls-files", "-z", "--others", "--exclude-standard"]).map_err(fail)?;
    let untracked = files
        .split_terminator('\0')
        .map(|p| untracked(p).map(|v| (p, v)))
        .collect::<Outcome<BTreeMap<_, _>>>()?;
    let items = untracked
        .iter()
        .map(|(k, v)| format!("{}: {}", crate::domain::settings::quoted(k), json!(v)))
        .collect::<Vec<_>>();
    let digest = hash(format!("{{{}}}", items.join(", ")));
    Ok(
        json!({"head":git_text(&["rev-parse","HEAD"]).map_err(fail)?.trim(),"status":hash(raw(&["status","--porcelain=v1","-z","--untracked-files=all"])?),"diff":hash(raw(&["diff","--no-textconv","--no-ext-diff","--binary","HEAD"])?),"cached":hash(raw(&["diff","--no-textconv","--no-ext-diff","--binary","--cached","HEAD"])?),"untracked":untracked,"untracked_hash":digest}),
    )
}
pub(crate) fn show(range: Option<(&str, &str)>) -> Outcome<()> {
    root()?;
    let data = match range {
        Some((base, head)) => json!({"slices":slices(base,head)?}),
        None => tree()?,
    };
    println!("{}", serde_json::to_string_pretty(&data).map_err(fail)?);
    Ok(())
}
fn file_hash(path: &str) -> Outcome<String> {
    use std::io::Read;
    let mut hasher = Sha256::new();
    let mut file = fs::File::open(path).map_err(fail)?;
    let mut buf = [0; 8192];
    loop {
        let n = file.read(&mut buf).map_err(fail)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}
mod process;
mod publication;
mod run;
mod runner;
pub(crate) use run::{Options, execute};
mod diffs;
mod launch;
mod options;
mod stop;
