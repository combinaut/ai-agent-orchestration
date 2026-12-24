use super::*;
use std::sync::{Mutex, mpsc::sync_channel};

fn pool(signal: &AtomicUsize, limit: Duration) -> Pool<'_> {
    Pool {
        runtime: "test",
        model: "test",
        folder: Path::new("."),
        concurrency: 2,
        timeout: limit,
        deadline: Instant::now() + limit,
        retries: 0.into(),
        signal,
        failed: false.into(),
    }
}
#[test]
fn answers_share_one_byte_budget() {
    let budget = AtomicUsize::new(4);
    let answer = || Answer {
        id: String::new(),
        values: vec![],
    };
    assert!(reserve(answer(), &budget).is_ok());
    assert!(reserve(answer(), &budget).is_ok());
    assert!(reserve(answer(), &budget).is_err());
}

#[test]
fn free_slot_refills_before_slow_job_finishes() {
    let signal = AtomicUsize::new(0);
    let limit = Duration::from_secs(5);
    let pool = pool(&signal, limit);
    let jobs = ["slow", "fast", "next", "last"].map(|name| Job {
        name: name.into(),
        prompt: String::new(),
        ids: vec![],
    });
    let (tx, rx) = sync_channel(1);
    let rx = Mutex::new(rx);
    let active = AtomicUsize::new(0);
    let answers = pool
        .schedule(&jobs, |job| {
            assert!(active.fetch_add(1, Ordering::SeqCst) < 2);
            match job.name.as_str() {
                "slow" => rx.lock().unwrap().recv_timeout(limit).unwrap(),
                "next" => tx.send(()).unwrap(),
                _ => (),
            }
            active.fetch_sub(1, Ordering::SeqCst);
            Ok(Answer {
                id: job.name.clone(),
                values: vec![],
            })
        })
        .unwrap();
    assert!(
        answers
            .iter()
            .map(|a| &a.id)
            .eq(jobs.iter().map(|j| &j.name))
    );
}
#[test]
fn timeout_retries_once_and_stops_serial_queue() {
    let signal = AtomicUsize::new(0);
    let mut pool = pool(&signal, Duration::from_secs(5));
    pool.concurrency = 1;
    pool.retries = 2.into();
    let jobs = ["first", "next"].map(|name| Job {
        name: name.into(),
        prompt: String::new(),
        ids: vec![],
    });
    let calls = AtomicUsize::new(0);
    let result = pool.schedule(&jobs, |job| {
        pool.attempt(job, |_, job| {
            assert_eq!(job.name, "first");
            calls.fetch_add(1, Ordering::SeqCst);
            Err("timed out".into())
        })
    });
    assert_eq!(result.err().unwrap(), "first: timed out");
    assert_eq!(calls.into_inner(), 2);
    assert_eq!(pool.retries.into_inner(), 1);
}

#[test]
fn expired_pool_never_launches() {
    let signal = AtomicUsize::new(0);
    let pool = pool(&signal, Duration::ZERO);
    let job = Job {
        name: "test".into(),
        prompt: String::new(),
        ids: vec![],
    };
    let result = pool.attempt(&job, |_, _| panic!("started"));
    assert!(result.err().unwrap().contains("time limit"));
}
