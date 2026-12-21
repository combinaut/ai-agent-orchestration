use super::{Instant, io};
use crate::{
    domain::agents::{Error, Herdr, Result},
    external::setup::child::Probes,
};
use serde_json::Value;
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::{Handle, Signals},
};
use std::thread::{self, JoinHandle};
use subprocess::{Exec, Redirection};

pub(super) struct Runner {
    bin: String,
    end: Instant,
    jobs: Probes,
    handle: Handle,
    listener: Option<JoinHandle<()>>,
}
impl Runner {
    pub(super) fn new(bin: String, end: Instant) -> io::Result<Self> {
        let jobs = Probes::default();
        let cancel = jobs.clone();
        let mut signals = Signals::new([SIGTERM, SIGHUP, SIGINT])?;
        let handle = signals.handle();
        let listener = thread::Builder::new().spawn(move || {
            if signals.forever().next().is_some() {
                cancel.close();
            }
        })?;
        Ok(Self {
            bin,
            end,
            jobs,
            handle,
            listener: Some(listener),
        })
    }
    fn execute(&self, cmd: Exec) -> Result<Vec<u8>> {
        let left = self
            .end
            .checked_duration_since(Instant::now())
            .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))?;
        let output = self.jobs.run(cmd.stdin(Redirection::Null), left);
        if self.listener.as_ref().is_some_and(JoinHandle::is_finished) {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        let output = output?;
        if !output.status.success() {
            return Err(Error::Message(format!("Herdr failed: {}", output.status)));
        }
        Ok(output.stdout)
    }
}
impl Drop for Runner {
    fn drop(&mut self) {
        self.handle.close();
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
    }
}
impl Herdr for Runner {
    fn query(&self, args: &[&str]) -> Result<Value> {
        let bytes = self.execute(Exec::cmd(&self.bin).args(args.iter().copied()))?;
        let mut data: Value = serde_json::from_slice(&bytes)?;
        data.get_mut("result")
            .map(Value::take)
            .ok_or(Error::Invalid("missing Herdr result"))
    }
    fn run(&self, args: &[String]) -> Result<()> {
        self.execute(Exec::cmd(&self.bin).args(args))?;
        Ok(())
    }
}
