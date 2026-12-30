use super::{Release, run};
use crate::domain::update::{REPO, asset};
use sha2::{Digest, Sha256};
use std::{
    env::consts::{ARCH, OS},
    fs::File,
    io::{self, Read},
    path::Path,
};
use subprocess::Exec;

mod download;
mod transfer;

const MAX_BINARY: u64 = 200 * 1024 * 1024;

fn curl(max: u64, options: &[&str]) -> Exec {
    Exec::cmd("curl")
        .args(["-q", "-fsSL", "--proto", "=https", "--max-redirs", "5"])
        .args(options)
        .args(["--max-filesize", &max.to_string()])
}

fn download(url: &str, seconds: u64, max: u64) -> io::Result<Vec<u8>> {
    let cmd = curl(max, &["--max-time", &seconds.to_string()]).arg(url);
    let bytes = run(cmd, seconds, "Release download")?;
    if bytes.is_empty() || bytes.len() as u64 > max {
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

pub(super) fn verified(
    release: &Release,
    stage: &Path,
    publish: &impl Fn(&str),
) -> io::Result<String> {
    let name = asset(OS, ARCH)?;
    let url = format!(
        "https://github.com/{REPO}/releases/download/{}/{name}",
        release.tag_name
    );
    let checksum = download(&format!("{url}.sha256"), 10, 4096)?;
    binary(&url, stage, publish)?;
    let mut file = File::open(stage)?;
    let size = file.metadata()?.len();
    if size == 0 || size > MAX_BINARY {
        return Err(io::Error::other("Invalid download size"));
    }
    let hash = digest(&mut file)?;
    if !String::from_utf8_lossy(&checksum)
        .split_whitespace()
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case(&hash))
    {
        return Err(io::Error::other("Release checksum mismatch"));
    }
    Ok(hash)
}

fn binary(url: &str, stage: &Path, publish: &impl Fn(&str)) -> io::Result<()> {
    let cmd = curl(
        MAX_BINARY,
        &[
            "--connect-timeout",
            "30",
            "--speed-limit",
            "1024",
            "--speed-time",
            "60",
        ],
    );
    let headers = tempfile::NamedTempFile::new_in(
        stage
            .parent()
            .ok_or_else(|| io::Error::other("Missing stage directory"))?,
    )?;
    let cmd = cmd
        .arg("--dump-header")
        .arg(headers.path())
        .arg("-o")
        .arg(stage)
        .arg(url);
    transfer::run(cmd, download::Download::new(stage, headers.path(), publish))
}

pub(super) fn digest(file: &mut File) -> io::Result<String> {
    let mut digest = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(hex::encode(digest.finalize()))
}
