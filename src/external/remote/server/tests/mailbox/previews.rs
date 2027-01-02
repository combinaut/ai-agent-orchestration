use super::*;
const FILES: &str = "api/chat/files";
const PREVIEW: &str = "api/chat/preview";

fn request() -> Value {
    json!({"id":ID,"file":FILE,"large":false})
}

#[test]
fn preview_guards() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        for (route, body) in [(FILES, json!({"ids":[ID]})), (PREVIEW, request())] {
            assert_eq!(status(&Browser::open(addr).post_to(route, &body)), "401");
            phone.origin = "https://elsewhere.invalid";
            assert_eq!(status(&phone.post_to(route, &body)), "403");
            phone.origin = ORIGIN;
            assert_eq!(status(&phone.post_to(&format!("{route}?a"), &body)), "400");
            let token = std::mem::take(&mut phone.token);
            assert_eq!(status(&phone.post_to(route, &body)), "410");
            phone.token = token;
        }
        assert_eq!(
            status(&phone.post_to(FILES, &json!({"ids":vec![ID;17]}))),
            "422"
        );
        stale::age(own, 301);
        assert_eq!(status(&phone.post_to(PREVIEW, &request())), "410");
    });
}

#[test]
fn preview_cards_follow_sent_files() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        let ids = json!({"ids":[ID]});
        assert_eq!(status(&upload(&phone, "upload", "abc")), "200");
        assert_eq!(
            json_body(&phone.post_to(FILES, &ids))[0]["files"],
            json!([])
        );
        let mut data = message();
        data["files"] = json!([FILE]);
        let log = &own.app.auth.log;
        let device = own.app.auth.paired().unwrap()[0];
        let now = clock::seconds();
        log.send(device, &serde_json::from_value(data).unwrap(), now, || {
            Ok(7)
        })
        .unwrap();
        log.take(ID, None, now).unwrap().unwrap();
        phone.reload();
        let mut card = json!([{"id":ID,"files":[{"id":FILE,"name":"a.pdf","kind":"pdf","size":3,"preview":false,"gone":false}]}]);
        assert_eq!(json_body(&phone.post_to(FILES, &ids)), card);
        assert_eq!(status(&phone.post_to(PREVIEW, &request())), "404");
        log.sweep(now + 86400, false).unwrap();
        card[0]["files"][0]["gone"] = json!(true);
        assert_eq!(json_body(&phone.post_to(FILES, &ids)), card);
        log.sign_out(device).unwrap();
        assert_eq!(
            json_body(&phone.post_to(FILES, &ids))[0]["files"],
            json!([])
        );
    });
}

#[test]
fn preview_pressure_leaves_chat_available() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        let ids = json!({"ids":[ID]});
        let rt = tokio::runtime::Handle::current();
        let holds = [hold(own), hold(own)];
        assert_eq!(status(&phone.post_to(PREVIEW, &request())), "429");
        assert_eq!(status(&phone.post_to(FILES, &ids)), "429");
        assert_eq!(status(&phone.post_to(SENT, &ids)), "200");
        for (release, task) in holds {
            release.send(()).unwrap();
            rt.block_on(task).unwrap();
        }
        assert_eq!(status(&phone.post_to(FILES, &ids)), "200");
    });
}

fn hold(own: &Own) -> (std::sync::mpsc::Sender<()>, tokio::task::JoinHandle<()>) {
    let jobs = own.app.previews.clone();
    let (release, wait) = std::sync::mpsc::channel();
    let (send, ready) = std::sync::mpsc::channel();
    let task = tokio::spawn(async move {
        jobs.run(move || {
            send.send(()).unwrap();
            let _ = wait.recv_timeout(Duration::from_secs(6));
        })
        .await
        .unwrap();
    });
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    (release, task)
}

fn seed(own: &Own) -> std::path::PathBuf {
    use crate::external::remote::log::uploads::{Key, Operation, Start};
    let log = &own.app.auth.log;
    let device = own.app.auth.paired().unwrap()[0];
    let key = Key {
        device,
        draft: ID.into(),
        item: FILE.into(),
    };
    let Start::Write(mut file) = log
        .start(key, Operation::Upload("a.png".into(), 3))
        .unwrap()
    else {
        panic!()
    };
    file.create().unwrap().write_all(b"png").unwrap();
    file.close().unwrap();
    file.preview = true;
    file.thumb = Some(vec![255, 216, 255, 1, 255, 217]);
    let path = file.jpeg();
    std::fs::write(&path, [255, 216, 255, 2, 255, 217]).unwrap();
    file.publish().unwrap();
    let mut data = message();
    data["files"] = json!([FILE]);
    log.send(
        device,
        &serde_json::from_value(data).unwrap(),
        clock::seconds(),
        || Ok(7),
    )
    .unwrap();
    path
}

fn jpeg(phone: &Browser, large: bool, mark: u8) {
    let mut stream = connect(phone.addr);
    let body = json!({"id":ID,"file":FILE,"large":large}).to_string();
    write!(stream,"POST /api/chat/preview HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\n{LOGIN}Cookie: {}\r\nx-csrf: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",phone.cookie,phone.token,body.len()).unwrap();
    let mut reply = vec![];
    stream.read_to_end(&mut reply).unwrap();
    let headers = String::from_utf8_lossy(&reply);
    assert!(headers.contains("content-type: image/jpeg\r\n"));
    assert!(headers.contains("cache-control: no-store\r\n"));
    assert!(headers.contains("x-content-type-options: nosniff\r\n"));
    assert!(reply.ends_with(&[255, 216, 255, mark, 255, 217]));
}

#[test]
fn preview_only_shares_jpegs_with_the_sending_phone() {
    agents::run_agents(
        Arc::new(|_| Err("offline".into())),
        Duration::from_secs(60),
        |addr, own| {
            let mut a = Browser::signed_in(addr, own);
            a.reload();
            let path = seed(own);
            let mut b = pressure::additional(addr, own, 2);
            let ids = json!({"ids":[ID]});
            assert_eq!(json_body(&b.post_to(FILES, &ids))[0]["files"], json!([]));
            assert_eq!(status(&b.post_to(PREVIEW, &request())), "404");
            jpeg(&a, false, 1);
            jpeg(&a, true, 2);
            let mut large = request();
            large["large"] = json!(true);
            std::fs::write(path, b"<svg/>").unwrap();
            assert_eq!(status(&a.post_to(PREVIEW, &large)), "404");
        },
    );
}

#[test]
fn preview_survives_pickup_until_device_removal() {
    run(|addr, own| {
        let mut a = Browser::signed_in(addr, own);
        a.reload();
        let path = seed(own);
        let log = &own.app.auth.log;
        let now = clock::seconds();
        log.take(ID, None, now).unwrap().unwrap();
        log.sweep(now + 86400, false).unwrap();
        assert!(!path.exists());
        let response = json_body(&a.post_to(FILES, &json!({"ids":[ID]})));
        let card = &response[0]["files"][0];
        assert_eq!(card["gone"], true);
        assert_eq!(card["preview"], true);
        jpeg(&a, false, 1);
        let mut large = request();
        large["large"] = json!(true);
        assert_eq!(status(&a.post_to(PREVIEW, &large)), "404");
        log.locked_out(own.app.auth.paired().unwrap()[0]).unwrap();
        assert_eq!(status(&a.post_to(PREVIEW, &request())), "404");
    });
}
