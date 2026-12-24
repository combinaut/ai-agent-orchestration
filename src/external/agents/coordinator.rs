use super::{Client, Error, Herdr, Result, Value, Values, claude, lock};
use crate::{
    domain::agents::coordinator::{Action, decide, pane},
    external::{settings, setup::child},
    paths::Paths,
};
use std::{
    env, fs, io,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(crate) fn run() -> Result<()> {
    if !child::run("claude", |c| c.args(["auth", "status"])).is_ok_and(|o| o.status.success()) {
        return Err(Error::Unavailable(
            "Sign in with claude auth login, then retry.",
        ));
    }
    let inside = env::var("HERDR_ENV").as_deref() == Ok("1");
    let values = settings::values()?;
    let client = Client::new(&values, None);
    let dir = Paths::from_env()
        .map_err(|e| Error::Message(e.to_string()))?
        .orch
        .state("start");
    fs::create_dir_all(&dir)?;
    let guard = lock::shared(&dir.join("coordinator.lock")).map_err(|err| match err.kind() {
        io::ErrorKind::TimedOut => Error::Message("A Coordinator start is already running.".into()),
        _ => err.into(),
    })?;
    open(&client, &values, inside)?;
    drop(guard);
    if inside {
        return Ok(());
    }
    Err(Command::new(client.bin).exec().into())
}

fn open(client: &Client, values: &Values, inside: bool) -> Result<()> {
    let mut listing = client.agents()?;
    loop {
        match decide(inside, listing.as_ref())? {
            Action::Boot => listing = Some(boot(client)?),
            Action::Focus(id) => return focus(client, id),
            Action::Launch => return launch(client, values),
        }
    }
}

fn focus(client: &Client, id: &str) -> Result<()> {
    let focused = client.query(&["agent", "focus", id])?;
    if focused["agent"]["pane_id"] != id {
        return Err(Error::Unavailable("Coordinator disappeared during startup"));
    }
    println!("Coordinator is already running.");
    Ok(())
}

impl Client {
    fn agents(&self) -> Result<Option<Value>> {
        match self.query_for(&["agent", "list"], Duration::from_secs(10)) {
            Err(error) if error.herdr_code("server_not_running") => Ok(None),
            result => result.map(Some),
        }
    }
}

fn boot(client: &Client) -> Result<Value> {
    let mut server = Command::new(&client.bin)
        .arg("server")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(listing) = client.agents()? {
            return Ok(listing);
        }
        if server.try_wait()?.is_some() || Instant::now() >= deadline {
            return client
                .agents()?
                .ok_or(Error::Unavailable("Herdr server did not become ready"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn launch(client: &Client, values: &Values) -> Result<()> {
    let created = client.query(&["workspace", "create", "--label", "Coordinator", "--focus"])?;
    let root = &created["root_pane"];
    let id = pane(root)?;
    let readiness = claude::start(
        client,
        "coordinator",
        id,
        &claude::Session {
            name: "Coordinator",
            model: &values["ORCH_COORDINATOR_MODEL"],
            effort: &values["ORCH_COORDINATOR_EFFORT"],
            remote: true,
        },
        "/coordinate",
        None,
    )?;
    if matches!(readiness, claude::Readiness::NeedsTrust) {
        let cwd = root["cwd"].as_str().unwrap_or("this folder");
        println!("{}", claude::trust_notice(id, cwd));
    }
    Ok(())
}
