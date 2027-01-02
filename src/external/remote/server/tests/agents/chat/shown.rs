use super::*;
use crate::external::remote::server::tests::browser::ORIGIN;
use sha2::{Digest, Sha256};
use std::io::Read;
const URL: &str = "api/chat/shown";

fn picture(addr: SocketAddr, own: &Own) -> (Browser, Client, Value, std::path::PathBuf) {
    let mut phone = Browser::signed_in(addr, own);
    phone.reload();
    let (mut stream, lease) = open_chat(addr, &phone);
    let log = seed(own, "one", "word");
    let path = log.with_extension("png");
    let bytes = fs::read("web/remote/public/h180.png").unwrap();
    fs::write(&path, &bytes).unwrap();
    let row = json!({"type":"user","sessionId":"one","message":{"content":[
        {"type":"tool_result","tool_use_id":"picture","content":"ok"}]},
        "toolUseResult":{"caption":"harbour","attachments":[{"path":path,"media_type":"image/png",
        "content_sha256":hex::encode(Sha256::digest(&bytes)),"size":bytes.len()}]}});
    writeln!(
        fs::OpenOptions::new().append(true).open(log).unwrap(),
        "{row}"
    )
    .unwrap();
    let body = json!({"lease":lease,"epoch":1,"agent":sample().coordinator.unwrap().id});
    assert_eq!(status(&phone.post_to("api/chat", &body)), "204");
    let page = &frame(&mut stream, "harbour")["page"];
    let item = page["items"].as_array().unwrap().last().unwrap();
    let req = json!({"lease":lease,"epoch":1,"generation":page["generation"],"item":item["id"],"file":0,"large":false});
    (phone, stream, req, path)
}

fn request(phone: &Browser, body: &Value) -> Client {
    let mut stream = connect(phone.addr);
    let body = body.to_string();
    write!(stream,"POST /{URL} HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\n{LOGIN}Cookie: {}\r\nx-csrf: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",phone.cookie,phone.token,body.len()).unwrap();
    stream
}

fn reply(mut stream: Client) -> Vec<u8> {
    let mut bytes = vec![];
    stream.read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn shown_checks_selection_and_row() {
    run_agents(
        Arc::new(|_| Ok(sample())),
        Duration::from_secs(30),
        |addr, own| {
            let (mut phone, _stream, body, _) = picture(addr, own);
            for (field, value) in [
                ("lease", json!("wrong")),
                ("epoch", json!(2)),
                ("generation", json!("old")),
                ("item", json!("1-0")),
                ("file", json!(1)),
            ] {
                let mut wrong = body.clone();
                wrong[field] = value;
                assert_eq!(status(&phone.post_to(URL, &wrong)), "409", "{field}");
            }
            assert_eq!(
                status(&phone.post_to("api/chat/shown?path=x", &body)),
                "400"
            );
            phone.token.clear();
            assert_eq!(status(&phone.post_to(URL, &body)), "410");
        },
    );
}

#[test]
fn first_look_keeps_both_jpegs() {
    run_agents(
        Arc::new(|_| Ok(sample())),
        Duration::from_secs(30),
        |addr, own| {
            let (phone, _stream, body, path) = picture(addr, own);
            check_copies(&phone, body, &path);
        },
    );
}

#[test]
fn pending_pictures_stop_on_chat_change_lockout_or_signout() {
    for action in ["change", "remove", "signout"] {
        pending(action);
    }
}

fn end(action: &str, phone: &mut Browser, own: &Own, body: &Value) {
    match action {
        "change" => assert_eq!(
            status(&phone.post_to(
                "api/chat",
                &json!({"lease":body["lease"],"epoch":2,"agent":null})
            )),
            "204"
        ),
        "remove" => remove(&own.file, "Phone 1"),
        _ => assert_eq!(status(&phone.post_to("signout", &json!(null))), "200"),
    }
}

fn pending(action: &'static str) {
    run_agents(
        Arc::new(|_| Ok(sample())),
        Duration::from_secs(30),
        move |addr, own| {
            let (mut phone, _stream, body, _) = picture(addr, own);
            let guard = own.app.converter.lock().unwrap();
            let pending = [request(&phone, &body), request(&phone, &body)];
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while !own.app.shown.full() {
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            for _ in 0..2 {
                let busy = phone.post_to(URL, &body);
                assert_eq!(status(&busy), "429");
                assert!(busy.contains("retry-after: 1"));
            }
            if action == "change" {
                concurrent_upload(own, &phone);
            }
            end(action, &mut phone, own, &body);
            drop(guard);
            for stream in pending {
                let bytes = reply(stream);
                assert!(!bytes.windows(3).any(|w| w == [255, 216, 255]));
                assert!(!bytes.starts_with(b"HTTP/1.1 200"));
            }
        },
    );
}

fn check_copies(phone: &Browser, mut body: Value, path: &std::path::Path) {
    for large in [false, true] {
        body["large"] = large.into();
        let bytes = reply(request(phone, &body));
        assert!(String::from_utf8_lossy(&bytes).contains("content-type: image/jpeg"));
        assert!(bytes.ends_with(&[255, 217]));
        if !large {
            fs::remove_file(path).unwrap();
        }
    }
}

fn concurrent_upload(own: &Own, phone: &Browser) {
    let mut stream = connect(phone.addr);
    let bytes = fs::read("web/remote/public/h180.png").unwrap();
    let size = bytes.len();
    write!(stream,"POST /api/chat/upload HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\n{LOGIN}Cookie: {}\r\nx-csrf: {}\r\nx-message-id: aa887766-1111-4000-8000-111111111111\r\nx-file-id: bb887766-1111-4000-8000-111111111111\r\nx-operation: upload\r\nx-file-name: a.png\r\nx-file-size: {size}\r\nContent-Length: {size}\r\n\r\n",phone.cookie,phone.token).unwrap();
    stream.write_all(&bytes).unwrap();
    assert!(reply(stream).starts_with(b"HTTP/1.1 200"));
    let dir = own.app.auth.log.directory().unwrap();
    assert!(
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .any(|f| f.path().extension().is_some_and(|s| s == "jpg"))
    );
}
