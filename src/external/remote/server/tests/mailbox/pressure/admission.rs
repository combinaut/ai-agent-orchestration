use super::*;

#[test]
fn upload_cancel_releases_the_slot_before_replying() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        let mut first = hold(&phone);
        assert_eq!(status(&upload(&phone, "cancel", "")), "204");
        assert_eq!(status(&upload(&phone, "upload", "abc")), "200");
        let mut response = String::new();
        first.read_to_string(&mut response).unwrap();
        assert_eq!(status(&response), "409");
    });
}

#[test]
fn simultaneous_uploads_and_chat_share_two_jobs() {
    agents::run_agents(
        Arc::new(|_| Err("offline".into())),
        Duration::from_secs(60),
        |addr, own| {
            let mut a = Browser::signed_in(addr, own);
            a.reload();
            let b = additional(addr, own, 2);
            let mut c = additional(addr, own, 3);
            let gate = std::sync::Barrier::new(3);
            let send = |phone: &Browser| {
                gate.wait();
                upload(phone, "upload", "abc")
            };
            std::thread::scope(|scope| {
                let first = scope.spawn(|| send(&a));
                let second = scope.spawn(|| send(&b));
                gate.wait();
                assert_eq!(status(&c.post_to(SENT, &json!({"ids":[ID]}))), "200");
                assert_eq!(status(&first.join().unwrap()), "200");
                assert_eq!(status(&second.join().unwrap()), "200");
            });
        },
    );
}
