use super::{Installation, Offer, Release, run, tap, verify};
use semver::Version;
use serde_json::Value;
use std::{
    io,
    path::{Path, PathBuf},
};
use subprocess::Exec;

pub(super) fn command(root: Option<&Path>) -> Exec {
    let brew = root.map_or_else(|| PathBuf::from("brew"), |p| p.join("bin/brew"));
    Exec::cmd(brew).env("HOMEBREW_NO_AUTO_UPDATE", "1")
}

pub(super) fn offer(
    root: Option<&Path>,
    latest: Option<Release>,
    seconds: u64,
    applying: bool,
) -> io::Result<Offer> {
    let info = info_at(root, seconds)?;
    let Some(name) = info["tap"].as_str().filter(|name| *name != "homebrew/core") else {
        return formula_offer(&info, latest);
    };
    tap::refresh(root, name, seconds, applying)?;
    formula_offer(&info_at(root, seconds)?, latest)
}

fn info_at(root: Option<&Path>, seconds: u64) -> io::Result<Value> {
    let bytes = run(
        command(root).args(["info", "--json=v2", "orch"]),
        seconds,
        "brew info orch",
    )?;
    let mut info: Value = serde_json::from_slice(&bytes)?;
    Ok(info["formulae"][0].take())
}

fn formula_offer(info: &Value, latest: Option<Release>) -> io::Result<Offer> {
    let stable = info["versions"]["stable"]
        .as_str()
        .ok_or_else(|| io::Error::other("Homebrew did not report a stable orch version"))?;
    let formula = Release::from_version(stable);
    let newer = formula.newer()?;
    let notice = lag(&formula, latest.as_ref())?;
    let release = latest
        .filter(|r| r.version() == formula.version())
        .unwrap_or(formula);
    Ok(Offer {
        release: newer.then_some(release),
        manual: false,
        notice,
    })
}

fn lag(formula: &Release, latest: Option<&Release>) -> io::Result<Option<String>> {
    let Some(latest) = latest else {
        return Ok(None);
    };
    let version = |r: &Release| Version::parse(r.version()).map_err(io::Error::other);
    Ok(version(latest)?
        .cmp_precedence(&version(formula)?)
        .is_gt()
        .then(|| {
            format!(
                "Homebrew has {}, release {} is not in the tap yet",
                formula.tag_name, latest.tag_name
            )
        }))
}

pub(super) fn upgrade(install: &Installation, release: &Release) -> io::Result<PathBuf> {
    let root = install.root.as_deref();
    run(
        command(root).args(["upgrade", "orch"]),
        300,
        "brew upgrade orch",
    )?;
    let binary = root.map_or_else(|| install.exe.clone(), |p| p.join("bin/orch"));
    verify(&binary, release)?;
    Ok(binary)
}
