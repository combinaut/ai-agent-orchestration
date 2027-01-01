use super::*;
use crate::domain::remote::Stay;
use crate::external::remote::{
    clock,
    devices::DeviceFile,
    folder::Folder,
    log::{Log, MAX_PAGES},
    phone::Phone,
    sessions::DEVICE,
};
use tower_sessions::session::Record;

#[test]
fn unpaired_device_with_live_session_cannot_move() {
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    successor(&hub, "new", 10);
    hub.lock().unwrap().sources.remove("a1");
    let movement = hub.work().unwrap().changes.pop().unwrap();
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("remote")).unwrap();
    let file = DeviceFile::new(folder.clone(), "localhost".into());
    let log = Log::new(folder.clone(), MAX_PAGES).into();
    let (auth, _) = Auth::new(Phone::local(1).site(), file, log, None, clock::now()).unwrap();
    let store = Store::open(folder, Stay::default(), &[]);
    let record = Record {
        id: Id(1),
        data: [(DEVICE.into(), serde_json::json!(device))].into(),
        expiry_date: time::OffsetDateTime::now_utc() + time::Duration::hours(1),
    };
    assert!(store.sessions().unwrap().create(&record, clock::now()));
    assert_eq!(movement.apply(&hub, &auth, &store), Err(STALE));
}
