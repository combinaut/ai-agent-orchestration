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
        self.client.invoke(r).map_err(|error| match error {
            Error::Deadline(_) => Error::Message(format!(
                "GitHub write deadline exceeded; the write may have been applied. Check GitHub before retrying. {error}"
            )),
            other => other,
        })
    }
}
impl Writer for Session<'_> {
    fn verify(&self, target: &Target<'_>, deadline: Time) -> Result<Verified> {
        let api = crate::external::reviews::Read {
            client: self.client,
            deadline: Some(deadline),
        };
        let (verified, output) = api
            .gate(&target.query(), target.selector, true)
            .map_err(crate::external::reviews::failure)?;
        if deadline.left(now()) < 2. {
            return Err(Error::Message(
                "GitHub write timeout exhausted after the gate check".into(),
            ));
        }
        if !output.is_empty() {
            eprintln!("{output}");
        }
        Ok(verified)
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
