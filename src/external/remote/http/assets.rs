use axum::{
    Router,
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

struct Asset {
    kind: &'static str,
    body: &'static [u8],
    tag: String,
}

impl Asset {
    fn new(kind: &'static str, body: &'static [u8]) -> Self {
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

macro_rules! asset {
    ($file:literal, $kind:literal) => {
        (
            concat!("/", $file),
            Asset::new(
                $kind,
                include_bytes!(concat!("../../../../web/remote/dist/", $file)),
            ),
        )
    };
}

static FILES: LazyLock<[(&str, Asset); 7]> = LazyLock::new(|| {
    [
        asset!("app.js", "text/javascript; charset=utf-8"),
        asset!("app.css", "text/css; charset=utf-8"),
        asset!("app.webmanifest", "application/manifest+json"),
        asset!("h180.png", "image/png"),
        asset!("h192.png", "image/png"),
        asset!("h512.png", "image/png"),
        asset!("licenses.txt", "text/plain; charset=utf-8"),
    ]
});

pub(super) fn routes() -> Router<super::App> {
    FILES.iter().fold(Router::new(), |router, (path, asset)| {
        router.route(
            path,
            get(move |headers: HeaderMap| async move { asset.answer(&headers) }),
        )
    })
}

pub(super) async fn page() -> Html<&'static str> {
    Html(include_str!("../../../../web/remote/dist/index.html"))
}
