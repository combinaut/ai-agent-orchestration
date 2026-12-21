use serde_json::{Value, json};
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Pane {
    next: Option<Instant>,
}
impl Pane {
    pub(crate) fn gone(&mut self) -> bool {
        if self.next.is_some_and(|t| t > Instant::now()) {
            return false;
        }
        self.next = Some(Instant::now() + Duration::from_secs(3));
        let Some(id) = env::var_os("HERDR_PANE_ID").filter(|v| !v.is_empty()) else {
            return false;
        };
        let Some(path) = env::var_os("HERDR_SOCKET_PATH").filter(|v| !v.is_empty()) else {
            return false;
        };
        let Ok(socket) = UnixStream::connect(path) else {
            return false;
        };
        query(socket, &id.to_string_lossy()).is_some_and(|v| v["error"]["code"] == "pane_not_found")
    }
}

fn query(mut socket: UnixStream, id: &str) -> Option<Value> {
    let timeout = Some(Duration::from_secs(1));
    socket.set_read_timeout(timeout).ok()?;
    socket.set_write_timeout(timeout).ok()?;
    let message = json!({"id":"orch-popup","method":"pane.get","params":{"pane_id":id}});
    writeln!(socket, "{message}").ok()?;
    let mut bytes = vec![];
    BufReader::new(socket.take(1 << 20))
        .read_until(b'\n', &mut bytes)
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_one_pane_reply() {
        let (client, mut server) = UnixStream::pair().unwrap();
        writeln!(server, "{}", json!({"error":{"code":"pane_not_found"}})).unwrap();
        let reply = query(client, "w1:p1").unwrap();
        assert_eq!(reply["error"]["code"], "pane_not_found");
        let mut request = String::new();
        server.read_to_string(&mut request).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&request).unwrap()["params"]["pane_id"],
            "w1:p1"
        );
    }
}
