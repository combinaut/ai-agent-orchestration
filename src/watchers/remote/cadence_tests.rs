use super::fixture::live;
use super::*;
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

fn counting_hub() -> (AgentsHub, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let fast = Arc::new(AtomicUsize::new(0));
    let medium = Arc::new(AtomicUsize::new(0));
    let (f, m) = (fast.clone(), medium.clone());
    let multi: MultiSource = Box::new(move |now, include_medium| {
        f.fetch_add(1, Ordering::SeqCst);
        if include_medium {
            m.fetch_add(1, Ordering::SeqCst);
        }
        Collected {
            agents: Ok(live(now)),
            todo: Ok(crate::domain::remote::todo::empty(now)),
            prs: include_medium.then(|| Ok(crate::domain::remote::prs::empty(now))),
            machine: include_medium.then(|| Ok(crate::domain::remote::machine::empty(now))),
        }
    });
    let renderers = fixture::blank_renderers();
    let hub = AgentsHub::start_all(
        multi,
        renderers,
        Duration::from_millis(20),
        Arc::new(|| 1000),
    );
    (hub, fast, medium)
}

#[test]
fn medium_tier_runs_less_often_than_fast_tier_and_stays_idle_without_streams() {
    let (hub, fast, medium) = counting_hub();
    assert!(hub.wait_idle(Duration::from_secs(2)));
    assert_eq!(
        (fast.load(Ordering::SeqCst), medium.load(Ordering::SeqCst)),
        (0, 0)
    );
    let _lease = hub.subscribe(DeviceId::from_random([1; 16])).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while fast.load(Ordering::SeqCst) < 5 && Instant::now() < deadline {
        thread::yield_now();
    }
    let (f_count, m_count) = (fast.load(Ordering::SeqCst), medium.load(Ordering::SeqCst));
    assert!(f_count >= 4, "fast={f_count}");
    assert!(
        m_count >= 1 && m_count < f_count,
        "fast={f_count} medium={m_count}"
    );
    hub.stop();
}
