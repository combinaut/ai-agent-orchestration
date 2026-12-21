use super::{file, modified, root};
use crate::domain::reviews::{Candidate, Error, Result, Source};
use prost::Message;
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

fn conversation_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

pub(super) fn database(id: &str) -> Option<Candidate> {
    if !conversation_id(id) {
        return None;
    }
    let path = root(
        "AGY_CONVERSATIONS_DIR",
        ".gemini/antigravity-cli/conversations",
    )?
    .join(format!("{id}.db"));
    if path.is_symlink() {
        return Some(Candidate {
            source: Source::Conversation,
            modified: modified(&path.symlink_metadata().ok()?)?,
            text: Err(Error::LinkedDatabase(path.display().to_string())),
        });
    }
    file(&path, Source::Conversation)
}

#[derive(Message)]
struct Step {
    #[prost(uint32, tag = "1")]
    kind: u32,
    #[prost(message, repeated, tag = "19")]
    user: Vec<User>,
    #[prost(message, repeated, tag = "114")]
    system: Vec<System>,
}
#[derive(Message)]
struct User {
    #[prost(string, tag = "2")]
    text: String,
}
#[derive(Message)]
struct System {
    #[prost(string, tag = "1")]
    text: String,
}

pub(super) fn conversation(path: &Path) -> Result<String> {
    let problem = |e: rusqlite::Error| Error::Database(e.to_string());
    let db =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(problem)?;
    first_brief(&db)
}

fn first_brief(db: &Connection) -> Result<String> {
    let problem = |e: rusqlite::Error| Error::Database(e.to_string());
    let mut query = db
        .prepare("SELECT idx, step_payload FROM steps ORDER BY idx")
        .map_err(problem)?;
    let mut rows = query.query([]).map_err(problem)?;
    let mut first = None;
    while let Some(row) = rows.next().map_err(problem)? {
        let index: i64 = row.get(0).map_err(problem)?;
        let bytes = row
            .get_ref(1)
            .map_err(problem)?
            .as_blob()
            .map_err(|_| Error::Blob)?;
        let step = Step::decode(bytes).map_err(|_| Error::Step)?;
        if step.user.len() > 1 || (index == 0 && !step.system.is_empty() && !step.user.is_empty()) {
            return Err(Error::Ambiguous);
        }
        if index == 0 && !step.system.is_empty() && step.kind != 101 {
            return Err(Error::SystemKind(step.kind));
        }
        if let Some(user) = step.user.into_iter().next() {
            first.get_or_insert(user.text);
        } else if index == 0
            && let Some(system) = step.system.into_iter().next()
        {
            first.get_or_insert(system.text);
        }
    }
    first.ok_or(Error::MissingBrief)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_user_or_initial_system_step() {
        let db = Connection::open_in_memory().unwrap();
        db.execute(
            "CREATE TABLE steps(idx INTEGER PRIMARY KEY,step_payload BLOB)",
            [],
        )
        .unwrap();
        let user = |text: &str| {
            Step {
                user: vec![User { text: text.into() }],
                ..Step::default()
            }
            .encode_to_vec()
        };
        let system = Step {
            kind: 101,
            system: vec![System {
                text: "system".into(),
            }],
            ..Step::default()
        }
        .encode_to_vec();
        db.execute("INSERT INTO steps VALUES(0,?1)", [&system])
            .unwrap();
        assert_eq!(first_brief(&db).unwrap(), "system");
        db.execute("UPDATE steps SET step_payload=?1", [user("first")])
            .unwrap();
        db.execute("INSERT INTO steps VALUES(1,?1)", [user("later")])
            .unwrap();
        assert_eq!(first_brief(&db).unwrap(), "first");
    }

    #[test]
    fn database_names_require_hyphenated_hex_ids() {
        assert!(conversation_id("ABCDEFAB-1234-abcd-abcd-123456789012"));
        for id in [
            "simple",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "zzzzzzzz-zzzz-zzzz-zzzz-zzzzzzzzzzzz",
        ] {
            assert!(!conversation_id(id));
        }
    }
}
