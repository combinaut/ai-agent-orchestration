use super::*;
use crate::external::remote::login;
use std::path::PathBuf;
use tower_sessions::Session;

const DAY: u64 = 86400;

fn device(seed: u8) -> DeviceId {
    DeviceId::from_random([seed; 16])
}

fn stay(name: &str) -> Stay {
    let values = [("ORCH_REMOTE_STAY_SIGNED_IN", name.into())];
    Stay::of(&values.into()).unwrap()
}

fn later(calendar: i64, machine: u64) -> Stamp {
    let now = Stamp::now();
    Stamp {
        calendar: now.calendar.checked_add_signed(calendar).unwrap(),
        machine: now.machine + machine,
    }
}

struct Mac {
    home: tempfile::TempDir,
    folder: Folder,
}

impl Mac {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path().join("remote")).unwrap();
        Self { home, folder }
    }

    fn file(&self) -> PathBuf {
        self.home.path().join("remote/sessions.json")
    }

    fn start(&self) -> Store {
        self.start_at(later(0, 0), "30 days")
    }

    fn start_at(&self, now: Stamp, setting: &str) -> Store {
        let paired = [device(1), device(2)];
        Store::open_at(self.folder.clone(), stay(setting), &paired, now)
    }

    /// Signs phone 1 in on a server that ends afterwards.
    fn signed_in(&self) -> Id {
        let store = self.start();
        let id = sign_in(&store, 1);
        store.close();
        id
    }
}

fn run<T>(work: impl Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread().build();
    runtime.unwrap().block_on(work)
}

fn sign_in(store: &Store, seed: u8) -> Id {
    run(async {
        let session = Session::new(None, Arc::new(store.clone()), None);
        login::open(&session).await.unwrap();
        let stay = store.sessions().unwrap().stay();
        login::sign_in(&session, device(seed), stay).await.unwrap();
        session.id().unwrap()
    })
}

fn left(store: &Store, id: Id) -> Option<u64> {
    let left = store.sessions().unwrap().remaining(id, clock::now());
    left.map(|left| left.as_secs())
}

#[test]
fn a_restart_keeps_the_phone_signed_in_with_a_new_token() {
    let mac = Mac::new();
    let store = mac.start();
    let id = sign_in(&store, 1);
    store.close();
    let look = |store: Store| {
        let session = Session::new(Some(id), Arc::new(store), None);
        run(async { (login::device(&session).await, login::csrf(&session).await) })
    };
    let (before, after) = (look(store), look(mac.start()));
    assert_eq!(after.0, Ok(device(1)));
    assert_ne!(after.1.unwrap(), before.1.unwrap());
}

#[test]
fn time_without_a_server_counts() {
    let mac = Mac::new();
    let id = mac.signed_in();
    let day = i64::try_from(DAY).unwrap();
    let store = mac.start_at(later(29 * day, 60), "30 days");
    assert!(left(&store, id).is_some_and(|left| left <= DAY));
    store.close();
    assert_eq!(left(&mac.start_at(later(day, 60), "30 days"), id), None);
    assert_eq!(left(&mac.start(), id), None);
}

#[test]
fn a_moved_calendar_never_gives_time() {
    for (calendar, machine, most) in [
        (-1, 60, None),
        (-400 * 86400, 60, None),
        (10, 10 * DAY, Some(20 * DAY)),
        (0, 31 * DAY, None),
    ] {
        let mac = Mac::new();
        let id = mac.signed_in();
        let left = left(&mac.start_at(later(calendar, machine), "30 days"), id);
        assert_eq!(left.is_some(), most.is_some(), "{calendar} {machine}");
        assert!(left <= most, "{left:?}");
        assert!(most.is_some() || mac.start().sessions().unwrap().signed_in() == 0);
    }
}

#[test]
fn a_shorter_setting_counts_for_kept_sessions() {
    let mac = Mac::new();
    let id = mac.signed_in();
    let store = mac.start_at(later(3000, 3000), "1 hour");
    assert!(left(&store, id).is_some_and(|left| left <= 600));
    store.close();
    assert_eq!(left(&mac.start_at(later(700, 700), "30 days"), id), None);
}

#[test]
fn a_device_that_was_locked_out_without_a_server_stays_out() {
    let mac = Mac::new();
    let id = mac.signed_in();
    let start = |seed| Store::open(mac.folder.clone(), stay("30 days"), &[device(seed)]);
    assert_eq!(left(&start(2), id), None);
    assert_eq!(left(&start(1), id), None);
}

mod file;
