use super::*;
use crate::domain::remote::agents::{AgentsSnapshot, SourceStatus};
use std::{
    sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    thread,
};

fn live(now_utc: u64) -> AgentsSnapshot {
    AgentsSnapshot {
        rev: 0,
        captured_utc: now_utc,
        status: SourceStatus::Live,
        coordinator: None,
        groups: Vec::new(),
        others: Vec::new(),
        omitted: 0,
        order_degraded: false,
    }
}

fn device(seed: u8) -> DeviceId {
    DeviceId::from_random([seed; 16])
}

#[test]
fn enforces_one_stream_per_device_and_eight_total() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let source: Source = Arc::new(move |t| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(live(t))
    });
    let render: Render = Arc::new(|s| format!("r{}", s.rev));
    let hub = AgentsHub::start(source, render, POLL_INTERVAL, Arc::new(|| 1000));
    assert!(hub.wait_idle(Duration::from_secs(2)));
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    let first = hub.subscribe(device(1)).unwrap();
    assert!(hub.subscribe(device(1)).is_none());

    let mut leases = vec![first];
    for seed in 2..=u8::try_from(MAX_STREAMS).unwrap() {
        leases.push(hub.subscribe(device(seed)).unwrap());
    }
    for seed in 9..=16u8 {
        assert!(hub.subscribe(device(seed)).is_none(), "device {seed}");
    }
    drop(leases.pop());
    assert!(hub.subscribe(device(9)).is_some());
    hub.stop();
}

fn fake_source(calls: Arc<AtomicUsize>, fail: Arc<AtomicBool>) -> Source {
    Arc::new(move |t| {
        calls.fetch_add(1, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(40));
        if fail.load(Ordering::SeqCst) {
            Err("down".into())
        } else {
            Ok(live(t))
        }
    })
}

async fn next_stale(updates: &mut watch::Receiver<Arc<Published>>, expected_ok: u64) -> bool {
    loop {
        updates.changed().await.unwrap();
        let status = &updates.borrow().snapshot.status;
        if *status
            == (SourceStatus::Stale {
                last_ok_utc: expected_ok,
            })
        {
            return true;
        }
    }
}

fn assert_paired_notifications(hub: &AgentsHub, lease: &mut StreamLease) {
    hub.set_paired(vec![device(1)]);
    assert!(lease.lockout.has_changed().unwrap());
    let _ = lease.lockout.borrow_and_update();
    hub.set_paired(vec![device(1)]);
    assert!(!lease.lockout.has_changed().unwrap());
    hub.on_lockout();
    assert!(lease.lockout.has_changed().unwrap());
}

#[test]
fn coalesces_concurrent_cold_reads_and_tracks_stale_transitions() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let calls = Arc::new(AtomicUsize::new(0));
        let fail = Arc::new(AtomicBool::new(false));
        let clock = Arc::new(AtomicU64::new(1000));
        let source = fake_source(calls.clone(), fail.clone());
        let clk = clock.clone();
        let hub = AgentsHub::start(
            source,
            Arc::new(|s| format!("frag-{}", s.rev)),
            Duration::from_millis(30),
            Arc::new(move || clk.load(Ordering::SeqCst)),
        );
        let (a, b, c_res) = tokio::join!(hub.latest(), hub.latest(), hub.latest());
        assert_eq!(a.snapshot.status, SourceStatus::Live);
        assert_eq!(
            (a.snapshot.rev, b.snapshot.rev),
            (b.snapshot.rev, c_res.snapshot.rev)
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let mut lease = hub.subscribe(device(1)).unwrap();
        fail.store(true, Ordering::SeqCst);
        clock.store(1020, Ordering::SeqCst);
        let found =
            tokio::time::timeout(Duration::from_secs(2), next_stale(&mut lease.updates, 1000))
                .await;
        assert_eq!(found, Ok(true));
        assert_paired_notifications(&hub, &mut lease);
        hub.stop();
    });
}

fn second_call_gated() -> (
    Source,
    std::sync::mpsc::Receiver<()>,
    std::sync::mpsc::Sender<()>,
) {
    let calls = AtomicUsize::new(0);
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release_rx = Mutex::new(release_rx);
    let source: Source = Arc::new(move |_| {
        if calls.fetch_add(1, Ordering::SeqCst) == 1 {
            let _ = entered_tx.send(());
            let _ = release_rx.lock().unwrap().recv();
        }
        Ok(live(1000))
    });
    (source, entered_rx, release_tx)
}

#[test]
fn latest_wakes_promptly_when_in_flight_poll_is_unchanged() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let (source, entered_rx, release_tx) = second_call_gated();
        let hub = AgentsHub::start(
            source,
            Arc::new(|s| format!("frag-{}", s.rev)),
            Duration::from_millis(30),
            Arc::new(|| 1000),
        );
        let mut lease = hub.subscribe(device(1)).unwrap();
        let first = tokio::time::timeout(
            Duration::from_secs(2),
            lease.updates.wait_for(|p| p.snapshot.rev > 0),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(first.snapshot.rev, 1);
        drop(first);
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let started = Instant::now();
        let waiter_hub = hub.clone();
        let waiter = tokio::spawn(async move { waiter_hub.latest().await });
        tokio::task::yield_now().await;
        release_tx.send(()).unwrap();
        let published = waiter.await.unwrap();
        assert_eq!(published.snapshot.rev, 1);
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(!lease.updates.has_changed().unwrap());
        hub.stop();
    });
}
