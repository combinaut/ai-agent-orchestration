mod disconnect;
mod files;
mod previews;
use files::{FILE, upload};
mod pressure;
use super::browser::ORIGIN;
use super::*;

const SEND: &str = "api/chat/send";
const SENT: &str = "api/chat/sent";
const ID: &str = "aa887766-1111-4000-8000-111111111111";

fn message() -> Value {
    json!({"id":ID,"lease":"old","epoch":2,"text":"hello","again":false})
}

#[test]
fn mailbox_checks_the_browser_and_selection() {
    run(|addr, own| {
        let mut anon = Browser::open(addr);
        assert_eq!(status(&anon.post_to(SEND, &message())), "401");
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        assert_eq!(status(&phone.post_to(SEND, &message())), "409");
        let query = json!({"ids":[ID]});
        assert_eq!(
            json_body(&phone.post_to(SENT, &query))[0]["state"],
            "unknown"
        );
        phone.token.clear();
        assert_eq!(status(&phone.post_to(SENT, &query)), "410");
        assert_eq!(status(&phone.post_to(SEND, &message())), "410");
    });
}

#[test]
fn mailbox_refuses_bad_fields_before_selection() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        for (key, value) in [
            ("id", ID.to_uppercase()),
            ("id", ID.replace("4000", "1000")),
            ("text", " \t".into()),
            ("text", "a\rb".into()),
            ("text", "é".repeat(4096)),
            ("role", "a".into()),
        ] {
            let mut body = message();
            body[key] = json!(value);
            assert_eq!(status(&phone.post_to(SEND, &body)), "422", "{key}");
        }
        oversized(own, &phone);
        for n in [0, 32] {
            assert_eq!(
                status(&phone.post_to(SENT, &json!({"ids":vec![ID;n]}))),
                "422"
            );
        }
    });
}

#[test]
fn mailbox_lost_reply_retries_without_a_stream_and_sign_out_cancels() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        let id = own.app.auth.paired().unwrap()[0];
        let log = &own.app.auth.log;
        let body = serde_json::from_value(message()).unwrap();
        let sent = log.send(id, &body, clock::seconds(), || Ok(7)).unwrap();
        let response = phone.post_to(SEND, &message());
        assert_eq!(status(&response), "200");
        assert_eq!(json_body(&response), json!(sent));
        let mut wrong = message();
        wrong["text"] = json!("other");
        assert_eq!(status(&phone.post_to(SEND, &wrong)), "422");
        assert_eq!(log.waiting(clock::seconds()).unwrap().len(), 1);
        assert_eq!(status(&phone.post_to("signout", &json!({}))), "200");
        assert_eq!(log.take(ID, None, clock::seconds()).unwrap(), None);
    });
}

fn oversized(own: &Own, phone: &Browser) {
    use hyper::service::Service;
    let service = TowerToHyperService::new(http::router(own.app.clone()));
    let request = hyper::Request::post(format!("/{SEND}"))
        .header("host", HOST)
        .header("origin", ORIGIN)
        .header("tailscale-user-login", "owner@example.org")
        .header("cookie", &phone.cookie)
        .header("x-csrf", &phone.token)
        .header("content-type", "application/json")
        .body(axum::body::Body::from(vec![b'x'; 65536]))
        .unwrap();
    let result = tokio::runtime::Handle::current().block_on(service.call(request));
    assert_eq!(result.unwrap().status(), 413);
}

#[test]
fn mailbox_sign_out_survives_a_locked_log_and_restart() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        let id = own.app.auth.paired().unwrap()[0];
        let log = &own.app.auth.log;
        let body = serde_json::from_value(message()).unwrap();
        let now = clock::seconds();
        log.send(id, &body, now, || Ok(7)).unwrap();
        let db = rusqlite::Connection::open(own.path.with_file_name("log.db")).unwrap();
        db.execute_batch("BEGIN EXCLUSIVE").unwrap();
        assert_eq!(status(&phone.post_to("signout", &json!({}))), "200");
        drop(db);
        let folder = Folder::open(own.path.parent().unwrap().to_owned()).unwrap();
        let fresh = Log::new(folder, MAX_PAGES);
        assert_eq!(fresh.take(ID, None, now).unwrap(), None);
        assert!(fresh.waiting(now).unwrap().is_empty());
    });
}
