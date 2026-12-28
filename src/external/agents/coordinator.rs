use super::{Client, Error, Herdr, Result, Value, Values, claude, lock};
use crate::{
    domain::agents::coordinator::{Action, decide, empty_prompt, idle_shell, pane, restored},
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
    check_claude()?;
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
    Err(startup_error(
        &client,
        Command::new(&client.bin).exec().into(),
    ))
}

fn startup_error(client: &Client, error: Error) -> Error {
    match error {
        Error::Io(e) if e.kind() == io::ErrorKind::NotFound => Error::Message(format!(
            "Herdr not found at {}. Run orch setup.",
            client.bin
        )),
        Error::Io(e) => Error::Message(format!("Herdr at {}: {e}", client.bin)),
        other => other,
    }
}

fn open(client: &Client, values: &Values, inside: bool) -> Result<()> {
    let mut listing = client
        .agents()
        .map_err(|error| startup_error(client, error))?;
    let mut booted = false;
    loop {
        match decide(inside, listing.as_ref())? {
            Action::Boot => {
                eprintln!("Starting Herdr and your Coordinator ...");
                let (agents, own_server) = boot(client)?;
                listing = Some(agents);
                booted = own_server;
            }
            Action::Focus(id) => {
                return focus(client, id, booted && values["ORCH_HERDR_TODO_PANE"] != "0");
            }
            Action::Launch => return launch(client, values, listing.as_ref(), booted),
        }
    }
}

fn focus(client: &Client, id: &str, restore: bool) -> Result<()> {
    let focused = client.query(&["agent", "focus", id])?;
    if focused["agent"]["pane_id"] != id {
        return Err(Error::Unavailable("Coordinator disappeared during startup"));
    }
    println!("Coordinator is already running.");
    if restore {
        super::restore::restore_todo(client)?;
    }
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

fn boot(client: &Client) -> Result<(Value, bool)> {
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
            let own = server.try_wait()?.is_none() && server_pid(client) == Some(server.id());
            return Ok((listing, own));
        }
        if server.try_wait()?.is_some() || Instant::now() >= deadline {
            return client
                .agents()?
                .map(|listing| (listing, false))
                .ok_or(Error::Unavailable("Herdr server did not become ready"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn server_pid(client: &Client) -> Option<u32> {
    use nix::sys::socket::{getsockopt, sockopt};
    use rustix::net;
    use std::os::unix::net::UnixStream;
    let cmd = subprocess::Exec::cmd(&client.bin).args(["status", "server", "--json"]);
    let output = super::command::read(cmd, Duration::from_secs(5)).ok()?;
    let status: Value = serde_json::from_slice(&output).ok()?;
    let address = net::SocketAddrUnix::new(status["socket"].as_str()?).ok()?;
    let fd = net::socket(net::AddressFamily::UNIX, net::SocketType::STREAM, None).ok()?;
    let socket = UnixStream::from(fd);
    socket.set_nonblocking(true).ok()?;
    net::connect(&socket, &address).ok()?;
    #[cfg(target_os = "macos")]
    let pid = getsockopt(&socket, sockopt::LocalPeerPid).ok()?;
    #[cfg(target_os = "linux")]
    let pid = getsockopt(&socket, sockopt::PeerCredentials).ok()?.pid();
    u32::try_from(pid).ok()
}

fn reusable(client: &Client, listing: &Value, booted: bool) -> Option<Value> {
    let workspaces = client.query(&["workspace", "list"]).ok()?;
    let panes = client.query(&["pane", "list"]).ok()?;
    restored(&workspaces, &panes, listing, |id| {
        let Ok(data) = client.query(&["pane", "process-info", "--pane", id]) else {
            return false;
        };
        idle_shell(&data["process_info"], id) && (booted || prompt_is_empty(client, id))
    })
    .cloned()
}

pub(super) fn prompt_is_empty(client: &Client, id: &str) -> bool {
    let read = subprocess::Exec::cmd(&client.bin).args([
        "pane", "read", id, "--source", "visible", "--format", "text",
    ]);
    let Ok(frame) = super::command::read(read, Duration::from_secs(5)) else {
        return false;
    };
    std::str::from_utf8(&frame).is_ok_and(empty_prompt)
}

fn launch(client: &Client, values: &Values, listing: Option<&Value>, booted: bool) -> Result<()> {
    let (root, created) = if let Some(row) = listing.and_then(|list| reusable(client, list, booted))
    {
        (row, false)
    } else {
        let response =
            client.query(&["workspace", "create", "--label", "Coordinator", "--focus"])?;
        (response["root_pane"].clone(), true)
    };
    let id = pane(&root)?;
    let readiness = claude::start(
        client,
        "coordinator",
        id,
        &claude::Session {
            name: "Coordinator",
            model: &values["ORCH_COORDINATOR_MODEL"],
            effort: &values["ORCH_COORDINATOR_EFFORT"],
            remote: true,
            close_on_failure: created,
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

fn check_claude() -> Result<()> {
    match child::run("claude", |c| c.args(["auth", "status"])) {
        Ok(out) if out.status.success() => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Err(Error::Message(format!(
            "Install Claude Code with `{}`, then sign in with `claude auth login`.",
            crate::domain::agents::providers::wizard::CLAUDE_INSTALL
        ))),
        _ => Err(Error::Unavailable(
            "Sign in with claude auth login, then retry.",
        )),
    }
}
