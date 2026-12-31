use crate::{
    domain::{
        agents::{self, Herdr},
        open_work::{self, Work},
        pr_tabs::{Result, panes},
        settings::Values,
    },
    external::{open_work::Local, paths::Paths, settings},
};
use serde_json::{Map, Value, json};
use std::{
    ffi::OsStr,
    io,
    path::Path,
    time::{Duration, Instant},
};
use subprocess::{Exec, ExecExt, Job, Redirection, unix::JobExt};

const TIMEOUT: Duration = Duration::from_secs(5);
const CAP: usize = 1024 * 1024;

pub(super) struct Client<'a> {
    values: &'a Values,
    bin: String,
    pub(super) end: Instant,
}

impl<'a> Client<'a> {
    pub(super) fn new(values: &'a Values) -> Self {
        let bin = crate::external::agents::Client::new(values, None).bin;
        Self {
            values,
            bin,
            end: Instant::now() + TIMEOUT,
        }
    }

    fn exec(&self, args: impl IntoIterator<Item = impl Into<std::ffi::OsString>>) -> Exec {
        let mut command = Exec::cmd(&self.bin).args(args);
        let socket = &self.values["ORCH_HERDR_SOCKET"];
        if !socket.is_empty() {
            command = command.env("HERDR_SOCKET_PATH", socket);
        }
        command
    }
}

impl Herdr for Client<'_> {
    fn name_format(&self) -> agents::name_format::NameFormat {
        agents::name_format::NameFormat::settings(self.values).unwrap_or_default()
    }
    fn query(&self, args: &[&str]) -> agents::Result<Value> {
        let output = command(self.exec(args.iter().copied()), &self.bin, self.end)
            .map_err(agents::Error::Message)?;
        let mut value: Value = serde_json::from_slice(&output)?;
        value
            .get_mut("result")
            .map(Value::take)
            .ok_or(agents::Error::Invalid("'result'"))
    }

    fn run(&self, args: &[String]) -> agents::Result<()> {
        command(self.exec(args), &self.bin, Instant::now() + TIMEOUT)
            .map(|_| ())
            .map_err(agents::Error::Message)
    }
}

fn command(exec: Exec, bin: &str, end: Instant) -> Result<Vec<u8>> {
    let name = Path::new(bin)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or(bin);
    let remaining = || end.saturating_duration_since(Instant::now());
    let io_error = |e: io::Error| match e.kind() {
        io::ErrorKind::NotFound => format!("{name} not found on PATH"),
        io::ErrorKind::TimedOut => format!("{name} timed out after {}s", TIMEOUT.as_secs()),
        _ => e.to_string(),
    };
    if remaining().is_zero() {
        return Err(io_error(io::ErrorKind::TimedOut.into()));
    }
    let mut job = exec
        .env("LC_ALL", "C")
        .stdin(Redirection::Null)
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Pipe)
        .setpgid()
        .start()
        .map_err(io_error)?;
    let result = collect(&mut job, &remaining, name).map_err(io_error);
    if result.is_err() {
        let _ = job.send_signal_group(signal_hook::consts::SIGKILL);
        let _ = job.wait_timeout(Duration::from_millis(100));
        job.detach();
    }
    result
}

fn collect(job: &mut Job, remaining: &impl Fn() -> Duration, name: &str) -> io::Result<Vec<u8>> {
    let (stdout, stderr) = job
        .communicate()?
        .limit_size(2 * (CAP + 1))
        .limit_time(remaining())
        .read()?;
    if stdout.len() > CAP || stderr.len() > CAP {
        return Err(io::Error::other(format!("command output over {CAP} bytes")));
    }
    let status = job
        .wait_timeout(remaining())?
        .ok_or(io::ErrorKind::TimedOut)?;
    if !status.success() {
        let text: String = String::from_utf8_lossy(&stderr)
            .trim()
            .chars()
            .take(200)
            .collect();
        return Err(io::Error::other(format!("{name} failed: {text}")));
    }
    Ok(stdout)
}

fn snapshot(values: &Values) -> Result<(Work, Client<'_>, Local)> {
    let env = &values["ORCH_ENV"];
    if !matches!(env.as_str(), "" | "herdr") {
        return Err("pane jump needs install.env = \"herdr\"".into());
    }
    let client = Client::new(values);
    let git = Local(client.end);
    let work = open_work::load_with_roots(&client, &git, false).map_err(|e| match e {
        open_work::Error::Agent(agents::Error::Message(message)) => message,
        _ => format!("Herdr unavailable: {e}"),
    })?;
    Ok((work, client, git))
}

fn values() -> Result<Values> {
    settings::values().map_err(|_| "Cannot load settings: ConfigError".into())
}

pub(super) fn panes(keys: &[String]) -> Result<Value> {
    let values = values()?;
    let (work, _, git) = snapshot(&values)?;
    let selected = panes::select(&work, &git, keys);
    let asking = Paths::from_env().ok().map_or_else(Default::default, |p| {
        crate::external::agents::signals::asking(
            &p.claude.root().join("coordinator/worker-signals"),
        )
    });
    let panes: Map<_, _> = keys
        .iter()
        .map(|key| {
            let state = selected.get(key).map_or(Value::Null, |item| {
                let pane = item.pane;
                panes::state(
                    pane,
                    asking.contains(&(pane.workspace.clone(), pane.pane.clone())),
                )
            });
            (key.clone(), state)
        })
        .collect();
    Ok(json!({"ok": true, "panes": panes}))
}

pub(super) fn focus(key: &str) -> Result<Value> {
    let values = values()?;
    let (work, client, git) = snapshot(&values)?;
    let selected = panes::select(&work, &git, &[key.into()]);
    let candidate = selected
        .get(key)
        .ok_or_else(|| format!("no Herdr pane has {key} checked out"))?;
    let focus = candidate.focus(&work)?;
    client
        .run(&[focus.kind.into(), "focus".into(), focus.id.into()])
        .map_err(|e| e.to_string())?;
    raise_terminal(&values["ORCH_PR_TABS_TERMINAL_APP"])?;
    Ok(json!({"ok": true, "pane": focus.pane}))
}

fn raise_terminal(app: &str) -> Result<()> {
    if !cfg!(target_os = "macos") || app.is_empty() {
        return Ok(());
    }
    if !panes::valid_app(app) {
        return Err("ORCH_PR_TABS_TERMINAL_APP must be an application name".into());
    }
    let bin = "/usr/bin/open";
    command(
        Exec::cmd(bin).args(["-a", app]),
        bin,
        Instant::now() + TIMEOUT,
    )
    .map(|_| ())
}
