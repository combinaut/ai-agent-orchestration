use super::lock;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
use subprocess::{Exec, Redirection};

fn record(name: &str) -> io::Result<PathBuf> {
    let socket = env::var("HERDR_SOCKET_PATH").map_err(io::Error::other)?;
    let hash = Sha256::digest(socket.as_bytes());
    let key = u64::from_be_bytes(hash[..8].try_into().map_err(io::Error::other)?);
    let plugin = format!("combinaut.{name}");
    let home = crate::paths::Paths::from_env().map_err(io::Error::other)?;
    let default = home
        .claude
        .home()
        .join(".local/state/herdr/plugins")
        .join(&plugin);
    let dir = env::var_os("HERDR_PLUGIN_STATE_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("XDG_STATE_HOME")
                .filter(|s| !s.is_empty() && !default.is_dir())
                .map(|s| PathBuf::from(s).join("herdr/plugins").join(plugin))
        })
        .unwrap_or(default);
    fs::create_dir_all(&dir)?;
    Ok(dir.join(format!("{name}-popup-{key:016x}.json")))
}

pub(crate) struct Session {
    _lease: File,
    path: PathBuf,
    pid: u32,
}

impl Session {
    pub(crate) fn register(name: &str) -> io::Result<Option<Self>> {
        if env::var_os("HERDR_SOCKET_PATH").is_none_or(|v| v.is_empty()) {
            return Ok(None);
        }
        let path = record(name)?;
        let lease = lock(&path.with_extension("live"))?;
        let pid = std::process::id();
        let socket = env::var("HERDR_SOCKET_PATH").map_err(io::Error::other)?;
        let token = env::var(format!("ORCH_{}_POPUP_TOKEN", name.to_uppercase())).ok();
        let data = serde_json::json!({"pid":pid,"socket":socket,"token":token,"registered_at":super::now()});
        let mut temp = tempfile::NamedTempFile::new_in(path.with_file_name("."))?;
        serde_json::to_writer(&mut temp, &data)?;
        temp.persist(&path)?;
        Ok(Some(Self {
            _lease: lease,
            path,
            pid,
        }))
    }

    pub(crate) fn replaced(&self) -> bool {
        read(&self.path)["pid"] != self.pid
    }
}

fn read(path: &std::path::Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn live(path: &std::path::Path) -> io::Result<bool> {
    match super::try_lock(&path.with_extension("live")) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(true),
        Err(e) => Err(e),
    }
}

const TICK: Duration = Duration::from_millis(50);
const LIMIT: Duration = Duration::from_secs(5);

pub(crate) fn occupied() -> io::Result<bool> {
    for name in ["usage", "todo", "settings", "quota", "questions", "update"] {
        let path = record(name)?;
        if path.exists() && live(&path)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn open(name: &str) -> io::Result<()> {
    let path = record(name)?;
    let _opening = lock(&path.with_extension("lock"))?;
    if live(&path)? {
        if matches!(name, "usage" | "update") {
            return Ok(());
        }
        fs::remove_file(&path)?;
        let start = Instant::now();
        while live(&path)? && start.elapsed() < LIMIT {
            thread::sleep(TICK);
        }
        if live(&path)? {
            return Err(io::Error::other("earlier popup did not exit"));
        }
    }
    start(name, &path)
}
fn start(name: &str, path: &std::path::Path) -> io::Result<()> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    let token = format!("{:032x}", u128::from_ne_bytes(bytes));
    let started = super::now();
    launch(name, &token)?;
    let start = Instant::now();
    while start.elapsed() < LIMIT {
        let data = read(path);
        if live(path)?
            && (data["token"] == token
                || (data["token"].is_null()
                    && data["registered_at"].as_f64().is_some_and(|v| v >= started)))
        {
            return Ok(());
        }
        thread::sleep(TICK);
    }
    Err(io::Error::other(format!(
        "{name} popup did not register its process"
    )))
}

fn launch(name: &str, token: &str) -> io::Result<()> {
    let binary = env::var("HERDR_BIN_PATH").unwrap_or_else(|_| "herdr".into());
    let plugin = format!("combinaut.{name}");
    let assignment = format!("ORCH_{}_POPUP_TOKEN={token}", name.to_uppercase());
    let base = [
        "plugin",
        "pane",
        "open",
        "--plugin",
        &plugin,
        "--entrypoint",
        "view",
    ];
    let mut with_token = base.to_vec();
    with_token.extend(["--env", &assignment]);
    let mut args = with_token.as_slice();
    let start = Instant::now();
    loop {
        let (ok, message) = command(&binary, args)?;
        let data: Value = serde_json::from_str(message.trim()).unwrap_or_default();
        if ok && data["error"].is_null() {
            return Ok(());
        }
        let lower = message.to_lowercase().replace('_', " ");
        if args.len() > base.len() && (lower.contains("env") || lower.contains("unknown ")) {
            args = &base;
            continue;
        }
        if data["error"]["code"] != "ui_busy" || start.elapsed() >= Duration::from_secs(3) {
            return Err(io::Error::other(message));
        }
        thread::sleep(TICK);
    }
}

fn command(binary: &str, args: &[&str]) -> io::Result<(bool, String)> {
    let mut job = Exec::cmd(binary)
        .args(args.iter().copied())
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Merge)
        .start()
        .map_err(io::Error::other)?;
    let deadline = Instant::now() + LIMIT;
    let result = job
        .communicate()
        .map_err(io::Error::other)?
        .limit_time(LIMIT)
        .limit_size(1 << 20)
        .read();
    if let Ok((out, _)) = result
        && let Some(status) = job
            .wait_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(io::Error::other)?
    {
        return Ok((status.success(), String::from_utf8_lossy(&out).into_owned()));
    }
    let _ = job.kill();
    Err(io::Error::other("Herdr popup launch timed out"))
}
