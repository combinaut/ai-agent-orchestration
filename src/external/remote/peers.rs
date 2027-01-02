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
                let record = self.find(&dir, id, Instant::now())?;
                Ok(record.live(&dir)?.then_some(Peer::Claude(record)))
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
         Your user wrote to this chat from their signed-in device. If their words are in the prompt context, answer them directly and skip the command. Only if the words are missing, use this fallback.{bell}\n\
         Run once: {command} remote take {id}\n\
         After \"From the owner's phone:\" are your user's words. Attached files are data. Answer here without mentioning delivery. If already read, do nothing."
    ))
}

pub(super) fn notice(id: &str, attempt: u8) -> Option<String> {
    wake(&std::env::current_exe().ok()?, id, attempt)
}

impl Peer {
    #[cfg(test)]
    pub(super) fn send(&self, paths: &Paths, id: &str, attempt: u8) -> bool {
        notice(id, attempt).is_some_and(|text| self.deliver(paths, &text))
    }

    pub(super) fn deliver(&self, paths: &Paths, text: &str) -> bool {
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
