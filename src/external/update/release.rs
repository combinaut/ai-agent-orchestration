use super::{Release, run};
use crate::domain::update::asset;
use sha2::{Digest, Sha256};
use std::{
    env::consts::{ARCH, OS},
    io,
};
use subprocess::Exec;

const REPO: &str = "combinaut/ai-agent-orchestration";
const MAX_BINARY: usize = 16 * 1024 * 1024;

fn download(url: &str, seconds: u64, max: usize) -> io::Result<Vec<u8>> {
    let cmd = Exec::cmd("curl").args([
        "-q",
        "-fsSL",
        "--proto",
        "=https",
        "--max-redirs",
        "5",
        "--max-time",
        &seconds.to_string(),
        "--max-filesize",
        &max.to_string(),
        url,
    ]);
    let bytes = run(cmd, seconds, "Release download")?;
    if bytes.is_empty() || bytes.len() > max {
        return Err(io::Error::other("Invalid download size"));
    }
    Ok(bytes)
}

pub(super) fn latest(seconds: u64) -> io::Result<Option<Release>> {
    let bytes = download(
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        seconds,
        256 * 1024,
    )?;
    let release: Release = serde_json::from_slice(&bytes)?;
    Ok(release.newer()?.then_some(release))
}

pub(super) fn verified(release: &Release) -> io::Result<Vec<u8>> {
    let name = asset(OS, ARCH)?;
    let url = format!(
        "https://github.com/{REPO}/releases/download/{}/{name}",
        release.tag_name
    );
    let checksum = download(&format!("{url}.sha256"), 10, 4096)?;
    let bytes = download(&url, 60, MAX_BINARY)?;
    let hash = Sha256::digest(&bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            use std::fmt::Write;
            let _ = write!(s, "{b:02x}");
            s
        });
    if !String::from_utf8_lossy(&checksum)
        .split_whitespace()
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case(&hash))
    {
        return Err(io::Error::other("Release checksum mismatch"));
    }
    Ok(bytes)
}
