use super::{MAX_TEXT, Row, clean_text, wait_key};
use crate::domain::todo::{choices, question};
use sha2::{Digest, Sha256};

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct TodoAnswer {
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub why: Option<String>,
    pub choices: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub pick: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub not_before: Option<String>,
}

pub(crate) fn version(row: &Row) -> String {
    hex::encode(Sha256::digest(wait_key(row)))
}

pub(crate) fn fields(row: &Row) -> Option<TodoAnswer> {
    let text = &row.text;
    if !row.answerable()
        || row.generation.is_none()
        || text.chars().count() > MAX_TEXT
        || clean_text(text, MAX_TEXT) != *text
    {
        return None;
    }
    let ask = question::parse(text);
    let link = row
        .wait()
        .target()
        .filter(|s| s.len() <= 512)
        .and_then(|s| webauthn_rs::prelude::Url::parse(s).ok())
        .filter(|u| u.scheme() == "https" && u.username().is_empty() && u.password().is_none())
        .map(|u| u.to_string());
    let options = if question::malformed(text) {
        vec![]
    } else {
        choices(text)
    };
    Some(TodoAnswer {
        version: version(row),
        why: ask.as_ref().map(|q| q.why.to_owned()),
        choices: options.into_iter().map(String::from).collect(),
        pick: ask.as_ref().map(|q| q.pick),
        link,
        not_before: ask.and_then(|q| q.date).map(|d| d.to_string()),
    })
}
