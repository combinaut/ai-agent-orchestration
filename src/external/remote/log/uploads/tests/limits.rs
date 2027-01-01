use super::super::super::Refusal;
use super::*;

#[test]
fn draft_count_and_byte_limits() {
    draft_limit(1, 4);
    draft_limit(512 * MIB, 2);
}
fn draft_limit(size: u64, cap: u8) {
    let (_home, log) = home();
    for n in 1..=2 * cap {
        let mut k = key(1);
        k.item = key(n).item;
        let result = log.start(k, Operation::Upload("a.pdf".into(), size));
        if n > cap {
            assert!(matches!(result, Err(LARGE)));
            continue;
        }
        let Start::Write(file) = result.unwrap() else {
            panic!()
        };
        file.create().unwrap().set_len(size).unwrap();
        file.close().unwrap();
        file.publish().unwrap();
    }
}

#[test]
fn claim_checks_selection_then_device_and_draft() {
    let (_home, log) = home();
    let mut other = key(2);
    other.item = key(1).item;
    ready(&log, other);
    let mut wrong = key(1);
    wrong.draft = key(2).item;
    ready(&log, wrong);
    let msg = message();
    let submit = |target| log.submit(key(1).device, &msg, clock::seconds(), || target);
    assert!(matches!(
        submit(Err(Code::CONFLICT)),
        Err(Refusal::Status(Code::CONFLICT))
    ));
    assert!(matches!(submit(Ok(9)),Err(Refusal::Missing(m)) if m.missing==msg.files));
    assert!(log.waiting(clock::seconds()).unwrap().is_empty());
}

#[test]
fn cancel_and_send_have_one_winner() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    let msg = message();
    let now = clock::seconds();
    std::thread::scope(|scope| {
        let cancel = scope.spawn(|| log.start(key(1), Operation::Cancel));
        let send = log.submit(key(1).device, &msg, now, || Ok(9));
        match cancel.join().unwrap() {
            Ok(Start::Cancelled) => assert!(matches!(send, Err(Refusal::Missing(_)))),
            Err(Code::CONFLICT) => assert!(send.is_ok()),
            _ => panic!(),
        }
        assert_eq!(path.exists(), send.is_ok());
    });
}

#[test]
fn failed_messages_release_files() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    let now = clock::seconds();
    log.send(key(1).device, &message(), now, || Ok(7)).unwrap();
    log.ended(&key(1).draft, now).unwrap();
    assert!(!path.exists());
}

#[test]
fn duplicate_metadata_must_match() {
    let (_home, log) = home();
    ready(&log, key(1));
    for (name, size) in [("a.pdf", 3), ("b.pdf", 3), ("a.pdf", 4)] {
        let result = log.start(key(1), Operation::Upload(name.into(), size));
        assert_eq!(
            matches!(result, Ok(Start::Ready(3))),
            name == "a.pdf" && size == 3
        );
    }
}
