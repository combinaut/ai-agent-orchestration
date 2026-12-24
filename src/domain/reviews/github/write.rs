use super::{
    Error, Gh, Reply, Request, Result, Time,
    gate::{Target, Verified},
};
use std::fmt::Write;

fn workflow(args: &[String]) -> bool {
    matches!(args,[a,b,..] if a=="workflow" && b=="run")
}
fn stdin_path(path: &str) -> bool {
    matches!(path, "-" | "/dev/stdin" | "/dev/fd/0" | "/proc/self/fd/0")
}
fn field(text: &str) -> bool {
    text.split_once('=')
        .map_or(text, |(_, value)| value)
        .strip_prefix('@')
        .is_some_and(stdin_path)
}
fn input(arg: &str, next: &str) -> bool {
    match arg {
        "--input" | "--body-file" => stdin_path(next),
        _ if arg.starts_with("--input=") || arg.starts_with("--body-file=") => arg
            .split_once('=')
            .is_some_and(|(_, path)| stdin_path(path)),
        "-F" | "--field" | "-f" | "--raw-field" => field(next),
        _ => ["-F", "-f", "--field=", "--raw-field="]
            .iter()
            .any(|p| arg.strip_prefix(p).is_some_and(field)),
    }
}
pub(crate) fn reads_stdin(args: &[String]) -> bool {
    workflow(args) && args.iter().any(|s| s == "--json")
        || args
            .iter()
            .enumerate()
            .any(|(i, arg)| input(arg, args.get(i + 1).map_or("", String::as_str)))
}
fn replayable(r: &Request<'_>) -> bool {
    if r.input.is_none() && reads_stdin(r.args) {
        return false;
    }
    if workflow(r.args) {
        return true;
    }
    r.args.first().is_some_and(|s| s == "api")
        && !r
            .args
            .iter()
            .any(|a| a.split('=').next() == Some("--paginate"))
}
fn refused(reply: &mut Reply, delay: f64) {
    if !reply.stderr.is_empty() {
        reply.stderr.push('\n');
    }
    reply.stderr.push_str("GitHub secondary/rate limit confirmed; command not replayed because it may have side effects beyond one request.");
    if delay > 0. {
        let _ = write!(reply.stderr, " Shared cooldown: {delay:.1}s.");
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CooldownAction {
    Expire,
    Wait,
    Proceed,
}

pub(crate) fn cooldown_action(wait: f64, remaining: f64) -> CooldownAction {
    if wait > 0. && wait >= remaining {
        return CooldownAction::Expire;
    }
    if wait > 0. {
        return CooldownAction::Wait;
    }
    CooldownAction::Proceed
}

pub(crate) trait Writer: Gh {
    fn verify(&self, target: &Target<'_>, deadline: Time) -> Result<Verified>;
    fn ready(&self, deadline: Time) -> Result<()>;
    fn delay(&self) -> f64;
    fn jitter(&self) -> f64;
}
pub(crate) fn run(client: &impl Writer, r: &mut Request<'_>) -> Result<Reply> {
    let target = Target::parse(r.args)?;
    if let Some(pr) = &target {
        return gated(client, r, pr);
    }
    let mut attempts = 0;
    loop {
        client.ready(r.deadline)?;
        r.jitter = client.jitter();
        let mut reply = match client.invoke(r) {
            Err(Error::Admission(_)) => continue,
            other => other?,
        };
        attempts += 1;
        if !reply.limited {
            return Ok(reply);
        }
        if !replayable(r) {
            refused(&mut reply, client.delay());
            return Ok(reply);
        }
        if attempts >= 4 {
            return Err(Error::Message(
                "GitHub write retry attempts exhausted".into(),
            ));
        }
    }
}

fn gated(client: &impl Writer, r: &Request<'_>, pr: &Target<'_>) -> Result<Reply> {
    client.ready(r.deadline)?;
    let args = pr.pinned(client.verify(pr, r.deadline)?)?;
    let mut reply = match client.invoke(&Request {
        args: &args,
        jitter: client.jitter(),
        ..*r
    }) {
        Err(Error::Admission(_)) => {
            return Err(Error::Message(
                "GitHub write admission changed after the gate check; write not attempted".into(),
            ));
        }
        other => other?,
    };
    if reply.limited {
        refused(&mut reply, client.delay());
    }

    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::{CooldownAction, cooldown_action};

    #[test]
    fn cooldown_must_fit_the_remaining_budget() {
        for (wait, remaining, action) in [
            (0., 10., CooldownAction::Proceed),
            (2., 10., CooldownAction::Wait),
            (2., 1., CooldownAction::Expire),
        ] {
            assert_eq!(cooldown_action(wait, remaining), action);
        }
    }
}
