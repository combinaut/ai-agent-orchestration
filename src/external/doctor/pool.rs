use super::{Check, Context, PROVIDERS, Probes, checked, enabled, local};
use crate::domain::agents::providers::wizard::TOOLS;
use crate::external::setup::child::PROBE_LIMIT;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::sync_channel,
    },
    thread,
};

pub(super) fn missing(command: &str) -> super::Finding {
    let Some(tool) = TOOLS.iter().find(|p| p.commands.contains(&command)) else {
        return super::Finding::bad(format!(
            "{command} is absent from PATH. Check its installation."
        ));
    };
    super::Finding::bad(format!(
        "{} is not installed. Run `{}`.",
        tool.name,
        tool.install()
    ))
}

enum Task {
    Local(usize),
    Kit,
    Models(&'static str),
    Missing(&'static crate::domain::agents::providers::wizard::Tool),
    Version(&'static str),
}
impl Task {
    fn run(&self, ctx: &Context) -> Vec<Check> {
        let check = match *self {
            Self::Kit => return kit(ctx),
            Self::Local(i) => {
                let (name, hint, check) = local::CHECKS[i];
                checked(name, hint, check(ctx))
            }
            Self::Missing(tool) => checked(
                tool.name,
                "",
                Ok(super::Finding::bad(format!(
                    "Not installed. Run `{}` or disable it in `orch setup`.",
                    tool.install()
                ))),
            ),
            Self::Models(family) => checked(
                &format!("{family} models"),
                &format!("Refresh the {family} CLI model list."),
                ctx.catalog(family),
            ),
            Self::Version(tool) => checked(
                &format!("{tool} version"),
                &format!("Verify the {tool} installation, updater and release source."),
                ctx.version(tool),
            ),
        };
        vec![check]
    }
}

fn kit(ctx: &Context) -> Vec<Check> {
    let mut checks = ctx.kit_checks();
    if which::which("gh").is_ok() {
        checks.push(checked("GitHub sign-in", "Check gh.", ctx.github()));
    }
    let planned = ctx.clone.is_dir() && !checks.iter().any(|c| c.name == "Kit files");
    let result = ctx.codex_rules(planned);
    if result.is_err()
        && checks
            .iter()
            .any(|check| check.name == "Kit files" && check.result.message.contains("AGENTS.md"))
    {
        return checks;
    }
    let codex = checked(
        "Codex rules",
        "Run orch setup and read its Codex lines.",
        result,
    );
    if !codex.result.ok || !checks.iter().any(|c| c.name == "Codex AGENTS.md") {
        checks.push(codex);
    }
    checks
}

pub(crate) fn inspect(
    probes: Probes,
    advisor: bool,
    mut publish: impl FnMut(usize, Check) -> bool,
) {
    let mut ctx = Context::new(probes);
    if advisor {
        ctx.deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    }
    let tasks = tasks(&ctx, advisor);
    stream(
        tasks.len(),
        |i| tasks[i].run(&ctx),
        |i, checks| {
            checks
                .into_iter()
                .enumerate()
                .all(|(offset, check)| publish(i + offset, check))
        },
        &ctx.probes,
    );
}

fn tasks(ctx: &Context, advisor: bool) -> Vec<Task> {
    let mut tasks = vec![];
    if !advisor {
        tasks.extend((0..local::CHECKS.len()).map(Task::Local));
    }
    tasks.extend(
        PROVIDERS
            .iter()
            .filter(|p| enabled(&ctx.values, p))
            .filter_map(|p| {
                let tool = TOOLS.iter().find(|t| t.id == *p)?;
                if tool.detected(|name| which::which(name).is_ok()) {
                    return Some(Task::Models(p));
                }
                if matches!(*p, "claude" | "codex" | "gemini") {
                    return None;
                }
                Some(Task::Missing(tool))
            }),
    );
    tasks.extend(["claude", "codex", "agy", "herdr"].map(Task::Version));
    if !advisor {
        tasks.push(Task::Kit);
    }
    tasks
}

fn stream<T: Send>(
    count: usize,
    run: impl Fn(usize) -> T + Sync,
    mut publish: impl FnMut(usize, T) -> bool,
    probes: &Probes,
) {
    let next = AtomicUsize::new(0);
    let (send, recv) = sync_channel(PROBE_LIMIT);
    thread::scope(|scope| {
        for _ in 0..count.min(PROBE_LIMIT) {
            let tx = send.clone();
            let (index, check) = (&next, &run);
            scope.spawn(move || worker(count, index, check, &tx));
        }
        drop(send);
        if !recv.into_iter().all(|(i, c)| publish(i, c)) {
            probes.close();
        }
    });
}
fn worker<T: Send>(
    count: usize,
    index: &AtomicUsize,
    check: &impl Fn(usize) -> T,
    tx: &std::sync::mpsc::SyncSender<(usize, T)>,
) {
    loop {
        let i = index.fetch_add(1, Ordering::Relaxed);
        if i >= count || tx.send((i, check(i))).is_err() {
            return;
        }
    }
}
#[test]
fn bounded_workers() {
    let threads = std::sync::Mutex::new(std::collections::HashSet::new());
    let barrier = std::sync::Barrier::new(PROBE_LIMIT);
    let mut received = vec![];
    stream(
        2 * PROBE_LIMIT,
        |i| {
            threads.lock().unwrap().insert(thread::current().id());
            if i < PROBE_LIMIT {
                barrier.wait();
            }
            checked("test", "", Ok(super::Finding::good("ok")))
        },
        |i, _| {
            received.push(i);
            true
        },
        &Probes::default(),
    );
    received.sort_unstable();
    assert_eq!(received, (0..2 * PROBE_LIMIT).collect::<Vec<_>>());
    assert_eq!(threads.into_inner().unwrap().len(), PROBE_LIMIT);
}

pub(crate) fn kit_checks() -> Vec<Check> {
    Context::new(Probes::default()).kit_checks()
}
