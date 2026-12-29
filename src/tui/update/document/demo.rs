use super::Document;
use crate::{domain::update::Release, external::update::advisor::Advice};

pub(in crate::tui::update) const DEMO_TAG: &str = "v1.4.0";
const DEMO_FROM: &str = "1.3.1";
const DEMO_BODY: &str = "\
## [1.4.0](https://github.com/combinaut/ai-agent-orchestration/compare/v1.3.1...v1.4.0) (2026-12-28)

### Features

* **doctor:** run every available fix from Settings &gt; Doctor ([#352](https://github.com/combinaut/ai-agent-orchestration/issues/352)) ([4d542b0](https://github.com/combinaut/ai-agent-orchestration/commit/4d542b09810ebaff8bc48a2e782c65f219f577f7))
* **site:** add the project page and docs at orch.combinaut.com ([#345](https://github.com/combinaut/ai-agent-orchestration/issues/345)) ([60a708e](https://github.com/combinaut/ai-agent-orchestration/commit/60a708ef055e476828e222bff101dd278bb05f79))

### Bug Fixes

* **pr-tabs:** open the repo list at once and highlight the best match ([#351](https://github.com/combinaut/ai-agent-orchestration/issues/351)) ([a175d92](https://github.com/combinaut/ai-agent-orchestration/commit/a175d925d652d9490f307581bcab1f992d90c0ee))
* **setup:** skip named pipes and sockets in moved folders ([#349](https://github.com/combinaut/ai-agent-orchestration/issues/349)) ([66cd911](https://github.com/combinaut/ai-agent-orchestration/commit/66cd911f7bcf7535c978d723afaff697695de246))";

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
