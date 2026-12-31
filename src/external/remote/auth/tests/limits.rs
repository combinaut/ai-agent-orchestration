use super::*;
use crate::external::remote::devices::tests::device;

#[test]
fn failed_tries_block_one_device_only() {
    let auth = paired();
    auth.file.add(device(2), &[]).unwrap();
    for n in 0..10 {
        let challenge = start(&auth, "owner");
        let mut credential: PublicKeyCredential = Phone::local(1).sign(&challenge, 1, VERIFIED);
        credential.response.signature.clear();
        let status = if n < 5 { 403 } else { 429 };
        let result = answer(&auth, "owner", credential);
        assert_eq!(result.unwrap_err().as_u16(), status);
    }
    let challenge = start(&auth, "owner");
    assert_eq!(verify(&auth, "owner", &challenge, 1), Err(TOO_MANY));
    let challenge = start(&auth, "owner");
    let credential = Phone::local(2).sign(&challenge, 1, VERIFIED);
    answer(&auth, "owner", credential).unwrap();
}

#[test]
fn unknown_challenges_do_not_spend_tries() {
    let auth = paired();
    let challenge = start(&auth, "owner");
    for _ in 0..6 {
        assert_eq!(verify(&auth, "owner", "AQ", 1), FORBIDDEN);
    }
    verify(&auth, "owner", &challenge, 1).unwrap();
}

#[test]
fn twenty_login_starts_per_minute_are_the_limit() {
    let auth = paired();
    for counter in 1..=20 {
        let challenge = start(&auth, "owner");
        verify(&auth, "owner", &challenge, counter).unwrap();
    }
    for _ in 0..20 {
        assert_eq!(try_start(&auth, "owner", NOW), Err(TOO_MANY));
    }
}

#[test]
fn browser_at_its_limit_leaves_starts_for_others() {
    let auth = paired();
    let first = start(&auth, "first");
    for _ in 1..4 {
        start(&auth, "first");
    }
    for _ in 0..20 {
        assert_eq!(try_start(&auth, "first", NOW), Err(TOO_MANY));
    }
    let second = start(&auth, "second");
    verify(&auth, "second", &second, 1).unwrap();
    verify(&auth, "first", &first, 2).unwrap();
    start(&auth, "first");
}

#[test]
fn full_set_keeps_live_challenges_and_drops_expired_ones() {
    let auth = paired();
    let live = NOW + Duration::from_secs(1);
    start(&auth, "0");
    let kept = try_start(&auth, "0", live).unwrap();
    for n in 2..16 {
        try_start(&auth, &(n / 4).to_string(), live).unwrap();
    }
    for _ in 0..16 {
        assert_eq!(try_start(&auth, "new", live), Err(TOO_MANY));
    }
    let expiry = NOW + Duration::from_secs(60);
    try_start(&auth, "new", expiry).unwrap();
    assert_eq!(try_start(&auth, "new", expiry), Err(TOO_MANY));
    let credential = Phone::local(1).sign(&kept, 1, VERIFIED);
    auth.process("0".into(), Request::Verify(credential), expiry)
        .unwrap();
}

#[test]
fn an_open_code_respects_the_challenge_limit() {
    let (auth, code) = fixture::paired_with_open_code();
    for n in 0..16 {
        start(&auth, &(n / 4).to_string());
    }
    assert_eq!(pair(&auth, &code, 2), Err(TOO_MANY));
}
