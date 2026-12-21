use super::{Client, Error, Gh, Reply, Request, Result, Time, files, jitter, now};
use crate::domain::reviews::github::gate::{Target, Verified};
use crate::domain::reviews::github::write::{self, CooldownAction, Writer};
use std::{env, fs, io};

struct Session<'a> {
    client: &'a Client,
    max: f64,
}
impl Gh for Session<'_> {
    fn invoke(&self, r: &Request<'_>) -> Result<Reply> {
        self.client.invoke(r)
    }
}
impl Writer for Session<'_> {
    fn verify(&self, target: &Target<'_>, deadline: Time) -> Result<Verified> {
        let args = target.query();
        let result = self.invoke(&Request {
            args: &args,
            caller: "github_write.py",
            deadline,
            base: 60.,
            jitter: jitter(1., 5.),
            input: None,
        });
        let reason = match result {
            Err(e @ Error::Signal(_)) => return Err(e),
            Err(e) => format!("cannot read pull request: {e}"),
            Ok(reply) if reply.code != 0 => reply
                .stderr
                .lines()
                .last()
                .unwrap_or("gh pr view failed")
                .into(),
            Ok(_) if deadline.left(now()) < 2. => {
                return Err(Error::Message(
                    "GitHub write timeout exhausted after the gate check".into(),
                ));
            }
            Ok(_) => "acceptance gate unavailable".into(),
        };
        let lines = ["independent review", "finalize sweep", "pr-defend"]
            .map(|s| format!("FAIL {s} - {reason}"));
        Err(Error::Message(lines.join("\n")))
    }
    fn delay(&self) -> f64 {
        self.client.delay()
    }
    fn jitter(&self) -> f64 {
        jitter(0., self.max)
    }
    fn ready(&self, deadline: Time) -> Result<()> {
        let wait = self.delay();
        match write::cooldown_action(wait, deadline.left(now())) {
            CooldownAction::Expire => {
                return Err(Error::Message(format!(
                    "GitHub write cooldown needs {wait:.1}s; caller timeout would expire"
                )));
            }
            CooldownAction::Wait => self.client.pause(wait, deadline)?,
            CooldownAction::Proceed => (),
        }
        if deadline.left(now()) < 2. {
            return Err(Error::Message(
                "GitHub write timeout exhausted before an attempt".into(),
            ));
        }
        Ok(())
    }
}
fn setting(key: &str, label: &str, default: f64) -> Result<f64> {
    let Ok(s) = env::var(key) else {
        return Ok(default);
    };
    let n = s
        .trim()
        .parse::<f64>()
        .map_err(|_| Error::Message(format!("{label} must be a number")))?;
    if !n.is_finite() || n < 0. {
        return Err(Error::Message(format!("{label} must be non-negative")));
    }
    Ok(n)
}
impl Client {
    pub(crate) fn write(
        &self,
        args: &[String],
        timeout: f64,
        input: Option<&[u8]>,
    ) -> Result<Reply> {
        if timeout <= 0. {
            return Err(Error::Message(
                "GitHub write timeout must be positive".into(),
            ));
        }
        let base = setting("GITHUB_WRITE_BACKOFF_BASE", "backoff base", 60.)?;
        let max = setting("GITHUB_WRITE_JITTER_MAX", "jitter", 5.)?;
        let deadline = now().after(timeout);
        let _lock = self.lock(deadline, true)?;
        let holder = self.dir.join("github-write-holder.json");
        files::record(&holder)?;
        let mut request = Request {
            args,
            caller: "github_write.py",
            input,
            deadline,
            base,
            jitter: 0.,
        };
        let result = write::run(&Session { client: self, max }, &mut request);
        if let Err(error) = fs::remove_file(holder)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error.into());
        }
        result
    }
}
