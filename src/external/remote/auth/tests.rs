mod fixture;
mod limits;

use super::*;
use crate::external::remote::phone::{PRESENT, Phone, VERIFIED};
use crate::external::remote::{devices::tests::device, folder::Folder};
use fixture::{open, pair, paired, start};
use std::time::Duration;

fn verify(
    auth: &mut Auth,
    owner: &str,
    challenge: &str,
    counter: u32,
) -> Result<Value, StatusCode> {
    let response = Phone::local(1).sign(challenge, counter, VERIFIED);
    auth.process(owner.into(), Request::Verify(response))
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
fn repeated_counter_fails() {
    let mut auth = paired();
    for (counter, accepted) in [(5, true), (5, false), (6, true)] {
        let challenge = start(&mut auth, "owner");
        assert_eq!(
            verify(&mut auth, "owner", &challenge, counter).is_ok(),
            accepted
        );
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
fn invalid_origin_and_missing_user_verification_fail() {
    let mut auth = paired();
    for (origin, flags) in [
        ("https://other.example", VERIFIED),
        ("http://localhost:8765", PRESENT),
    ] {
        let challenge = start(&mut auth, "owner");
        let phone = Phone {
            origin,
            ..Phone::local(1)
        };
        let response = phone.sign(&challenge, 1, flags);
        assert_eq!(
            auth.process("owner".into(), Request::Verify(response)),
            Err(StatusCode::FORBIDDEN)
        );
    }
}

#[test]
fn expired_challenge_fails() {
    let mut auth = paired();
    let now = Instant::now();
    let options = auth.login("owner".into(), now).unwrap();
    let challenge = options["publicKey"]["challenge"].as_str().unwrap();
    let response: PublicKeyCredential = Phone::local(1).sign(challenge, 1, VERIFIED);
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
    let mut response: Box<PublicKeyCredential> = Phone::local(1).sign(&first, 1, VERIFIED);
    response.response.signature.clear();
    assert_eq!(
        auth.process("owner".into(), Request::Verify(response)),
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
    let home = tempfile::tempdir().unwrap();
    let (mut auth, code) = open(&home, Some("Phone 1"));
    let options = auth
        .process("owner".into(), Request::Pair(code.unwrap()))
        .unwrap();
    for (owner, accepted) in [("other", false), ("owner", true), ("owner", false)] {
        let key = Phone::local(1).register(&options);
        let result = auth.process(owner.into(), Request::Register(key));
        assert_eq!(result.is_ok(), accepted, "{owner}");
    }
}

#[test]
fn paired_devices_sign_in_after_a_restart() {
    let first = paired();
    let (mut auth, code) = open(&first.home, Some("Phone 2"));
    pair(&mut auth, &code.unwrap(), 2).unwrap();
    let (mut auth, code) = open(&first.home, None);
    assert!(code.is_none());
    for seed in [1, 2] {
        let challenge = start(&mut auth, "owner");
        let response = Phone::local(seed).sign(&challenge, 1, VERIFIED);
        auth.process("owner".into(), Request::Verify(response))
            .unwrap();
    }
}

#[test]
fn an_unsaved_device_is_not_paired() {
    let home = tempfile::tempdir().unwrap();
    let (mut auth, code) = open(&home, Some("Phone 1"));
    std::fs::create_dir_all(home.path().join("remote/devices.json/full")).unwrap();
    let refused = Err(StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(pair(&mut auth, &code.unwrap(), 1), refused);
    assert_eq!(
        auth.process("owner".into(), Request::Login),
        Err(StatusCode::FORBIDDEN)
    );
}

#[test]
fn no_code_for_a_taken_name_or_a_ninth_device() {
    let first = paired();
    let folder = || Folder::open(first.home.path().join("remote")).unwrap();
    let file = || DeviceFile::new(folder(), "localhost".into());
    let add = |name: &str| {
        let name = Some(name.parse().unwrap());
        Auth::new(Phone::local(1).site(), file(), name).map(|_| ())
    };
    assert!(matches!(add("phone 1"), Err(devices::Error::Duplicate)));
    for seed in 2..=8 {
        add("New").unwrap();
        file().add(device(seed)).unwrap();
    }
    assert!(matches!(add("New"), Err(devices::Error::Full)));
}
