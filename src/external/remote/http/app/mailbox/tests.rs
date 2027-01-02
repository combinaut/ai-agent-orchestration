use super::*;

#[test]
fn mailbox_refresh_and_absence_clocks() {
    let mut inbox = Mailbox::default();
    let start = Instant::now();
    for seconds in 0..=120 {
        let now = start + Duration::from_secs(seconds);
        assert_eq!(inbox.refresh(now), seconds % 5 == 0);
        assert_eq!(inbox.ended(1, now), seconds >= 60);
    }
}

#[test]
fn mailbox_first_wake_and_retry_states() {
    use crate::domain::remote::chat::Runtime;
    use crate::external::remote::{folder::Folder, log::MAX_PAGES};
    let home = tempfile::tempdir().unwrap();
    let log = Log::new(Folder::open(home.path().join("remote")).unwrap(), MAX_PAGES);
    let visit = |state, session: &str, wakes, now| {
        let agent = Binding {
            agent: "agent".into(),
            role: 1,
            generation: 1,
            session: session.into(),
            runtime: Runtime::Codex,
            state,
        };
        let row = waiting(wakes);
        Mailbox::default()
            .visit(&log, Some(agent), &row, now)
            .is_some()
    };
    for state in [AgentState::Idle, AgentState::Done] {
        assert!(!visit(state, "one", 1, 30));
        assert!(visit(state, "one", 1, 31));
        assert!(visit(state, "two", 1, 2));
    }
    for state in [AgentState::Working, AgentState::Waiting] {
        assert_eq!(visit(state, "one", 0, 1), state == AgentState::Working);
        assert!(!visit(state, "one", 1, 31));
        assert!(!visit(state, "two", 1, 2));
    }
}

fn waiting(wakes: u8) -> Waiting {
    Waiting {
        id: "message".into(),
        role: 1,
        session: Some("one".into()),
        wakes,
        round: 1,
        woken: 1,
    }
}

#[test]
fn mailbox_wakes_two_messages_once_in_order_during_one_turn() {
    use crate::domain::remote::{DeviceId, message::ChatSend};
    use crate::external::remote::{folder::Folder, log::MAX_PAGES};
    let home = tempfile::tempdir().unwrap();
    let log = Log::new(Folder::open(home.path().join("remote")).unwrap(), MAX_PAGES);
    let device = DeviceId::from_random([1; 16]);
    let ids = [2, 1].map(|n| format!("01234567-1234-4123-8123-{n:012}"));
    for id in &ids {
        let body = ChatSend {
            lease: String::new(),
            epoch: 1,
            id: id.clone(),
            text: id.clone(),
            again: false,
            files: Vec::new(),
        };
        log.send(device, &body, 1, || Ok(1)).unwrap();
    }
    let mut wakes = Vec::new();
    for now in [1, 2, 400] {
        if let Some(row) = next_working(&log, now) {
            assert!(log.claim(&row, "one", now).unwrap());
            log.woken(&row, now).unwrap();
            wakes.push(row.id);
        }
    }
    assert_eq!(wakes, ids);
    for id in ids {
        assert_eq!(log.take(&id, Some("one"), 401).unwrap(), Some(id.clone()));
        assert_eq!(log.take(&id, Some("one"), 402).unwrap(), None);
    }
}

fn next_working(log: &Log, now: i64) -> Option<Waiting> {
    log.waiting(now).unwrap().into_iter().find(|row| {
        let agent = Binding {
            agent: "agent".into(),
            role: 1,
            generation: 1,
            session: "one".into(),
            runtime: crate::domain::remote::chat::Runtime::Claude,
            state: AgentState::Working,
        };
        Mailbox::default()
            .visit(log, Some(agent), row, now)
            .is_some()
    })
}

#[test]
fn signout_cleanup_periodic_mailbox_sweep_removes_orphans() {
    use crate::external::remote::{folder::Folder, log::MAX_PAGES};
    let home = tempfile::tempdir().unwrap();
    let log = Log::new(Folder::open(home.path().join("remote")).unwrap(), MAX_PAGES);
    let path = log
        .directory()
        .unwrap()
        .join("aa887766-1111-4000-8000-111111111111.part");
    std::fs::write(&path, b"partial").unwrap();
    Mailbox::default().sweep(&log, clock::seconds());
    assert!(!path.exists());
}
