use crate::domain::pr_tabs::Result;
use serde_json::Value;
use std::{
    fmt::Write as _,
    io::{self, Read, Write},
};

const REQUEST_BYTES: u32 = 64 * 1024;
const REPLY_BYTES: usize = 1024 * 1024;

pub(super) fn read(stream: &mut impl Read) -> Result<Value> {
    let mut header = [0; 4];
    stream.read_exact(&mut header).map_err(|_| "no request")?;
    let size = u32::from_ne_bytes(header);
    if size > REQUEST_BYTES {
        return Err(format!(
            "request too large ({size} bytes, limit {REQUEST_BYTES})"
        ));
    }
    let mut body = vec![0; size as usize];
    stream
        .read_exact(&mut body)
        .map_err(|_| "truncated request")?;
    let value: Value = serde_json::from_slice(&body).map_err(|_| "request is not JSON")?;
    if !value.is_object() {
        return Err("request is not an object".into());
    }
    Ok(value)
}

fn ascii_json(value: &Value) -> String {
    let json = value.to_string();
    let mut ascii = String::with_capacity(json.len().min(REPLY_BYTES + 1));
    for ch in json.chars() {
        if ch.is_ascii() && ch != '\x7f' {
            ascii.push(ch);
        } else {
            escape(&mut ascii, ch);
        }
        if ascii.len() > REPLY_BYTES {
            break;
        }
    }
    ascii
}

fn escape(ascii: &mut String, ch: char) {
    for unit in ch.encode_utf16(&mut [0; 2]) {
        let _ = write!(ascii, "\\u{unit:04x}");
    }
}

pub(super) fn write(stream: &mut impl Write, reply: &Value) -> io::Result<()> {
    let text = ascii_json(reply);
    let body = if text.len() <= REPLY_BYTES {
        text.as_bytes()
    } else {
        br#"{"ok": false, "error": "reply too large"}"#
    };
    let size = u32::try_from(body.len()).map_err(io::Error::other)?;
    stream.write_all(&size.to_ne_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reply_limit_counts_utf16_json_escape_bytes() {
        const SURROGATE_PAIR_ESCAPE_BYTES: usize = 12;
        let mut output = Vec::new();
        write(
            &mut output,
            &json!({"title": "🌍".repeat(REPLY_BYTES / SURROGATE_PAIR_ESCAPE_BYTES)}),
        )
        .unwrap();
        assert_eq!(
            &output[4..],
            br#"{"ok": false, "error": "reply too large"}"#
        );
        output.clear();
        write(&mut output, &json!({"title": "é🌍"})).unwrap();
        assert_eq!(&output[4..], br#"{"title":"\u00e9\ud83c\udf0d"}"#);
    }
}
