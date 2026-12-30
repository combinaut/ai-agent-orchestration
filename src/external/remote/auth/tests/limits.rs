use super::*;

#[test]
fn sixth_failed_verification_is_rate_limited() {
    let mut auth = paired();
    for expected in [403, 403, 403, 403, 403, 429] {
        let challenge = start(&mut auth, "owner");
        let mut invalid: Box<PublicKeyCredential> = Phone::local(1).sign(&challenge, 1, VERIFIED);
        invalid.response.signature.clear();
        let result = auth.process("owner".into(), Request::Verify(invalid));
        assert_eq!(result.unwrap_err().as_u16(), expected);
    }
}

#[test]
fn unknown_challenges_do_not_spend_attempts() {
    let mut auth = paired();
    let challenge = start(&mut auth, "owner");
    for _ in 0..6 {
        assert_eq!(
            verify(&mut auth, "owner", "AQ", 1),
            Err(StatusCode::FORBIDDEN)
        );
    }
    verify(&mut auth, "owner", &challenge, 1).unwrap();
}

#[test]
fn twenty_first_login_start_is_rate_limited() {
    let mut auth = paired();
    for counter in 1..=20 {
        let challenge = start(&mut auth, "owner");
        verify(&mut auth, "owner", &challenge, counter).unwrap();
    }
    assert_eq!(
        auth.process("owner".into(), Request::Login),
        Err(StatusCode::TOO_MANY_REQUESTS)
    );
}

#[test]
fn browser_at_its_limit_leaves_starts_for_others() {
    let mut auth = paired();
    let first = start(&mut auth, "first");
    for _ in 1..4 {
        start(&mut auth, "first");
    }
    for _ in 0..20 {
        assert_eq!(
            auth.process("first".into(), Request::Login),
            Err(StatusCode::TOO_MANY_REQUESTS)
        );
    }
    let second = start(&mut auth, "second");
    verify(&mut auth, "second", &second, 1).unwrap();
    verify(&mut auth, "first", &first, 2).unwrap();
    start(&mut auth, "first");
}

#[test]
fn full_set_keeps_live_challenges_and_drops_expired_ones() {
    let mut auth = paired();
    let now = Instant::now();
    let live = now + Duration::from_secs(1);
    auth.login("0".into(), now).unwrap();
    let kept = auth.login("0".into(), live).unwrap();
    for n in 2..16 {
        auth.login((n / 4).to_string(), live).unwrap();
    }
    let full = Err(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(auth.login("new".into(), live), full);
    let expiry = now + Duration::from_secs(60);
    auth.login("new".into(), expiry).unwrap();
    assert_eq!(auth.login("new".into(), expiry), full);
    let challenge = kept["publicKey"]["challenge"].as_str().unwrap();
    let response: PublicKeyCredential = Phone::local(1).sign(challenge, 1, VERIFIED);
    auth.verify("0", &response, expiry).unwrap();
}
