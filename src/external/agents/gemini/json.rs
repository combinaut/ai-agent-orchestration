use super::{Error, Result};
use serde::de::{Deserializer, Error as _, MapAccess, Visitor};
use serde_json::value::{RawValue, to_raw_value};
use std::fmt;
type Object = indexmap::IndexMap<String, Box<RawValue>>;

struct Unique(u8);
impl<'de> Visitor<'de> for Unique {
    type Value = Object;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Object, A::Error> {
        let mut object = Object::new();
        while let Some((key, value)) = map.next_entry::<String, Box<RawValue>>()? {
            check(&value, self.0).map_err(A::Error::custom)?;
            if object.insert(key, value).is_some() {
                return Err(A::Error::custom("duplicate object key"));
            }
        }
        Ok(object)
    }
}

fn object(text: &str, depth: u8) -> Result<Object> {
    let mut de = serde_json::Deserializer::from_str(text);
    let data = de.deserialize_map(Unique(depth))?;
    de.end()?;
    Ok(data)
}

fn check(value: &RawValue, depth: u8) -> Result<()> {
    if depth == 0 {
        return Err(Error::Invalid("settings nesting exceeds limit"));
    }
    let raw = value.get();
    if raw.starts_with('{') {
        object(raw, depth - 1)?;
    }
    if raw.starts_with('[') {
        let items: Vec<&RawValue> = serde_json::from_str(raw)?;
        items.iter().try_for_each(|v| check(v, depth - 1))?;
    }
    Ok(())
}

pub(super) fn trust(text: &str, cwd: &str) -> Result<Option<Vec<u8>>> {
    if !text.trim_start().starts_with('{') && serde_json::from_str::<&RawValue>(text).is_ok() {
        return Err(Error::Invalid("is not a JSON object"));
    }
    let mut data = object(text, 128).map_err(|e| {
        if e.to_string().contains("duplicate object key") {
            Error::Invalid("is not valid JSON (duplicate object key)")
        } else {
            Error::Invalid("is not valid JSON")
        }
    })?;
    let mut paths: Vec<Box<RawValue>> = match data.get("trustedWorkspaces") {
        Some(raw) => serde_json::from_str(raw.get())
            .map_err(|_| Error::Invalid("has a trustedWorkspaces that is not a list"))?,
        None => vec![],
    };
    if paths
        .iter()
        .any(|v| serde_json::from_str::<String>(v.get()).is_ok_and(|s| s == cwd))
    {
        return Ok(None);
    }
    paths.push(to_raw_value(cwd)?);
    data.insert("trustedWorkspaces".into(), to_raw_value(&paths)?);
    let mut bytes = serde_json::to_vec_pretty(&data)?;
    bytes.push(b'\n');
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_order() {
        let raw = trust(r#"{"z":1,"trustedWorkspaces":[],"a":2}"#, "/")
            .unwrap()
            .unwrap();
        let text = String::from_utf8(raw).unwrap();
        assert!(text.find("\"z\"").unwrap() < text.find("trustedWorkspaces").unwrap());
        assert!(text.find("trustedWorkspaces").unwrap() < text.find("\"a\"").unwrap());
    }
    #[test]
    fn unique() {
        assert!(trust(r#"{"a":[{"k":0,"k":1}]}"#, "/").is_err());
        assert!(trust(r#"{"trustedWorkspaces":"bad"}"#, "/").is_err());
        let raw = trust(r#"{"note":"é","surrogate":"\ud800"}"#, "/")
            .unwrap()
            .unwrap();
        let s = String::from_utf8(raw).unwrap();
        assert!(s.contains("\\ud800"));
        assert!(s.contains('é'));
        assert!(trust(&s, "/").unwrap().is_none());
    }
}
