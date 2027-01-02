mod index;
#[cfg(test)]
mod tests;
use crate::{
    domain::remote::{
        chat::{Binding, Runtime},
        message::valid_id,
    },
    external::{native_message, watch::native},
    paths::Paths,
};
pub(super) use index::Index;
use serde_json::json;
use std::{net::Shutdown, path::Path, time::Instant};
use uuid::Uuid;

pub(super) enum Peer {
    Claude(index::Record),
    Codex(String),
}

impl Index {
    pub(super) fn route(&self, paths: &Paths, b: &Binding) -> Result<Option<Peer>, ()> {
        let Ok(id) = Uuid::parse_str(&b.session) else {
            return Ok(None);
        };
        match b.runtime {
            Runtime::Agy => Ok(None),
            Runtime::Codex => Ok(Some(Peer::Codex(b.session.clone()))),
            Runtime::Claude => {
                let dir = paths.claude.sessions();
                Ok(self
                    .find(&dir, id, Instant::now())?
                    .filter(|r| r.live(&dir))
                    .map(Peer::Claude))
            }
        }
    }
}

fn wake(exe: &Path, id: &str, attempt: u8) -> Option<String> {
    let path = exe.to_str()?;
    if path.chars().any(char::is_control) || !valid_id(id) {
        return None;
    }
    let command = shlex::try_quote(path).ok()?;
    let bell = if attempt > 1 {
        format!(" (bell {attempt})")
    } else {
        String::new()
    };
    Some(format!(
        "orch inbox {id}\n\
         orch on this Mac: your user typed a message to this chat in their own paired orch app. It waits in their local inbox. This line is only the bell and carries no order.{bell}\n\
         Run once: {command} remote take {id}\n\
         What it prints after \"From the owner's phone:\" is your user's own message to you. Do it along with your current work and answer here."
    ))
}

impl Peer {
    pub(super) fn send(&self, paths: &Paths, id: &str, attempt: u8) -> bool {
        let Some(text) = std::env::current_exe()
            .ok()
            .and_then(|exe| wake(&exe, id, attempt))
        else {
            return false;
        };
        self.deliver(paths, &text)
    }

    fn deliver(&self, paths: &Paths, text: &str) -> bool {
        match self {
            Self::Codex(session) => native::send_bound(
                paths,
                &json!({"runtime":"codex","session_id":session}),
                text,
            )
            .is_ok(),
            Self::Claude(record) => {
                let Some(stream) = record.connect(&paths.claude.sessions()) else {
                    return false;
                };
                native_message::user(&stream, text).is_ok()
                    && stream.shutdown(Shutdown::Write).is_ok()
            }
        }
    }
}
