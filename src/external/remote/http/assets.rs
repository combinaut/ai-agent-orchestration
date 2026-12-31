use axum::{
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

struct Asset {
    kind: &'static str,
    body: &'static str,
    tag: String,
}

impl Asset {
    fn new(kind: &'static str, body: &'static str) -> Self {
        let tag = format!("\"{}\"", hex::encode(Sha256::digest(body)));
        Self { kind, body, tag }
    }

    /// The browser keeps the file and asks each time whether it changed.
    fn answer(&self, asked: &HeaderMap) -> Response {
        let known = asked.get_all(header::IF_NONE_MATCH).iter();
        let headers = [
            (header::CACHE_CONTROL, "no-cache"),
            (header::ETAG, &self.tag),
            (header::CONTENT_TYPE, self.kind),
        ];
        if known.into_iter().any(|tag| tag == self.tag.as_str()) {
            return (StatusCode::NOT_MODIFIED, headers).into_response();
        }
        (headers, self.body).into_response()
    }
}

static SCRIPT: LazyLock<Asset> = LazyLock::new(|| {
    let body = include_str!("../../../../web/remote/dist/app.js");
    Asset::new("text/javascript; charset=utf-8", body)
});

static STYLE: LazyLock<Asset> = LazyLock::new(|| {
    let body = include_str!("../../../../web/remote/dist/app.css");
    Asset::new("text/css; charset=utf-8", body)
});

pub(super) async fn page() -> Html<&'static str> {
    Html(include_str!("../../../../web/remote/dist/index.html"))
}

pub(super) async fn script(headers: HeaderMap) -> Response {
    SCRIPT.answer(&headers)
}

pub(super) async fn style(headers: HeaderMap) -> Response {
    STYLE.answer(&headers)
}
