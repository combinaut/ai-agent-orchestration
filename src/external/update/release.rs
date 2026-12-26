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

#[test]
fn silent_download_failure_has_no_empty_detail() {
    let error = run(Exec::cmd("/usr/bin/false"), 2, "Release download").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Release download failed (exit status: 1)"
    );
}

pub(super) fn latest(seconds: u64) -> io::Result<Release> {
    let bytes = download(
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        seconds,
        256 * 1024,
    )?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub(super) fn verified(release: &Release) -> io::Result<Vec<u8>> {
    let name = asset(OS, ARCH)?;
    let url = format!(
        "https://github.com/{REPO}/releases/download/{}/{name}",
        release.tag_name
    );
    let checksum = download(&format!("{url}.sha256"), 10, 4096)?;
    let bytes = download(
        &url,
        crate::external::setup::child::DOWNLOAD.as_secs(),
        MAX_BINARY,
    )?;
    let hash = hex::encode(Sha256::digest(&bytes));
    if !String::from_utf8_lossy(&checksum)
        .split_whitespace()
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case(&hash))
    {
        return Err(io::Error::other("Release checksum mismatch"));
    }
    Ok(bytes)
}
