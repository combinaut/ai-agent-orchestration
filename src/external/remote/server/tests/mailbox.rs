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
        let mut body = message();
        body["text"] = json!("x".repeat(65536));
        assert_eq!(status(&phone.post_to(SEND, &body)), "413");
        for n in [0, 32] {
            assert_eq!(
                status(&phone.post_to(SENT, &json!({"ids":vec![ID;n]}))),
                "422"
            );
        }
    });
}

#[test]
fn mailbox_limits_are_per_route() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        for (path, body, count, code) in [
            (SEND, message(), 12, "409"),
            (SENT, json!({"ids":vec![ID;16]}), 60, "200"),
        ] {
            check_rate(&mut phone, path, &body, count, code);
        }
    });
}

fn check_rate(phone: &mut Browser, path: &str, body: &Value, count: usize, code: &str) {
    for i in 0..count * 2 {
        let reply = phone.post_to(path, body);
        if i < count {
            assert_eq!(status(&reply), code);
        } else {
            assert_eq!(status(&reply), "429");
            assert!(reply.to_lowercase().contains("retry-after:"));
        }
    }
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
