use crate::{
    domain::agents::{Error, Result, providers, start::Start},
    external::{
        agents::{Client, close, recycle, start},
        settings,
    },
    paths::Paths,
};

#[derive(clap::Subcommand)]
pub(super) enum Worker {
    /// Read a recycle decision request from standard input.
    Recycle,
    /// Close an owned worker and save its recovery line.
    Close {
        /// Herdr pane ID.
        pane: String,
        /// Worker task description.
        #[arg(long)]
        task: String,
        /// Path to the worker report.
        #[arg(long, default_value = "")]
        report: String,
    },
    /// Launch a worker in an existing pane.
    Start {
        /// Agent provider.
        #[arg(long, default_value = "codex")]
        provider: String,
        /// Worker name.
        #[arg(allow_hyphen_values = true)]
        name: String,
        /// Herdr pane ID.
        pane: String,
        /// Codex: worker, smart, reviewer or smart-reviewer. Claude: enabled tiers (haiku, sonnet, opus, fable). Other providers: worker or smart. Pi also accepts configured models.
        tier: String,
        /// Additional agent arguments.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        extra: Vec<String>,
    },
}

impl Worker {
    pub(super) fn label(&self) -> String {
        match self {
            Self::Close { .. } => "close-worker".into(),
            Self::Start { provider, .. } => providers::find(provider).map_or_else(
                || "orch worker".into(),
                |tool| format!("orch worker start --provider {}", tool.name),
            ),
            Self::Recycle => "orch worker".into(),
        }
    }
}

pub(super) fn run(worker: &Worker) -> Result<()> {
    let (values, path, automatic) = settings::with_path()?;
    let paths = Paths::from_env().map_err(|e| Error::Message(e.to_string()))?;
    let client = Client::new(&values, None);
    match worker {
        Worker::Recycle => recycle::run(&values, paths.claude.home()),
        Worker::Close { pane, task, report } => {
            close::worker(&client, pane, task, report, &values, paths.claude.home())
        }
        Worker::Start {
            provider,
            name,
            pane,
            tier,
            extra,
        } => {
            let tool = providers::find(provider).ok_or(Error::Usage("unknown provider"))?;
            let request = Start {
                tool,
                automatic,
                config: &path,
                name,
                pane,
                tier,
                extra,
            };
            start::start(&client, &request, &values, paths.claude.home())
        }
    }
}
