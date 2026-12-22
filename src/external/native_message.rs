use serde::Serialize;
use serde_json::json;
use std::io::{self, Write};

pub(super) fn write(mut stream: impl Write, token: impl Serialize, text: &str) -> io::Result<()> {
    writeln!(stream, "{}", json!({"type":"auth","token":token}))?;
    writeln!(
        stream,
        "{}",
        json!({"type":"user","message":{"role":"user","content":text}})
    )
}
