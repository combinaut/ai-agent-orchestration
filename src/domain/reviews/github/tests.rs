use super::*;
use serde_json::json;
const SAVED: &str = include_str!("../../../../tests/fixtures/github/github.json");
const LIMITED: &str = include_str!("../../../../tests/fixtures/github/limited.txt");
const NOW: Time = Time {
    wall: 100.,
    mono: 10.,
};
#[test]
fn spaces_three_hundred_starts() {
    let mut data = serde_json::from_str(SAVED).unwrap();
    let mut now = NOW;
    for _ in 0..300 {
        let mut state = State::load(data, "github_poll.py", now).unwrap();
        assert_eq!(state.spacing(now), 3.);
        assert_eq!(state.spacing(now.after(1.)), 2.);
        now = now.after(3.);
        state.pending(now);
        data = state.data;
        data["pending_start"] = json!(false);
    }
    assert_eq!(data["callers"]["github_poll.py"]["started"], 301);
}
#[test]
fn malformed_and_pending() {
    let mut data: serde_json::Value = serde_json::from_str(SAVED).unwrap();
    data["pending_start"] = json!(true);
    assert_eq!(
        State::load(data.clone(), "github_poll.py", NOW)
            .unwrap()
            .spacing(NOW.after(50.)),
        3.
    );
    data["callers"]["github_poll.py"]["limited"] = json!(-1);
    assert!(State::load(data, "github_poll.py", NOW).is_none());
}
#[test]
fn redacts_and_limits() {
    let trace = Trace::parse(LIMITED);
    assert_eq!(trace.message, "gh: rate limit exceeded");
    assert!(trace.limited());
    assert_eq!(trace.delay(100.), Some(120.));
    let poison =
        format!("< HTTP/2.0 200\n< Content-Type: text/plain\n\n{LIMITED}* Request took 1ms\n");
    assert!(!Trace::parse(&poison).limited());
}
#[test]
fn delay_bounds() {
    for (header, delay) in [
        ("Retry-After: 86400", Some(3600.)),
        ("Retry-After: Thu, 01 Jan 1970 00:02:00 GMT", Some(20.)),
        ("X-RateLimit-Reset: 125", None),
        (
            "X-RateLimit-Remaining: 0\n< X-RateLimit-Reset: 125",
            Some(25.),
        ),
    ] {
        assert_eq!(
            Trace::parse(&format!("< HTTP/2 403\n< {header}")).delay(100.),
            delay
        );
    }
}
#[test]
fn mixed_clocks_keep_the_longer_wait() {
    let data = serde_json::from_str(SAVED).unwrap();
    let state = State::load(data, "github_poll.py", NOW).unwrap();
    assert_eq!(
        state.spacing(Time {
            wall: 101.,
            mono: 50000.
        }),
        2.
    );
    assert_eq!(
        state.spacing(Time {
            wall: 50000.,
            mono: 11.
        }),
        2.
    );
}
use std::cell::Cell;
struct Fake {
    calls: Cell<usize>,
    limits: usize,
}
impl Gh for Fake {
    fn invoke(&self, r: &Request<'_>) -> Result<Reply> {
        let n = self.calls.get();
        self.calls.set(n + 1);
        assert!(n < 6);
        if n == 0 {
            return Err(Error::Admission("busy".into()));
        }
        let limited = n <= self.limits;
        Ok(Reply {
            code: 1,
            stdout: r.input.unwrap_or_default().to_vec(),
            stderr: "failure".into(),
            limited,
        })
    }
}
impl write::Writer for Fake {
    fn verify(&self, _: &gate::Target<'_>, _: Time) -> Result<gate::Verified> {
        unreachable!()
    }
    fn delay(&self) -> f64 {
        30.
    }
    fn jitter(&self) -> f64 {
        0.
    }
    fn ready(&self, _: Time) -> Result<()> {
        Ok(())
    }
}
fn send(args: &str, input: Option<&[u8]>, limits: usize, expected: usize) -> Result<Reply> {
    let fake = Fake {
        calls: Cell::new(0),
        limits,
    };
    let args = args
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let result = write::run(
        &fake,
        &mut Request {
            args: &args,
            input,
            caller: "test",
            base: 1.,
            jitter: 0.,
            deadline: NOW,
        },
    );
    assert_eq!(fake.calls.get(), expected + 1);
    result
}
#[test]
fn fourth_limit_ends_retry() {
    assert!(matches!(
        send("api foo", None, 5, 4),
        Err(Error::Message(_))
    ));
    assert!(matches!(
        send("workflow run x", None, 5, 4),
        Err(Error::Message(_))
    ));
}
#[test]
fn uncertain_is_terminal() {
    let reply = send("api foo", None, 0, 1).unwrap();
    assert_eq!(reply.stderr, "failure");
}
#[test]
fn unsafe_side_effects_stop() {
    for command in [
        "api --paginate=true",
        "pr create",
        "api --input -",
        "workflow run y --json",
        "api -Fbody=@-",
        "api --raw-field=x=@-",
    ] {
        let reply = send(command, None, 1, 1).unwrap();
        assert!(reply.stderr.contains("not replayed"));
    }
    assert_eq!(
        send("api --input=-", Some(b"body"), 1, 2).unwrap().stdout,
        b"body"
    );
}
