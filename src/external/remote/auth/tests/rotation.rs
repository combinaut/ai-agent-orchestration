use super::*;

#[test]
fn each_device_has_five_minutes_without_moving_the_attempt_window() {
    let auth = paired();
    let later = NOW + Duration::from_secs(240);
    let name = || "Watch".parse().unwrap();
    auth.issue(name(), later).unwrap();
    assert_eq!(auth.remaining(later), 300);
    assert_eq!(auth.remaining(later + Duration::from_millis(299_999)), 1);
    for _ in 0..4 {
        assert_eq!(
            auth.process("x".into(), Request::Pair("bad".into()), later),
            FORBIDDEN
        );
    }
    assert!(auth.issue(name(), later).is_err());
    assert!(auth.issue(name(), NOW + Duration::from_secs(300)).is_ok());
}

#[test]
fn rotating_or_leaving_pairing_cancels_only_registration() {
    for back in [false, true] {
        let (auth, code) = fixture::paired_with_open_code();
        let login = start(&auth, "owner");
        let request = Request::Pair(code);
        let options = options(auth.process("new".into(), request, NOW).unwrap());
        let key = Phone::local(2).register(&options);
        if back {
            auth.cancel_pairing().unwrap();
        } else {
            auth.issue("Watch".parse().unwrap(), NOW).unwrap();
        }
        assert_eq!(
            auth.process("new".into(), Request::Register(key), NOW),
            FORBIDDEN
        );
        verify(&auth, "owner", &login, 1).unwrap();
    }
}
