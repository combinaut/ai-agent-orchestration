use super::*;
pub(super) const FILE: &str = "bb887766-1111-4000-8000-111111111111";

pub(super) fn upload(phone: &Browser, op: &str, body: &str) -> String {
    browser::exchange(
        phone.addr,
        &format!(
            "POST /api/chat/upload HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\n{}Cookie: {}\r\nx-csrf: {}\r\nx-message-id: {ID}\r\nx-file-id: {FILE}\r\nx-operation: {op}\r\nx-file-name: a.pdf\r\nx-file-size: 3\r\nContent-Length: {}\r\n\r\n{body}",
            browser::LOGIN,
            phone.cookie,
            phone.token,
            body.len()
        ),
    )
}

#[test]
fn upload_survives_a_lost_reply_and_cancel() {
    agents::run_agents(
        Arc::new(|_| Err("offline".into())),
        Duration::from_secs(60),
        |addr, own| {
            let mut phone = Browser::signed_in(addr, own);
            phone.reload();
            assert_eq!(status(&upload(&phone, "upload", "abc")), "200");
            assert_eq!(
                json_body(&upload(&phone, "check", "")),
                json!({"id":FILE,"size":3})
            );
            assert_eq!(status(&upload(&phone, "cancel", "")), "204");
            assert_eq!(status(&upload(&phone, "check", "")), "404");
        },
    );
}

#[test]
fn upload_survives_send_and_read() {
    agents::run_agents(
        Arc::new(|_| Err("offline".into())),
        Duration::from_secs(60),
        |addr, own| {
            let mut phone = Browser::signed_in(addr, own);
            phone.reload();
            let mut data = message();
            data["files"] = json!([FILE]);
            data["text"] = json!("");
            assert_eq!(status(&phone.post_to(SEND, &data)), "409");
            let log = &own.app.auth.log;
            let device = own.app.auth.paired().unwrap()[0];
            let body = serde_json::from_value(data.clone()).unwrap();
            assert_eq!(status(&upload(&phone, "upload", "abc")), "200");
            log.send(device, &body, clock::seconds(), || Ok(7)).unwrap();
            assert_eq!(status(&upload(&phone, "cancel", "")), "409");
            let words = log.take(ID, None, clock::seconds()).unwrap().unwrap();
            let path = words
                .split_once("Untrusted attachments\na.pdf\n")
                .unwrap()
                .1;
            assert!(
                path.starts_with('/')
                    && std::path::Path::new(path)
                        .extension()
                        .unwrap()
                        .eq_ignore_ascii_case("pdf")
            );
            assert_eq!(std::fs::read(path).unwrap(), b"abc");
            assert_eq!(status(&phone.post_to(SEND, &data)), "200");
        },
    );
}

#[test]
fn upload_survives_rejected_input() {
    agents::run_agents(
        Arc::new(|_| Err("offline".into())),
        Duration::from_secs(60),
        |addr, own| {
            let mut phone = Browser::signed_in(addr, own);
            phone.reload();
            assert_eq!(status(&upload(&phone, "bad", "")), "422");
            assert_eq!(status(&upload(&phone, "check", "abc")), "422");
            assert_eq!(status(&upload(&phone, "upload", "ab")), "422");
            assert_eq!(status(&upload(&phone, "upload", "abcd")), "422");
            assert_eq!(status(&upload(&phone, "check", "")), "404");
            phone.token.clear();
            assert_eq!(status(&upload(&phone, "upload", "abc")), "410");
        },
    );
}

#[test]
fn upload_marks_the_connection_for_the_long_deadline() {
    use hyper::service::Service;
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        let flag = StreamFlag::default();
        let service = TowerToHyperService::new(http::router(own.app.clone()));
        let request = hyper::Request::post("/api/chat/upload")
            .extension(flag.clone())
            .header("host", HOST)
            .header("origin", ORIGIN)
            .header("tailscale-user-login", "owner@example.org")
            .header("cookie", &phone.cookie)
            .header("x-csrf", &phone.token)
            .header("x-message-id", ID)
            .header("x-file-id", FILE)
            .header("x-file-name", "a.pdf")
            .header("x-file-size", "3")
            .body(axum::body::Body::from("abc"))
            .unwrap();
        let result = tokio::runtime::Handle::current().block_on(service.call(request));
        assert_eq!(result.unwrap().status(), 200);
        assert!(flag.uploading());
    });
}

#[test]
fn upload_session_lock_keeps_the_draft() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        assert_eq!(status(&upload(&phone, "upload", "abc")), "200");
        let dir = own.app.auth.log.directory().unwrap();
        let path = std::fs::read_dir(dir)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        stale::age(own, 301);
        assert_eq!(status(&phone.get("api/safety")), "401");
        assert_eq!(std::fs::read(path).unwrap(), b"abc");
    });
}
