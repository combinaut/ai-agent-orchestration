use super::{
    gate::{Target, Verified},
    *,
};
use std::cell::Cell;

const URL: &str = "https://github.com/acme/app/pull/7";
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Pass,
    Busy,
    Limited,
    Denied,
}
struct Gate {
    outcome: Outcome,
    verified: Cell<bool>,
    invoked: Cell<bool>,
    command: &'static str,
}
impl Gh for Gate {
    fn invoke(&self, request: &Request<'_>) -> Result<Reply> {
        assert!(self.verified.get());
        assert!(!self.invoked.replace(true));
        if self.command == "merge" {
            assert_eq!(
                request.args,
                ["pr", "merge", "--match-head-commit", HEAD, "--", URL]
            );
        } else {
            assert_eq!(request.args, ["pr", "ready", "--", URL]);
        }
        if self.outcome == Outcome::Busy {
            return Err(Error::Admission("busy".into()));
        }
        let limited = self.outcome == Outcome::Limited;
        Ok(Reply {
            code: u8::from(limited),
            limited,
            stdout: vec![],
            stderr: String::new(),
        })
    }
}
impl write::Writer for Gate {
    fn verify(&self, target: &Target<'_>, _: Time) -> Result<Verified> {
        assert!(!self.verified.replace(true));
        assert_eq!(target.selector, Some("7"));
        if self.outcome == Outcome::Denied {
            return Err(Error::Message("denied".into()));
        }
        Ok(Verified {
            url: URL.into(),
            head: HEAD.into(),
        })
    }
    fn ready(&self, _: Time) -> Result<()> {
        Ok(())
    }
    fn delay(&self) -> f64 {
        30.
    }
    fn jitter(&self) -> f64 {
        0.
    }
}
fn send(command: &'static str, outcome: Outcome) -> Result<Reply> {
    let gate = Gate {
        command,
        outcome,
        verified: Cell::new(false),
        invoked: Cell::new(false),
    };
    let args = ["pr", command, "7"].map(str::to_owned);
    let result = write::run(
        &gate,
        &mut Request {
            args: &args,
            input: None,
            caller: "test",
            base: 1.,
            jitter: 0.,
            deadline: Time {
                wall: 100.,
                mono: 10.,
            },
        },
    );
    assert!(gate.verified.get());
    assert_eq!(gate.invoked.get(), outcome != Outcome::Denied);
    result
}
#[test]
fn gated_writes_pin_one_attempt_after_verification() {
    for command in ["ready", "merge"] {
        assert_eq!(send(command, Outcome::Pass).unwrap().code, 0);
        assert!(
            send(command, Outcome::Busy)
                .err()
                .unwrap()
                .to_string()
                .contains("admission changed")
        );
        let reply = send(command, Outcome::Limited).unwrap();
        assert!(reply.limited && reply.stderr.contains("not replayed"));
        assert_eq!(
            send(command, Outcome::Denied).err().unwrap().to_string(),
            "denied"
        );
    }
}

#[test]
fn parsing_distinguishes_reversals_and_literal_selectors() {
    for (command, gated) in [
        ("pr ready --undo", false),
        ("pr ready --undo=false", true),
        ("pr merge --disable-auto", false),
        ("pr merge --disable-auto=false", true),
        ("pr merge -- --disable-auto", true),
        ("pr close 1", false),
        ("issue merge", false),
    ] {
        let args = command
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert_eq!(Target::parse(&args).unwrap().is_some(), gated, "{command}");
    }
}
#[test]
fn selector_and_flag_values_survive_pinning() {
    let args = ["pr", "merge", "--", "--"].map(str::to_owned);
    assert_eq!(Target::parse(&args).unwrap().unwrap().selector, Some("--"));
    assert!(Target::parse(&["pr", "ready", "1", "2"].map(str::to_owned)).is_err());
    assert!(Target::parse(&["pr", "merge", "-R"].map(str::to_owned)).is_err());
    let args = [
        "pr", "merge", "-R", "o/r", "-t", "title", "-Afoo", "--body=b", "--squash",
    ]
    .map(str::to_owned);
    let target = Target::parse(&args).unwrap().unwrap();
    assert_eq!(&target.query()[4..], ["--repo", "o/r"]);
    let args = target
        .pinned(Verified {
            url: URL.into(),
            head: HEAD.into(),
        })
        .unwrap();
    assert_eq!(
        &args[2..9],
        ["-t", "title", "-A", "foo", "--body", "b", "--squash"]
    );
}
