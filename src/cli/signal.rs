use crate::{
    domain::agents::{Error, Result},
    external::{
        agents::{
            Client, identity,
            signals::{Ask, Store},
        },
        settings,
    },
    paths::Paths,
};
use serde_json::json;

#[derive(clap::Subcommand)]
pub(super) enum Signal {
    /// Record a worker heartbeat for the current pane.
    Heartbeat {
        /// Mark the start of a new job for this worker.
        #[arg(long)]
        new_job: bool,
    },
    /// Record job completion for the current worker pane.
    Done {
        /// Final outcome of the job.
        #[arg(long,value_parser=["succeeded","failed"])]
        outcome: String,
        /// Path to the worker report file.
        #[arg(long)]
        report: String,
        /// Short summary of the job result.
        #[arg(long)]
        summary: String,
    },
    /// Ask the architect a question and wait for an answer.
    Ask {
        /// Question text to send.
        #[arg(long)]
        question: String,
        /// Comma-separated answer choices.
        #[arg(long, default_value = "")]
        options: String,
        /// Seconds to wait before timing out.
        #[arg(long)]
        timeout: Option<f64>,
    },
    /// Answer a pending worker question.
    Answer {
        /// Question ID to answer.
        id: String,
        /// Answer text.
        #[arg(default_value = "")]
        text: String,
        /// Reserved. Ask the user in the architect's pane, then answer with the text.
        #[arg(long)]
        to_user: bool,
    },
    /// List open worker signals for this workspace.
    List,
}

fn store(values: &crate::domain::settings::Values) -> Result<Store> {
    let root = Paths::from_env()
        .map_err(|e| Error::Message(e.to_string()))?
        .claude
        .root()
        .join("coordinator");
    let panel = &values["ORCH_USER_QUESTIONS_DIR"];
    let store = Store {
        dir: root.join("worker-signals"),
        panel: if panel.is_empty() {
            root.join("questions")
        } else {
            panel.into()
        },
    };
    Ok(store)
}
pub(super) fn run(action: Signal) -> Result<()> {
    let values = settings::values()?;
    let store = store(&values)?;
    let client = Client::new(&values, None);
    match action {
        Signal::Ask {
            question,
            options,
            timeout,
        } => {
            let timeout =
                timeout.unwrap_or_else(|| values["ORCH_ASK_TIMEOUT_S"].parse().unwrap_or(1800.));
            ask(&store, client, timeout, &question, &options)
        }
        Signal::Heartbeat { new_job } => {
            store.record(identity(&client)?, &json!({"kind":"heartbeat"}), new_job)
        }
        Signal::Done {
            outcome,
            report,
            summary,
        } => done(&store, &client, &outcome, &report, &summary),
        Signal::List => store.list(&identity(&client)?),
        Signal::Answer {
            id: key,
            text,
            to_user,
        } => store.answer(&identity(&client)?, &key, &text, to_user),
    }
}

fn ask(store: &Store, client: Client, timeout: f64, question: &str, options: &str) -> Result<()> {
    let ask = Ask::new(timeout)?;
    let id = identity(&Client {
        deadline: Some(ask.deadline()),
        ..client
    })
    .map_err(|e| ask.discovery_error(e))?;
    store.ask(&ask, id, question, options)
}

fn done(store: &Store, client: &Client, outcome: &str, report: &str, summary: &str) -> Result<()> {
    store.record(
        identity(client)?,
        &json!({"kind":"done","outcome":outcome,"report":report,"summary":summary}),
        false,
    )?;
    if !std::path::Path::new(report).is_file() {
        eprintln!("orch-signal: report file unavailable: {report}");
    }
    Ok(())
}
