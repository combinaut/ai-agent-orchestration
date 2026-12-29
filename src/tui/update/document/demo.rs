use super::Document;
use crate::{domain::update::Release, external::update::advisor::Advice};
use serde::Deserialize;
use std::{
    fs,
    io::{self, Read},
    path::Path,
    time::{Duration, Instant},
};

pub(in crate::tui::update) const DEMO_TAG: &str = "v1.4.0";
const DEMO_FROM: &str = "1.3.1";
const MAX_DEMO_BYTES: u64 = 256 * 1024;
const DEMO_BODY: &str = "\
## [1.4.0](https://github.com/combinaut/ai-agent-orchestration/compare/v1.3.1...v1.4.0) (2026-12-28)

### Features

* **doctor:** run every available fix from Settings &gt; Doctor ([#352](https://github.com/combinaut/ai-agent-orchestration/issues/352)) ([4d542b0](https://github.com/combinaut/ai-agent-orchestration/commit/4d542b09810ebaff8bc48a2e782c65f219f577f7))
* **site:** add the project page and docs at orch.combinaut.com ([#345](https://github.com/combinaut/ai-agent-orchestration/issues/345)) ([60a708e](https://github.com/combinaut/ai-agent-orchestration/commit/60a708ef055e476828e222bff101dd278bb05f79))

### Bug Fixes

* **pr-tabs:** open the repo list at once and highlight the best match ([#351](https://github.com/combinaut/ai-agent-orchestration/issues/351)) ([a175d92](https://github.com/combinaut/ai-agent-orchestration/commit/a175d925d652d9490f307581bcab1f992d90c0ee))
* **setup:** skip named pipes and sockets in moved folders ([#349](https://github.com/combinaut/ai-agent-orchestration/issues/349)) ([66cd911](https://github.com/combinaut/ai-agent-orchestration/commit/66cd911f7bcf7535c978d723afaff697695de246))";

#[derive(Deserialize)]
struct DemoOffer {
    from: String,
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    slow_update_ms: Option<u64>,
}

pub(in crate::tui::update) struct Loaded {
    pub(in crate::tui::update) tag: String,
    pub(in crate::tui::update) doc: Document,
    pub(in crate::tui::update) slow_update: Option<Duration>,
}

pub(in crate::tui::update) struct DemoJob {
    started: Instant,
    duration: Duration,
}

impl DemoJob {
    pub(in crate::tui::update) fn start(duration: Duration) -> Self {
        Self {
            started: Instant::now(),
            duration,
        }
    }

    pub(in crate::tui::update) fn poll(&self) -> (&'static str, bool) {
        let elapsed = self.started.elapsed();
        if elapsed >= self.duration {
            return (
                "Getting release... done\nInstalling... done\nUpdating tools... done\nUpdated.",
                true,
            );
        }
        if elapsed * 3 < self.duration {
            ("Getting and verifying the release...", false)
        } else if elapsed * 3 < self.duration * 2 {
            ("Getting and verifying the release...\nInstalling...", false)
        } else {
            (
                "Getting and verifying the release...\nInstalling...\nRefreshing skills and hooks...",
                false,
            )
        }
    }
}

pub(in crate::tui::update) fn default_demo() -> Document {
    let release = Release::from_raw(DEMO_TAG.into(), Some(DEMO_BODY.into()));
    let mut doc = Document::from_release(DEMO_FROM.into(), &release);
    doc.append_advice(&Advice {
        models: vec!["- models.claude: claude-opus-4-5 → claude-opus-4-6".into()],
        tools: vec!["- Herdr: 0.9.4 → 0.9.5\n    $ brew upgrade herdr".into()],
        commands: Vec::new(),
    });
    doc
}

pub(in crate::tui::update) fn load(path: Option<&Path>) -> io::Result<Loaded> {
    let Some(path) = path else {
        return Ok(Loaded {
            tag: DEMO_TAG.into(),
            doc: default_demo(),
            slow_update: None,
        });
    };
    let mut text = String::new();
    fs::File::open(path)?
        .take(MAX_DEMO_BYTES)
        .read_to_string(&mut text)?;
    let raw: DemoOffer = serde_json::from_str(&text).map_err(io::Error::other)?;
    let release = Release::from_raw(raw.tag_name, raw.body);
    let tag = release.tag_name.clone();
    Ok(Loaded {
        tag,
        doc: Document::from_release(raw.from, &release),
        slow_update: raw
            .slow_update_ms
            .filter(|&ms| ms > 0)
            .map(Duration::from_millis),
    })
}
