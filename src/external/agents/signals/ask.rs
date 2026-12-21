use super::{
    Duration, Error, Result, Store, Value, json, load, nonce, now, questions::alive, signals,
};
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    flag,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

pub(crate) struct Ask {
    end: Instant,
    timeout: f64,
    stop: Arc<AtomicBool>,
}

impl Ask {
    pub(crate) fn discovery_error(&self, e: Error) -> Error {
        if Instant::now() >= self.end {
            Error::Message(format!("question timed out after {}s", self.timeout))
        } else {
            e
        }
    }
    pub(crate) fn new(timeout: f64) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        for sig in [SIGHUP, SIGINT, SIGTERM] {
            flag::register(sig, stop.clone())?;
        }
        let end = Duration::try_from_secs_f64(timeout)
            .ok()
            .filter(|d| !d.is_zero())
            .and_then(|d| Instant::now().checked_add(d))
            .ok_or(Error::Invalid(
                "timeout must be a positive finite number of seconds",
            ))?;
        Ok(Self { end, timeout, stop })
    }
    pub(super) fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    pub(crate) fn deadline(&self) -> Instant {
        self.end
    }
    pub(crate) fn timed_out(&self, id: &str) -> Error {
        if id.is_empty() {
            return Error::Message(format!(
                "question timed out after {}s before creation",
                self.timeout
            ));
        }
        Error::Message(format!("question {id}timed out after {}s", self.timeout))
    }
}

impl Store {
    fn retire(&self, id: &str, pane: &str) -> Result<()> {
        let v = json(&self.dir.join(format!("{id}.json")))?;
        if v["pane"] != pane {
            return Ok(());
        }
        let running = alive(&v);
        let busy = Error::Invalid("pane has a previous question awaiting panel cleanup");
        if v["cleanup"] == true {
            return if running { Err(busy) } else { Ok(()) };
        }
        if running && v["deadline"].as_f64().is_some_and(|t| t > now()) {
            return Err(Error::Invalid("pane already has a pending question"));
        }
        if !self.clear(id, v)? && running {
            return Err(busy);
        }
        Ok(())
    }

    fn create(&self, ask: &Ask, mut v: Value, question: &str, options: &str) -> Result<String> {
        let pane = signals::worker(&v)?;
        if question.trim().is_empty() {
            return Err(Error::Invalid("question must not be empty"));
        }
        let _lock = self.ask_lock(ask, "")?;
        if ask.cancelled() {
            return Err(Error::Invalid("question cancelled"));
        }
        for id in self.ids()? {
            self.retire(&id, pane)?;
        }
        if self.ids()?.len() >= 200 {
            return Err(Error::Invalid(
                "worker question capacity reached (200); clear pending panel cleanup",
            ));
        }
        let left = ask.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ask.timed_out(""));
        }
        let id = format!("signal-{}", nonce()?);
        let at = now();
        v["at"] = at.into();
        v["deadline"] = (at + left.as_secs_f64()).into();
        v["id"] = id.clone().into();
        v["asker_pid"] = std::process::id().into();
        v["kind"] = "question".into();
        v["question"] = question.into();
        v["options"] = options.into();
        self.save(&self.dir.join(format!("{id}.json")), &v.to_string())?;
        Ok(id)
    }

    fn ask_lock(&self, ask: &Ask, id: &str) -> Result<Option<std::fs::File>> {
        self.lock(Some((ask, id.is_empty()))).map_err(|e| match e {
            _ if ask.cancelled() => Error::Invalid("question cancelled"),
            Error::Io(ref err) if err.kind() == std::io::ErrorKind::TimedOut => ask.timed_out(id),
            _ => e,
        })
    }

    pub(crate) fn ask(&self, ask: &Ask, v: Value, question: &str, options: &str) -> Result<()> {
        let id = self.create(ask, v, question, options)?;
        loop {
            let lock = self.ask_lock(ask, &format!("{id} "))?;
            let reply = load(&self.dir.join(format!("{id}.answer")))?;
            let left = ask.end.saturating_duration_since(Instant::now());
            let stopped = ask.cancelled();
            if stopped || reply.is_some() || left.is_zero() {
                let current = json(&self.dir.join(format!("{id}.json")))?;
                self.clear(&id, current)?;
                return finish(ask, &id, reply, stopped);
            }
            drop(lock);
            std::thread::sleep(left.min(Duration::from_secs(1)));
        }
    }
}

fn finish(ask: &Ask, id: &str, reply: Option<String>, stopped: bool) -> Result<()> {
    if stopped {
        return Err(Error::Invalid("question cancelled"));
    }
    let text = reply.ok_or_else(|| ask.timed_out(&format!("{id} ")))?;
    println!("{}", text.trim());
    Ok(())
}
