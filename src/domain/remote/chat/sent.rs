use super::clean::clean;
use crate::domain::remote::message::MIB;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub(super) const FILES: usize = 16;
pub(crate) const LARGE: u64 = 2 * MIB;
pub(crate) const SOURCE_BYTES: u64 = 20 * MIB;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct SentFile {
    name: String,
    kind: String,
    size: Option<u64>,
    width: Option<u32>,
    height: Option<u32>,
    pub show: bool,
}

#[derive(Deserialize)]
pub(super) struct Delivery {
    pub caption: Option<String>,
    pub attachments: Vec<Attachment>,
}

#[derive(Deserialize)]
pub(crate) struct Attachment {
    #[serde(default)]
    pub path: PathBuf,
    pub content_sha256: Option<String>,
    pub size: Option<u64>,
    media_type: Option<String>,
    image_width: Option<u32>,
    image_height: Option<u32>,
    #[serde(rename = "pathValidated")]
    validated: Option<bool>,
}

impl Attachment {
    pub(super) fn card(&self, home: &str) -> Option<SentFile> {
        let name = self.path.file_name()?.to_str()?;
        let mime = self.media_type.as_deref().unwrap_or_default();
        let kind = match mime {
            "image/png" | "image/jpeg" | "image/heif" | "image/heic" | "image/webp"
            | "image/gif" | "application/pdf" => mime,
            _ => "other",
        };
        let show = kind != "other"
            && self.path.is_absolute()
            && self.validated != Some(false)
            && self.size.is_none_or(|s| (1..=SOURCE_BYTES).contains(&s));
        Some(SentFile {
            name: clean(name, home),
            kind: kind.into(),
            size: self.size,
            width: self.image_width,
            height: self.image_height,
            show,
        })
    }
}

#[derive(Deserialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct ChatShown {
    pub lease: String,
    pub epoch: u32,
    pub generation: String,
    pub item: String,
    pub file: usize,
    pub large: bool,
}
