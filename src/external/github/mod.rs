mod capture;
mod files;
mod supervise;
mod write;
use crate::domain::reviews::github::{Error, Gh, Reply, Request, Result, State, Time, cooldown};
use rustix::time::{ClockId, clock_gettime};
use serde_json::json;
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    flag,
};
use std::{
    env, fs, io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
pub(crate) use supervise::supervise;

pub(crate) fn now() -> Time {
    Time {
        wall: seconds(ClockId::Realtime),
        mono: seconds(ClockId::Monotonic),
    }
}
fn seconds(id: ClockId) -> f64 {
    Duration::try_from(clock_gettime(id))
        .unwrap_or_default()
        .as_secs_f64()
}
pub(crate) struct Client {
    dir: PathBuf,
    path: PathBuf,
    pub(crate) cancel: Arc<AtomicUsize>,
}
impl Client {
    pub(crate) fn new() -> Result<Self> {
        let dir = env::var_os("GITHUB_POLL_STATE_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::home_dir().map(|p| p.join(".cache/orch-github-poll")))
            .ok_or_else(|| Error::Message("cannot resolve home directory".into()))?;
        let cancel = Arc::new(AtomicUsize::new(0));
        for sig in [SIGTERM, SIGHUP, SIGINT] {
            flag::register_usize(
                sig,
                cancel.clone(),
                usize::try_from(sig).unwrap_or_default(),
            )?;
        }
        Ok(Self {
            path: dir.join("github.json"),
            dir,
            cancel,
        })
    }
    fn check(&self, deadline: Time) -> Result<f64> {
        let signal = self.cancel.load(Ordering::Relaxed);
        if signal != 0 {
            return Err(Error::Signal(u8::try_from(signal).unwrap_or(1)));
        }
        let left = deadline.left(now());
        if left <= 0. {
            return Err(Error::Deadline(self.path.clone()));
        }
        Ok(left)
    }
    pub(crate) fn pause(&self, seconds: f64, deadline: Time) -> Result<()> {
        let end = now().mono + seconds;
        loop {
            let left = self.check(deadline)?.min(end - now().mono);
            if left <= 0. {
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs_f64(left.min(0.1)));
        }
    }
    fn admit(&self, deadline: Time, caller: &'static str) -> Result<State> {
        let data = files::read(&self.path);
        if let Ok(value) = &data
            && cooldown(value, now().wall) > 0.
        {
            return Err(self.cooling());
        }
        let Some(mut state) = data.ok().and_then(|v| State::load(v, caller, now())) else {
            return self.recover();
        };
        let spacing = state.spacing(now());
        if caller == "github_write.py" && spacing >= self.check(deadline)? {
            return Err(Error::Message(
                "GitHub write timeout exhausted before an attempt".into(),
            ));
        }
        if spacing >= self.check(deadline)? {
            return Err(self.busy(true));
        }
        self.pause(spacing, deadline)?;
        state.pending(now());
        files::save(&self.path, &state.data)?;
        if self.check(deadline)? < 2. {
            return Err(self.busy(true));
        }
        Ok(state)
    }
    fn recover(&self) -> Result<State> {
        let path = self.path.display();
        fs::rename(
            &self.path,
            self.path.with_file_name(format!(
                "github.json.corrupt.{}",
                jiff::Timestamp::now().as_nanosecond()
            )),
        )
        .map_err(|e| Error::Message(format!("GitHub poll state {path}: {e}")))?;
        files::save(&self.path, &json!({"until":now().wall+60.}))?;
        Err(Error::Admission(format!(
            "GitHub poll state recovered at {path}; cooldown 60s; read not attempted"
        )))
    }
}
impl Gh for Client {
    fn invoke(&self, request: &Request<'_>) -> Result<Reply> {
        let lock = self.lock(request.deadline, false)?;
        let holder = self.dir.join("holder.json");
        files::record(&holder)?;
        let mut state = self.admit(request.deadline, request.caller)?;
        rustix::io::fcntl_setfd(&lock, rustix::io::FdFlags::empty()).map_err(io::Error::from)?;
        let mut reply = self.capture(request, &holder)?;
        if let Err(source) = self.finish(request, &holder, &mut state, &mut reply) {
            return Err(Error::Completed {
                source: Box::new(source),
                stdout: reply.stdout,
            });
        }
        reply.check_repo(request.args)
    }
}
impl Client {
    fn finish(
        &self,
        request: &Request<'_>,
        holder: &std::path::Path,
        state: &mut State,
        reply: &mut Reply,
    ) -> Result<()> {
        let record = files::read(holder)?;
        let start = match (record["since"].as_f64(), record["monotonic"].as_f64()) {
            (Some(wall), Some(mono)) => Time { wall, mono },
            _ => now(),
        };
        state.finish(start, now(), reply, request.base, request.jitter);
        files::save(&self.path, &state.data)?;
        self.check(request.deadline).map(|_| ())
    }
}
pub(crate) fn jitter(min: f64, max: f64) -> f64 {
    let n = getrandom::u32().unwrap_or(u32::MAX);
    min + (max - min) * (f64::from(n) / f64::from(u32::MAX))
}
