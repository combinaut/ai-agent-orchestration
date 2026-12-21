use super::{Gh, Poll, Request, Result, Value, github, invalid};
impl Poll {
    pub(crate) fn status(&mut self, key: &str) -> Result<&'static str> {
        let args = ["api".into(), endpoint(key)?];
        let now = github::now();
        let left = self.end.left(now).min(30.);
        if left <= 2. {
            return Err(invalid("departure window exhausted during contention"));
        }
        let reply = self
            .client
            .invoke(&Request {
                args: &args,
                input: None,
                deadline: now.after(left),
                base: 60.,
                jitter: github::jitter(1., 5.),
                caller: "orch-watch",
            })
            .map_err(invalid)?;
        self.remaining = self
            .remaining
            .checked_sub(reply.stdout.len())
            .ok_or_else(|| invalid("PR snapshot exceeds 32 MiB"))?;
        if reply.code != 0 {
            return Err(invalid(reply.stderr));
        }
        let data: Value = serde_json::from_slice(&reply.stdout)?;
        match data["state"].as_str() {
            Some("open") => Ok("OPEN"),
            Some("closed") if data["merged"] == true => Ok("MERGED"),
            Some("closed") => Ok("CLOSED"),
            _ => Err(invalid("invalid PR response")),
        }
    }
}

fn endpoint(key: &str) -> Result<String> {
    let (repo, number) = key
        .rsplit_once('#')
        .ok_or_else(|| invalid("invalid PR key"))?;
    if repo.split('/').count() != 2
        || repo.split('/').any(|s| {
            matches!(s, "" | "." | "..")
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        || number.parse::<u64>().is_err()
    {
        return Err(invalid("invalid PR key"));
    }
    Ok(format!("repos/{repo}/pulls/{number}"))
}
