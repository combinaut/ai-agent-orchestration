use super::*;
use crate::domain::remote::agents::pane_id;

#[test]
fn every_pane_gets_a_turn_and_keeps_its_session_between_turns() {
    check_turns(5);
    check_turns(12);
}
fn check_turns(count: usize) {
    let mut cache = Presence::default();
    let now = Instant::now();
    for tick in 0..10 {
        let mut rows: Vec<_> = (1..=count).map(|i| agent(&i.to_string())).collect();
        let mut calls = Vec::new();
        cache.resolve(
            &mut rows,
            Path::new("/root"),
            now + Duration::from_secs(tick * 4),
            |p| {
                calls.push(p.to_owned());
                Some(process(p, p.parse().unwrap()))
            },
            |pid| Some(lock(pid, A)),
        );
        assert!(calls.len() <= 4);
        if tick >= 2 {
            assert!(
                rows.iter().all(|r| !missing_session(r)),
                "{count} panes at {tick}"
            );
        }
    }
}

#[test]
fn requested_panes_lead_without_starving_the_rest() {
    let mut cache = Presence::default();
    let mut seen = std::collections::HashSet::new();
    for _ in 0..12 {
        let mut rows: Vec<_> = (1..=12).map(|i| agent(&i.to_string())).collect();
        let priority = rows[8..].iter().map(pane_id).collect();
        let mut calls = Vec::new();
        cache.poll(
            &mut rows,
            &priority,
            Instant::now(),
            |p| {
                calls.push(p.parse::<u32>().unwrap());
                Some(process(p, 1))
            },
            |_| Err(()),
        );
        assert!(calls[0] >= 9);
        assert_eq!(calls.len(), 4);
        seen.extend(calls);
    }
    assert_eq!(seen.len(), 12);
}

#[test]
fn failed_refresh_keeps_verified_pid_and_retries_next_poll() {
    let mut cache = Presence::default();
    let now = Instant::now();
    for (second, files, expected) in [
        (0, Some(lock(1, A)), Some(A)),
        (4, None, Some(A)),
        (5, Some(lock(1, B)), Some(B)),
        (9, Some(vec![]), None),
        (10, Some(lock(1, A)), None),
        (13, Some(lock(1, A)), Some(A)),
        (17, None, Some(A)),
        (18, None, None),
        (19, Some(lock(1, B)), Some(B)),
    ] {
        let mut rows = [agent("one")];
        cache.resolve(
            &mut rows,
            Path::new("/root"),
            now + Duration::from_secs(second),
            |p| Some(process(p, 1)),
            |_| files.clone(),
        );
        assert_eq!(rows[0]["agent_session"]["value"].as_str(), expected);
    }
}

#[test]
fn command_time_is_charged_to_one_poll() {
    let start = Instant::now();
    let end = start + BUDGET;
    for (elapsed, left) in [
        (0, Some(250)),
        (250, Some(250)),
        (500, Some(100)),
        (601, None),
    ] {
        let mut given = None;
        let now = start + Duration::from_millis(elapsed);
        let result = lsof(1, Path::new("/root"), end, now, |_, limit| {
            given = Some(limit);
            Ok(lock(1, A))
        });
        assert_eq!(given, left.map(Duration::from_millis));
        assert_eq!(result.is_ok(), left.is_some());
    }
}

#[test]
fn proc_requires_readable_descriptors_and_agy_command() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let end = Instant::now() + BUDGET;
    let read = || proc_session(path, Path::new("/root"), end);
    assert_eq!(read(), None);
    std::fs::write(path.join("comm"), "agy\n").unwrap();
    assert_eq!(read(), None);
    std::fs::create_dir(path.join("fd")).unwrap();
    let link = |id, fd: &str| {
        std::os::unix::fs::symlink(
            format!("/root/presence/{id}.lock"),
            path.join("fd").join(fd),
        )
        .unwrap();
    };
    link(A, "3");
    std::fs::write(path.join("comm"), "other\n").unwrap();
    assert_eq!(read(), None);
    std::fs::write(path.join("comm"), "agy\n").unwrap();
    assert_eq!(read(), Some(A.to_owned()));
    link(B, "4");
    assert_eq!(read(), None);
}

#[test]
fn collector_publishes_the_verified_session_to_the_hub() {
    use crate::external::remote::{
        agents::{
            Collector,
            tests::{fake_herdr, temp_paths},
        },
        chat::Hub,
        todo::PaneChecks,
    };
    let home = tempfile::tempdir().unwrap();
    let paths = temp_paths(home.path());
    let mut row = agent("one");
    row["workspace_id"] = json!("w");
    let snap = json!({"workspaces":[{"workspace_id":"w","label":"desk"}],"panes":[],
        "agents":[row],"process":{"process_info":process("one",1)}});
    let (sock, handle) = fake_herdr(home.path(), snap, None, 3);
    let mut cache = Presence::default();
    cache.resolve(
        &mut [row.clone()],
        Path::new("/root"),
        Instant::now(),
        |p| Some(process(p, 1)),
        |pid| Some(lock(pid, A)),
    );
    let hub = Hub::default();
    let mut collector = Collector::new(&paths, sock);
    collector.chat = Some((&hub, &mut cache));
    collector
        .collect_with_raw(1, &mut PaneChecks::default())
        .unwrap();
    assert_eq!(hub.session_for(&pane_id(&row)).as_deref(), Some(A));
    handle.join().unwrap();
}
