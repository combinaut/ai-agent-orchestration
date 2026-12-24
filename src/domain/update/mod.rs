use semver::Version;
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

pub(crate) const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    Brew,
    Direct,
}

pub(crate) fn method(exe: &Path, home: &Path, prefix: Option<&Path>) -> Option<Method> {
    if let Some(root) = prefix {
        let cellar = root.join("Cellar/orch");
        if exe == root.join("bin/orch")
            || exe
                .strip_prefix(cellar)
                .is_ok_and(|p| p.components().count() == 3 && p.ends_with("bin/orch"))
        {
            return Some(Method::Brew);
        }
    }
    (exe == home.join(".local/bin/orch")).then_some(Method::Direct)
}

pub(crate) fn asset(os: &str, arch: &str) -> io::Result<&'static str> {
    match (os, arch) {
        ("macos", "x86_64") => Ok("orch-x86_64-apple-darwin"),
        ("macos", "aarch64") => Ok("orch-aarch64-apple-darwin"),
        ("linux", "aarch64") => Ok("orch-aarch64-unknown-linux-gnu"),
        ("linux", "x86_64") => Ok("orch-x86_64-unknown-linux-gnu"),
        _ => Err(io::Error::other("No release for this platform")),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Release {
    pub tag_name: String,
    #[serde(default)]
    body: Option<String>,
}

impl Release {
    pub(crate) fn from_version(version: &str) -> Self {
        Self {
            tag_name: format!("v{version}"),
            body: None,
        }
    }

    pub(crate) fn version(&self) -> &str {
        self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name)
    }
    pub(crate) fn newer(&self) -> io::Result<bool> {
        let version = Version::parse(self.version()).map_err(io::Error::other)?;
        let current = Version::parse(CURRENT).map_err(io::Error::other)?;
        Ok(version.cmp_precedence(&current).is_gt())
    }
    pub(crate) fn changes(&self) -> impl Iterator<Item = &str> {
        self.body
            .as_deref()
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter_map(|line| line.strip_prefix("* ").or_else(|| line.strip_prefix("- ")))
    }
    pub(crate) fn summary(&self, shown: usize) -> String {
        let count = self.changes().count();
        let mut lines = vec![format!("Update available: {CURRENT} → {}", self.tag_name)];
        if count > 0 {
            let noun = if count == 1 { "change" } else { "changes" };
            lines.push(format!("{count} new {noun}"));
            lines.extend(self.changes().take(shown).map(|s| {
                format!(
                    "- {}",
                    s.replace(char::is_control, " ")
                        .chars()
                        .take(512)
                        .collect::<String>()
                )
            }));
        }
        if count > shown {
            lines.push(format!("and {} more", count - shown));
        }
        lines.join("\n")
    }
}

#[test]
fn platform_and_tag_contract() {
    assert_eq!(
        asset("macos", "x86_64").unwrap(),
        "orch-x86_64-apple-darwin"
    );
    assert!(asset("macos", "arm").is_err());
    assert!(asset("macos", "aarch64").unwrap().ends_with("apple-darwin"));
    for arch in ["aarch64", "x86_64"] {
        assert!(asset("linux", arch).unwrap().contains(arch));
    }
    let mut r = Release {
        tag_name: format!("v{CURRENT}"),
        body: Some("- one\n* two".into()),
    };
    assert!(!r.newer().unwrap());
    r.tag_name = "v999.0.0".into();
    assert!(r.newer().unwrap());
    assert!(r.summary(1).ends_with("- one\nand 1 more"));
    r.tag_name = "../latest".into();
    assert!(r.newer().is_err());
}
