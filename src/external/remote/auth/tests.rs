mod fixture;

use super::*;
use fixture::{assertion, paired, start};
use serde_json::json;

fn verify(
    auth: &mut Auth,
    owner: &str,
    challenge: &str,
    counter: u32,
) -> Result<Value, StatusCode> {
    let response = assertion(challenge, counter, "http://localhost:8765", 5);
    auth.process(owner.into(), Request::Verify(Box::new(response)))
}

#[test]
fn overlapping_sign_ins_finish() {
    for second_owner in ["second", "first"] {
        let mut auth = paired();
        let first = start(&mut auth, "first");
        let second = start(&mut auth, second_owner);
        assert_ne!(first, second);
        verify(&mut auth, "first", &first, 1).unwrap();
        verify(&mut auth, second_owner, &second, 2).unwrap();
    }
}

#[test]
fn swapped_challenges_and_replay_are_forbidden() {
    let mut auth = paired();
    let first = start(&mut auth, "first");
    let second = start(&mut auth, "second");
    assert_eq!(
        verify(&mut auth, "second", &first, 1),
        Err(StatusCode::FORBIDDEN)
    );
    assert_eq!(
        verify(&mut auth, "first", &second, 1),
        Err(StatusCode::FORBIDDEN)
    );
    verify(&mut auth, "first", &first, 1).unwrap();
    assert_eq!(
        verify(&mut auth, "first", &first, 2),
        Err(StatusCode::FORBIDDEN)
    );
    verify(&mut auth, "second", &second, 2).unwrap();
}

#[test]
fn sixth_failed_verification_is_rate_limited() {
    let mut auth = paired();
    for expected in [403, 403, 403, 403, 403, 429] {
        let challenge = start(&mut auth, "owner");
        let mut invalid = assertion(&challenge, 1, "http://localhost:8765", 5);
        invalid.response.signature.clear();
        let result = auth.process("owner".into(), Request::Verify(Box::new(invalid)));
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
fn invalid_origin_and_missing_user_verification_fail() {
    let mut auth = paired();
    for (origin, flags) in [("https://other.example", 5), ("http://localhost:8765", 1)] {
        let challenge = start(&mut auth, "owner");
        let response = assertion(&challenge, 1, origin, flags);
        assert_eq!(
            auth.process("owner".into(), Request::Verify(Box::new(response))),
            Err(StatusCode::FORBIDDEN)
        );
    }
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
    let response = assertion(challenge, 1, "http://localhost:8765", 5);
    auth.verify("0", &response, expiry).unwrap();
}

#[test]
fn expired_challenge_fails() {
    let mut auth = paired();
    let now = Instant::now();
    let options = auth.login("owner".into(), now).unwrap();
    let challenge = options["publicKey"]["challenge"].as_str().unwrap();
    let response = assertion(challenge, 1, "http://localhost:8765", 5);
    assert_eq!(
        auth.verify("owner", &response, now + Duration::from_secs(60)),
        Err(StatusCode::FORBIDDEN)
    );
}

#[test]
fn failed_verification_consumes_only_its_challenge() {
    let mut auth = paired();
    let first = start(&mut auth, "owner");
    let second = start(&mut auth, "owner");
    let mut response = assertion(&first, 1, "http://localhost:8765", 5);
    response.response.signature.clear();
    assert_eq!(
        auth.process("owner".into(), Request::Verify(Box::new(response))),
        Err(StatusCode::FORBIDDEN)
    );
    assert_eq!(
        verify(&mut auth, "owner", &first, 1),
        Err(StatusCode::FORBIDDEN)
    );
    verify(&mut auth, "owner", &second, 1).unwrap();
}

#[test]
fn registration_is_bound_to_its_browser_and_single_use() {
    let mut auth = paired();
    auth.key = None;
    let options = auth
        .process("owner".into(), Request::Pair("code".into()))
        .unwrap();
    let client = json!({"type":"webauthn.create", "origin":"http://localhost:8765", "challenge":options["publicKey"]["challenge"]}).to_string();
    let now = Instant::now();
    assert!(auth.take("other", now, client.as_bytes()).is_err());
    assert!(auth.take("owner", now, client.as_bytes()).is_ok());
    assert!(auth.take("owner", now, client.as_bytes()).is_err());
}
