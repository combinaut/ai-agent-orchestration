use serde_json::Value;
use std::fmt::Write;

pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

pub(crate) fn ascii_json(value: &Value, limit: usize) -> String {
    let json = value.to_string();
    let mut ascii = String::with_capacity(json.len().min(limit.saturating_add(1)));
    for ch in json.chars() {
        if ch.is_ascii() && ch != '\x7f' {
            ascii.push(ch);
        } else {
            escape(&mut ascii, ch);
        }
        if ascii.len() > limit {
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
