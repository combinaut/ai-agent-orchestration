use super::{Check, Context, PROVIDERS, Probes, checked, enabled, local};
use crate::external::setup::child::PROBE_LIMIT;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::sync_channel,
    },
    thread,
};

enum Task {
    Local(usize),
    Models(&'static str),
    Version(&'static str),
}
impl Task {
    fn run(&self, ctx: &Context) -> Check {
        match *self {
            Self::Local(i) => {
                let (name, hint, check) = local::CHECKS[i];
                checked(name, hint, check(ctx))
            }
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
        }
    }
}

pub(crate) fn inspect(probes: Probes, advisor: bool, publish: impl FnMut(usize, Check) -> bool) {
    let mut ctx = Context::new(probes);
    if advisor {
        ctx.deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    }
    let mut tasks = vec![];
    if !advisor {
        tasks.extend((0..local::CHECKS.len()).map(Task::Local));
    }
    tasks.extend(
        PROVIDERS
            .iter()
            .filter(|p| enabled(&ctx.values, p))
            .map(|p| Task::Models(p)),
    );
    tasks.extend(["claude", "codex", "agy", "herdr"].map(Task::Version));
    stream(tasks.len(), |i| tasks[i].run(&ctx), publish, &ctx.probes);
}

fn stream(
    count: usize,
    run: impl Fn(usize) -> Check + Sync,
    mut publish: impl FnMut(usize, Check) -> bool,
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
fn worker(
    count: usize,
    index: &AtomicUsize,
    check: &impl Fn(usize) -> Check,
    tx: &std::sync::mpsc::SyncSender<(usize, Check)>,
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
