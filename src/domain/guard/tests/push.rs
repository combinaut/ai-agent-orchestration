use super::{FIXTURE, Path, denial, reasons};

const STEPS: &[&str] = &[
    "cargo fmt || true",
    "x || exit 1",
    "(source env.sh && pytest)",
    "case a in a) echo ok;; *) true;; esac",
    "(cd app && bash -c 'npm test')",
    "(. ./env.sh; pytest | tail -3)",
    "cargo test 2>&1 | tail -5",
    "cd app && cd ..",
    "bash -c 'npm test'",
    "source env.sh",
    "for f in a b; do echo $f; done",
    "if test -f x; then cat x; fi",
    "{ cat <<EOF\nhello\nEOF\n}",
    "{ git status; echo done; }",
    "check() { cargo fmt; }",
    "(cd app && cargo test)",
    "git add -A",
    "git commit -am x",
    "echo \"$(uname)\"",
    "sh t.sh",
    "git log --oneline | head",
    "(echo start; (sh -c 'npm test'))",
    "x && cd ../other",
];

const JOINS: &[&str] = &[" && ", "; ", "\n"];

#[test]
fn ordinary_steps_preserve_push_decisions() {
    assert_eq!(push_decision("git push"), None);
    check_steps();
    check_pairs();
    check_triples();
}

fn check_steps() {
    for step in STEPS {
        check_step(step);
    }
}

fn check_step(step: &str) {
    for join in JOINS {
        check_pushes(&format!("{step}{join}git push"));
    }
}

fn check_pairs() {
    let pairs = STEPS.iter().flat_map(|a| STEPS.iter().map(move |b| (a, b)));
    for (a, b) in pairs {
        check_pair(a, b);
    }
}

fn check_pair(a: &str, b: &str) {
    for join in JOINS {
        check_pushes(&format!("{a}{join}{b}{join}git push"));
    }
}

fn check_triples() {
    let len = STEPS.len();
    for (i, a) in STEPS.iter().enumerate() {
        let b = STEPS[(i + 1) % len];
        let c = STEPS[(i + 2) % len];
        let join = JOINS[i % JOINS.len()];
        check_pushes(&format!("{a}{join}{b}{join}{c}{join}git push"));
    }
    check_pushes("source env.sh\ngit add -A\ngit commit -am x\ngit push");
}

fn check_pushes(line: &str) {
    assert_eq!(push_decision(line), None, "{line}");
    let uncertain = ["source ", ". ./", "bash -c ", "sh -c ", "cd ../other"]
        .iter()
        .any(|step| line.contains(step));
    for switched in [
        format!("git switch -c feat/next && {line}"),
        format!("git switch main && git switch -c feat/next\n{line}"),
    ] {
        assert_eq!(
            push_decision(&switched).as_deref(),
            uncertain.then_some(reasons::PUSH),
            "{switched}"
        );
    }
    for protected in [
        format!("git switch main && {line}"),
        format!("{line} origin main"),
    ] {
        assert_eq!(
            push_decision(&protected).as_deref(),
            Some(reasons::PUSH),
            "{protected}"
        );
    }
}

fn push_decision(line: &str) -> Option<String> {
    denial(&FIXTURE, line, Path::new("/fixture/isolated"))
}
