use semver::Version;
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

pub(crate) mod links;
pub(crate) mod notes;
pub(crate) use links::{REPO, allowed_url, release_url};
pub(crate) use notes::ReleaseNotes;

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
        ("macos", "aarch64") => Ok("orch-aarch64-apple-darwin"),
        ("linux", "aarch64") => Ok("orch-aarch64-unknown-linux-gnu"),
        ("linux", "x86_64") => Ok("orch-x86_64-unknown-linux-gnu"),
        _ => Err(io::Error::other(
            "orch supports Macs with Apple silicon and Linux on ARM64 or x86_64.",
        )),
    }
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "RawRelease")]
pub(crate) struct Release {
    pub tag_name: String,
    body: Option<String>,
    #[serde(skip)]
    notes: ReleaseNotes,
}

impl From<RawRelease> for Release {
    fn from(raw: RawRelease) -> Self {
        Self::from_raw(raw.tag_name, raw.body)
    }
}

impl Release {
    pub(crate) fn from_raw(tag_name: String, body: Option<String>) -> Self {
        let notes = body.as_deref().map_or_default(notes::parse);
        Self {
            tag_name,
            body,
            notes,
        }
    }

    pub(crate) fn from_version(version: &str) -> Self {
        Self::from_raw(format!("v{version}"), None)
    }

    pub(crate) fn version(&self) -> &str {
        self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name)
    }

    pub(crate) fn headline(&self) -> String {
        format!("Update available  {CURRENT} → {}", self.version())
    }

    pub(crate) fn notes(&self) -> &ReleaseNotes {
        &self.notes
    }

    pub(crate) fn change_count(&self) -> usize {
        self.notes.count()
    }

    pub(crate) fn newer(&self) -> io::Result<bool> {
        let version = Version::parse(self.version()).map_err(io::Error::other)?;
        let current = Version::parse(CURRENT).map_err(io::Error::other)?;
        Ok(version.cmp_precedence(&current).is_gt())
    }

    pub(crate) fn summary(&self, notice: Option<&str>) -> String {
        self.notes.format_plain(&self.headline(), notice)
    }
}

#[test]
fn platform_asset_contract() {
    assert!(asset("macos", "x86_64").is_err());
    assert!(asset("macos", "arm").is_err());
    assert!(asset("macos", "aarch64").unwrap().ends_with("apple-darwin"));
    assert!(asset("linux", "aarch64").unwrap().contains("aarch64"));
    assert!(asset("linux", "x86_64").unwrap().contains("x86_64"));
}

#[test]
fn release_tag_contract() {
    let mut r = Release::from_raw(format!("v{CURRENT}"), Some("- one\n* two".into()));
    assert!(!r.newer().unwrap());
    r.tag_name = "v999.0.0".into();
    assert!(r.newer().unwrap());
    assert_eq!(r.change_count(), 2);
    assert!(r.summary(None).ends_with("• one\n• two"));
    r.tag_name = "../latest".into();
    assert!(r.newer().is_err());
}

#[test]
fn real_v140_release_cleans_markdown_links_and_entities() {
    let body = "\
## [1.4.0](https://github.com/combinaut/ai-agent-orchestration/compare/v1.3.1...v1.4.0) (2026-12-28)

### Features

* **doctor:** run every available fix from Settings &gt; Doctor ([#352](https://github.com/combinaut/ai-agent-orchestration/issues/352)) ([4d542b0](https://github.com/combinaut/ai-agent-orchestration/commit/4d542b09810ebaff8bc48a2e782c65f219f577f7))
* **site:** add the project page and docs at orch.combinaut.com ([#345](https://github.com/combinaut/ai-agent-orchestration/issues/345)) ([60a708e](https://github.com/combinaut/ai-agent-orchestration/commit/60a708ef055e476828e222bff101dd278bb05f79))

### Bug Fixes

* **pr-tabs:** open the repo list at once and highlight the best match ([#351](https://github.com/combinaut/ai-agent-orchestration/issues/351)) ([a175d92](https://github.com/combinaut/ai-agent-orchestration/commit/a175d925d652d9490f307581bcab1f992d90c0ee))
* **setup:** skip named pipes and sockets in moved folders ([#349](https://github.com/combinaut/ai-agent-orchestration/issues/349)) ([66cd911](https://github.com/combinaut/ai-agent-orchestration/commit/66cd911f7bcf7535c978d723afaff697695de246))";
    let release: Release =
        serde_json::from_value(serde_json::json!({"tag_name": "v1.4.0", "body": body})).unwrap();
    let plain = release.summary(None);
    assert!(
        plain.starts_with(&format!("Update available  {CURRENT} → 1.4.0")),
        "{plain}"
    );
    assert!(plain.contains("\n\nNew\n"), "{plain}");
    assert!(plain.contains("\n\nFixed\n"), "{plain}");
    assert!(plain.contains("Settings > Doctor #352"), "{plain}");
    for banned in ["**", "https://", "&gt;", "4d542b0", "→ v1.4.0"] {
        assert!(
            !plain.contains(banned),
            "unexpected {banned:?} in:\n{plain}"
        );
    }
}
