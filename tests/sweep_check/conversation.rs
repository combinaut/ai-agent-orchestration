use super::checkout::{Checkout, refuses, run};
use std::fs;

const UUID: &str = "11111111-1111-1111-1111-111111111111";

impl Checkout {
    fn database(&self) -> rusqlite::Connection {
        let db = rusqlite::Connection::open(self.dir.path().join(format!("{UUID}.db"))).unwrap();
        db.execute(
            "CREATE TABLE steps(idx INTEGER PRIMARY KEY,step_payload BLOB)",
            [],
        )
        .unwrap();
        db
    }
}

fn payload(brief: &str, system: bool) -> Vec<u8> {
    let n = u8::try_from(brief.len()).unwrap();
    let mut bytes = if system {
        vec![8, 101, 146, 7, n + 2, 10, n]
    } else {
        vec![154, 1, n + 2, 18, n]
    };
    bytes.extend(brief.as_bytes());
    bytes
}

#[test]
fn database_vetoes_claude() {
    let c = Checkout::new();
    c.record(&[UUID]);
    c.claude("projects/p", UUID);
    run(&mut c.check(), 0);
    let db = c.database();
    db.execute("INSERT INTO steps VALUES(0,NULL)", []).unwrap();
    refuses(&mut c.check(), "step payload is not a blob");
    db.execute(
        "UPDATE steps SET step_payload=?1",
        [payload(&c.brief(), false)],
    )
    .unwrap();
    drop(db);
    let path = c.dir.path().join(format!("{UUID}.db"));
    let outside = c.dir.path().join("outside.db");
    fs::rename(&path, &outside).unwrap();
    std::os::unix::fs::symlink(outside, path).unwrap();
    refuses(&mut c.check(), "database is a symbolic link");
}

#[test]
fn conversation_steps() {
    let c = Checkout::new();
    c.record(&[UUID]);
    let db = c.database();
    let user = payload(&c.brief(), false);
    let system = payload(&c.brief(), true);
    db.execute("INSERT INTO steps VALUES(1,?1)", [&system])
        .unwrap();
    refuses(&mut c.check(), "missing agy conversation brief");
    db.execute("UPDATE steps SET step_payload=?1", [&user])
        .unwrap();
    run(&mut c.check(), 0);
    let mut wrong = system.clone();
    wrong[1] = 100;
    db.execute("INSERT INTO steps VALUES(0,?1)", [wrong])
        .unwrap();
    refuses(&mut c.check(), "kind 100, expected 101");
    db.execute("DELETE FROM steps WHERE idx=1", []).unwrap();
    for extra in [payload("A", false), payload("A", true)] {
        db.execute(
            "UPDATE steps SET step_payload=?1",
            [[extra, user.clone()].concat()],
        )
        .unwrap();
        refuses(&mut c.check(), "ambiguous agy conversation step");
    }
    db.execute("UPDATE steps SET step_payload=NULL", [])
        .unwrap();
    refuses(&mut c.check(), "step payload is not a blob");
}

#[test]
fn conversation_requires_both_markers_and_session() {
    let c = Checkout::new();
    c.record(&[UUID]);
    let db = c.database();
    db.execute(
        "INSERT INTO steps VALUES(0,?1)",
        [payload(&c.brief(), true)],
    )
    .unwrap();
    run(&mut c.check(), 0);
    for (text, system) in [
        ("ordinary".to_owned(), true),
        ("ordinary".to_owned(), false),
        (c.brief().replace("worker", "another"), false),
        (
            format!(
                "{}\nnote: worker asked",
                c.brief().replace("worker", "worker0")
            ),
            false,
        ),
    ] {
        db.execute("UPDATE steps SET step_payload=?1", [payload(&text, system)])
            .unwrap();
        refuses(&mut c.check(), "missing validator marker");
    }
    drop(db);
    fs::write(c.dir.path().join(format!("{UUID}.db")), "not sqlite").unwrap();
    c.put(
        &super::BRAIN.replacen("/a/", &format!("/{UUID}/"), 1),
        &serde_json::json!({"type":"USER_INPUT","content":c.brief()}),
    );
    run(&mut c.check(), 0);
}
