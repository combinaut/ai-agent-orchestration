use super::{Connection, Home, ID};
use crate::DEVICES;
use std::os::unix::fs::DirBuilderExt;

#[test]
fn lock_out_cancels_waiting_text_across_processes_with_a_locked_log() {
    let home = Home::with_a_phone();
    let db = waiting_message(&home);
    db.execute_batch("BEGIN EXCLUSIVE").unwrap();
    assert_eq!(home.run(&["lock-out", "Phone 1"]).code, Some(0));
    drop(db);
    assert!(home.state("signed-out.json").is_file());
    let _server = home.start("Open http");
    assert_eq!(
        home.run(&["take", ID]).text.trim(),
        "No new message with this id."
    );
    assert!(!home.state("signed-out.json").exists());
}

#[test]
fn interrupted_lock_out_prevents_pickup_when_both_writes_fail() {
    const OTHER: &str = "bb887766-1111-4000-8000-111111111111";
    let home = Home::with_a_phone();
    let db = waiting_message(&home);
    let path = attach(&home, &db);
    db.execute(
        "INSERT INTO messages(id,device,role,text,state,wakes,made,changed)
         VALUES(?1,?2,7,'blue','waiting',0,unixepoch(),unixepoch())",
        (OTHER, ID),
    )
    .unwrap();
    std::fs::create_dir(home.state("signed-out.json.tmp")).unwrap();
    db.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let locked = home.run(&["lock-out", "Phone 1"]);
    assert_eq!(locked.code, Some(0), "{}", locked.text);
    assert!(locked.text.contains("pending"));
    let mut next: serde_json::Value = serde_json::from_str(DEVICES).unwrap();
    next["devices"][0]["id"] = ID.into();
    std::fs::write(home.state("devices.json"), next.to_string()).unwrap();
    assert_eq!(home.run(&["lock-out", "Phone 1"]).code, Some(1));
    drop(db);
    assert_eq!(
        home.run(&["take", ID]).text.trim(),
        "No new message with this id."
    );
    assert_eq!(
        home.run(&["take", OTHER]).text,
        "From the owner's phone:\nblue\n"
    );
    assert!(!path.exists());
    assert!(home.state("lock-out.json").exists());
}

fn waiting_message(home: &Home) -> Connection {
    assert_eq!(home.run(&["take", ID]).code, Some(1));
    let db = Connection::open(home.state("log.db")).unwrap();
    let phones: serde_json::Value = serde_json::from_str(DEVICES).unwrap();
    let device = phones["devices"][0]["id"].as_str().unwrap();
    db.execute(
        "INSERT INTO messages(id,device,role,text,state,wakes,made,changed)
         VALUES(?1,?2,7,'green','waiting',0,unixepoch(),unixepoch())",
        (ID, device),
    )
    .unwrap();
    db
}

fn attach(home: &Home, db: &Connection) -> std::path::PathBuf {
    let dir = home.state("uploads");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .unwrap();
    let path = dir.canonicalize().unwrap().join(format!("{ID}.pdf"));
    std::fs::write(&path, b"abc").unwrap();
    db.execute(
        "INSERT INTO uploads(device,draft,item,name,size,path,preview,ready,position)
         SELECT device,id,id,'note.pdf',3,?2,0,unixepoch(),0 FROM messages WHERE id=?1",
        (ID, path.to_str().unwrap()),
    )
    .unwrap();
    path
}
