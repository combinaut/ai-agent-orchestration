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

#[test]
fn ordinary_steps_preserve_push_decisions() {
    assert_eq!(push_decision("git push"), None);
    let pairs = STEPS.iter().flat_map(|a| STEPS.iter().map(move |b| (a, b)));
    for (a, b) in pairs {
        check_pair_and_triples(a, b);
    }
}

fn check_pair_and_triples(a: &str, b: &str) {
    let joins = [" && ", "; ", "\n"];
    for join in joins {
        check_pushes(&format!("{a}{join}{b}{join}git push"));
    }
    for (c, join) in STEPS.iter().zip(joins.iter().cycle()) {
        check_pushes(&format!("{a}{join}{b}{join}{c}{join}git push"));
    }
}

fn check_pushes(line: &str) {
    let changes_repo = line.contains("cd ../other");
    assert_eq!(
        push_decision(line).as_deref(),
        changes_repo.then_some(reasons::PUSH),
        "{line}"
    );
    let opaque = ["source ", ". ./", "bash -c ", "sh -c "]
        .iter()
        .any(|step| line.contains(step));
    for switched in [
        format!("git switch -c feat/next && {line}"),
        format!("git switch main && git switch -c feat/next\n{line}"),
    ] {
        assert_eq!(
            push_decision(&switched).as_deref(),
            (opaque || changes_repo).then_some(reasons::PUSH),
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
