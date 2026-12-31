mod devices;
mod fixture;
mod limits;
mod log;
mod rotation;

use super::*;
use crate::external::remote::phone::{PRESENT, Phone, VERIFIED};
use fixture::{NOW, open, options, pair, paired, start, try_start};

const FORBIDDEN: Result<Reply, StatusCode> = Err(StatusCode::FORBIDDEN);
const TOO_MANY: StatusCode = StatusCode::TOO_MANY_REQUESTS;

fn answer(auth: &Auth, owner: &str, credential: PublicKeyCredential) -> Result<Reply, StatusCode> {
    auth.process(owner.into(), Request::Verify(credential.into()), NOW)
}

fn verify(auth: &Auth, owner: &str, challenge: &str, counter: u32) -> Result<Reply, StatusCode> {
    let credential = Phone::local(1).sign(challenge, counter, VERIFIED);
    answer(auth, owner, credential)
}

#[test]
fn overlapping_sign_ins_finish() {
    for second_owner in ["second", "first"] {
        let auth = paired();
        let first = start(&auth, "first");
        let second = start(&auth, second_owner);
        assert_ne!(first, second);
        verify(&auth, "first", &first, 1).unwrap();
        verify(&auth, second_owner, &second, 2).unwrap();
    }
}

#[test]
fn swapped_challenges_and_replay_are_forbidden() {
    let auth = paired();
    let first = start(&auth, "first");
    let second = start(&auth, "second");
    assert_eq!(verify(&auth, "second", &first, 1), FORBIDDEN);
    assert_eq!(verify(&auth, "first", &second, 1), FORBIDDEN);
    verify(&auth, "first", &first, 1).unwrap();
    assert_eq!(verify(&auth, "first", &first, 2), FORBIDDEN);
    verify(&auth, "second", &second, 2).unwrap();
}

#[test]
fn invalid_origin_and_missing_user_verification_fail() {
    let auth = paired();
    for (origin, flags) in [
        ("https://other.example", VERIFIED),
        ("http://localhost:8765", PRESENT),
    ] {
        let challenge = start(&auth, "owner");
        let phone = Phone {
            origin,
            ..Phone::local(1)
        };
        let credential = phone.sign(&challenge, 1, flags);
        assert_eq!(answer(&auth, "owner", credential), FORBIDDEN);
    }
}

#[test]
fn expired_challenge_fails() {
    let auth = paired();
    let challenge = start(&auth, "owner");
    let credential = Phone::local(1).sign(&challenge, 1, VERIFIED);
    let late = NOW + Duration::from_secs(60);
    let result = auth.process("owner".into(), Request::Verify(credential), late);
    assert_eq!(result, FORBIDDEN);
}

#[test]
fn the_browser_is_told_how_long_the_server_waits() {
    for (seconds, accepted) in [(299, true), (300, false)] {
        let home = tempfile::tempdir().unwrap();
        let (auth, code) = open(&home, Some("Phone 1"));
        let request = Request::Pair(code.unwrap());
        let options = options(auth.process("owner".into(), request, NOW).unwrap());
        assert_eq!(options["publicKey"]["timeout"], 300_000);
        let key = Phone::local(1).register(&options);
        let later = NOW + Duration::from_secs(seconds);
        let result = auth.process("owner".into(), Request::Register(key), later);
        assert_eq!(result.is_ok(), accepted, "{seconds}");
    }
    let options = options(
        paired()
            .process("owner".into(), Request::Login, NOW)
            .unwrap(),
    );
    assert_eq!(options["publicKey"]["timeout"], 60_000);
}

#[test]
fn failed_verification_consumes_only_its_challenge() {
    let auth = paired();
    let first = start(&auth, "owner");
    let second = start(&auth, "owner");
    let mut credential: PublicKeyCredential = Phone::local(1).sign(&first, 1, VERIFIED);
    credential.response.signature.clear();
    assert_eq!(answer(&auth, "owner", credential), FORBIDDEN);
    assert_eq!(verify(&auth, "owner", &first, 1), FORBIDDEN);
    verify(&auth, "owner", &second, 1).unwrap();
}

#[test]
fn registration_is_bound_to_its_browser_and_single_use() {
    let home = tempfile::tempdir().unwrap();
    let (auth, code) = open(&home, Some("Phone 1"));
    let request = Request::Pair(code.unwrap());
    let options = options(auth.process("owner".into(), request, NOW).unwrap());
    for (owner, accepted) in [("other", false), ("owner", true), ("owner", false)] {
        let key = Phone::local(1).register(&options);
        let result = auth.process(owner.into(), Request::Register(key), NOW);
        assert_eq!(result.is_ok(), accepted, "{owner}");
    }
}

#[test]
fn changing_code_preserves_attempts_until_expiry() {
    let (auth, old) = fixture::paired_with_open_code();
    let name = || "Watch".parse().unwrap();
    let code = auth.issue(name(), NOW).unwrap();
    assert_eq!(pair(&auth, &old, 2), FORBIDDEN);
    for _ in 0..4 {
        assert_eq!(pair(&auth, "bad", 2), FORBIDDEN);
    }
    assert!(auth.issue(name(), NOW).is_err());
    assert_eq!(pair(&auth, &code.to_string(), 2), FORBIDDEN);
    let later = NOW + Duration::from_secs(300);
    assert!(auth.issue(name(), later).is_ok());
    assert!(auth.remaining(later) > 0);
}

#[test]
fn changing_host_requires_consent_and_logs_each_removal() {
    use crate::external::remote::instance::Instance;
    let auth = paired();
    let folder =
        crate::external::remote::folder::Folder::open(auth.home.path().join("remote")).unwrap();
    let instance = Instance::take(&folder).unwrap().unwrap();
    let file = DeviceFile::of_any_host(folder);
    assert!(file.accept(&instance, "other", None).is_err());
    assert_eq!(file.load().unwrap().len(), 1);
    file.accept(&instance, "other", Some("localhost")).unwrap();
    assert!(file.load().unwrap().is_empty());
    assert_eq!(file.host().unwrap(), "other");
    assert_eq!(fixture::events(&auth.home).last().unwrap().0, "locked out");
}

#[test]
fn a_new_pairing_code_leaves_sign_in_challenges_open() {
    let auth = paired();
    let challenge = start(&auth, "owner");
    auth.issue("Phone 2".parse().unwrap(), NOW).unwrap();
    verify(&auth, "owner", &challenge, 1).unwrap();
}
