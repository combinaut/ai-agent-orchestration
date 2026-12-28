use crate::domain::settings::schema::{Kind, Scope, Setting};

#[derive(Debug)]
pub(crate) struct Models {
    pub(crate) pair: [Setting; 2],
    pub(crate) extra: &'static [Setting],
}

pub(super) const fn global(
    key: &'static str,
    env: &'static str,
    kind: Kind,
    default: &'static str,
) -> Setting {
    Setting {
        scope: Scope::Global,
        key,
        env,
        kind,
        default,
    }
}

macro_rules! models {
    ($name:literal, $env:literal) => {
        models!($name, $env, "", "", &[])
    };
    ($name:literal, $env:literal, $worker:literal, $smart:literal, $extra:expr) => {
        Some(Models {
            pair: [
                global(
                    concat!("models.", $name, "_worker"),
                    concat!("ORCH_", $env, "_WORKER_MODEL"),
                    Kind::Text,
                    $worker,
                ),
                global(
                    concat!("models.", $name, "_smart"),
                    concat!("ORCH_", $env, "_SMART_MODEL"),
                    Kind::Text,
                    $smart,
                ),
            ],
            extra: $extra,
        })
    };
}

pub(super) const CODEX: Option<Models> = models!(
    "codex",
    "CODEX",
    "<codex-worker-model>",
    "<codex-smart-model>",
    &[CODEX_SMART_EFFORT, CODEX_WORKER_EFFORT, CODEX_REVIEW_EFFORT]
);
pub(super) const PI: Option<Models> = models!(
    "pi",
    "PI",
    "",
    "",
    &[global(
        "models.pi_models",
        "ORCH_PI_MODELS",
        Kind::List(','),
        ""
    ),]
);

pub(super) const CODEX_SMART_EFFORT: Setting = global(
    "models.codex_smart_reasoning_effort",
    "ORCH_CODEX_SMART_REASONING_EFFORT",
    Kind::Reasoning,
    "medium",
);
pub(super) const CODEX_WORKER_EFFORT: Setting = global(
    "models.codex_worker_reasoning_effort",
    "ORCH_CODEX_WORKER_REASONING_EFFORT",
    Kind::Reasoning,
    "medium",
);
pub(super) const CODEX_REVIEW_EFFORT: Setting = global(
    "models.codex_review_reasoning_effort",
    "ORCH_CODEX_REVIEW_REASONING_EFFORT",
    Kind::Reasoning,
    "high",
);
