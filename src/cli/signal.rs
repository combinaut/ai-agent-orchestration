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
    Heartbeat {
        #[arg(long)]
        new_job: bool,
    },
    Done {
        #[arg(long,value_parser=["succeeded","failed"])]
        outcome: String,
        #[arg(long)]
        report: String,
        #[arg(long)]
        summary: String,
    },
    Ask {
        #[arg(long)]
        question: String,
        #[arg(long, default_value = "")]
        options: String,
        #[arg(long)]
        timeout: Option<f64>,
    },
    Answer {
        id: String,
        #[arg(default_value = "")]
        text: String,
        #[arg(long)]
        to_user: bool,
    },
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
    if let Signal::Ask {
        question,
        options,
        timeout,
    } = action
    {
        let ask = Ask::new(
            timeout.unwrap_or_else(|| values["ORCH_ASK_TIMEOUT_S"].parse().unwrap_or(1800.)),
        )?;
        let id = identity(&Client {
            deadline: Some(ask.deadline()),
            ..client
        })
        .map_err(|e| ask.discovery_error(e))?;
        return store.ask(&ask, id, &question, &options);
    }
    dispatch(action, &store, &identity(&client)?)
}
fn dispatch(action: Signal, store: &Store, id: &serde_json::Value) -> Result<()> {
    match action {
        Signal::Heartbeat { new_job } => {
            store.record(id.clone(), &json!({"kind":"heartbeat"}), new_job)
        }
        Signal::Done {
            outcome,
            report,
            summary,
        } => store.record(
            id.clone(),
            &json!({"kind":"done","outcome":outcome,"report":report,"summary":summary}),
            false,
        ),
        Signal::List => store.list(id),
        Signal::Answer {
            id: key,
            text,
            to_user,
        } => store.answer(id, &key, &text, to_user),
        Signal::Ask { .. } => unreachable!(),
    }
}
