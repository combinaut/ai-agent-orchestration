use super::shell::{End, Stage};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Job {
    #[default]
    Foreground,
    Background,
}

pub(super) fn mark(stages: &mut [Stage], inherited: Job) -> super::Denial {
    let mut groups = Vec::new();
    let mut job = inherited;
    for stage in stages.iter_mut().rev() {
        match stage.end {
            End::Background => job = Job::Background,
            End::Close => groups.push(job),
            End::Open => job = groups.pop().unwrap_or(inherited),
            End::List | End::Incomplete => job = groups.last().copied().unwrap_or(inherited),
            End::And | End::Or | End::Pipe | End::PipeBoth => {}
        }
        stage.job = job;
        if job == Job::Background && question(stage) {
            return Some(
                "Run orch-signal ask in the foreground without & so the worker receives the answer.".into(),
            );
        }
    }
    None
}

fn question(stage: &Stage) -> bool {
    let mut args = stage.args.iter().skip(1).map(String::as_str);
    match stage.name() {
        "orch-signal" => args.next() == Some("ask"),
        "orch" => args.next() == Some("signal") && args.next() == Some("ask"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::guard::tests::{FIXTURE, denial};
    use std::path::Path;

    #[test]
    fn questions_require_a_foreground_waiter() {
        let check = |cmd| denial(&FIXTURE, cmd, Path::new("/"));
        for cmd in [
            "orch-signal ask 'which?' &",
            "orch-signal ask why &>out &",
            "env /bin/orch-signal ask why >out 2>&1 & echo ok",
            "orch signal ask why | cat &",
            "orch-signal ask why && echo ok &",
            "(orch-signal ask why) &",
            "bash -c 'orch-signal ask why' &",
        ] {
            assert!(
                check(cmd).is_some_and(|s| s.contains("foreground")),
                "{cmd}"
            );
        }
        for cmd in [
            "orch-signal ask 'a & b' 2>&1",
            "orch-signal ask why &>out",
            "orch signal ask why &>>out",
            "orch signal ask why && echo ok",
            "orch-signal done &",
            "orch-signal ask why; echo ok &",
            "echo 'orch-signal ask why &'",
        ] {
            assert_eq!(check(cmd), None, "{cmd}");
        }
    }
}
