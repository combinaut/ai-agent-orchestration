use super::*;
use crate::external::remote::devices::tests::remove;
use fixture::{break_log, events, paired_with_open_code};

const UNAVAILABLE: Result<Reply, StatusCode> = Err(StatusCode::SERVICE_UNAVAILABLE);

fn names(auth: &fixture::Fixture) -> Vec<String> {
    let events = events(&auth.home).into_iter();
    events.map(|(name, _)| name).collect()
}

fn fail(auth: &Auth) -> Result<Reply, StatusCode> {
    let mut wrong: PublicKeyCredential = Phone::local(1).sign(&start(auth, "owner"), 1, VERIFIED);
    wrong.response.signature.clear();
    answer(auth, "owner", wrong)
}

#[test]
fn pairing_and_sign_in_are_logged_without_secrets() {
    let (auth, code) = paired_with_open_code();
    assert_eq!(pair(&auth, "2222-2222", 2), FORBIDDEN);
    pair(&auth, &code, 2).unwrap();
    assert_eq!(fail(&auth), FORBIDDEN);
    verify(&auth, "owner", &start(&auth, "owner"), 1).unwrap();
    let ids = auth.paired().unwrap();
    let [first, second] = [0, 1].map(|n: usize| Some(ids[n].uuid().to_string()));
    let expected = [
        ("started", &None),
        ("code made", &None),
        ("paired", &first),
        ("started", &None),
        ("code made", &None),
        ("pairing failed", &None),
        ("paired", &second),
        ("sign-in failed", &first),
        ("signed in", &first),
    ];
    let expected = expected.map(|(name, device)| (name.to_owned(), device.clone()));
    assert_eq!(events(&auth.home), expected);
    let bytes = std::fs::read(auth.home.path().join("remote/log.db")).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    for secret in ["Phone", &code, &code.replace('-', "")] {
        assert!(!text.contains(secret));
    }
}

#[test]
fn broken_log_stops_pairing_and_sign_in() {
    let (auth, code) = paired_with_open_code();
    let challenge = start(&auth, "owner");
    break_log(&auth.home);
    assert_eq!(verify(&auth, "owner", &challenge, 1), UNAVAILABLE);
    assert_eq!(pair(&auth, &code, 2), UNAVAILABLE);
    assert_eq!(auth.paired().unwrap().len(), 1);
}

#[test]
fn paused_sign_in_is_logged_once() {
    let auth = paired();
    for _ in 0..9 {
        fail(&auth).unwrap_err();
    }
    let names = names(&auth);
    let count = |name| names.iter().filter(|one| *one == name).count();
    assert_eq!((count("sign-in failed"), count("sign-in paused")), (5, 1));
}

#[test]
fn codes_typed_without_an_open_code_leave_no_entry() {
    let auth = paired();
    let before = names(&auth);
    assert_eq!(pair(&auth, "2222-2222", 2), FORBIDDEN);
    assert_eq!(names(&auth), before);
}

#[test]
fn refused_registration_is_logged_as_failed() {
    let (auth, code) = paired_with_open_code();
    let options = options(
        auth.process("owner".into(), Request::Pair(code), NOW)
            .unwrap(),
    );
    let key: RegisterPublicKeyCredential = Phone::local(2).register(&options);
    let (registration, seen) = auth.take_registration("owner", &key, NOW).unwrap();
    let checked = auth
        .rp
        .finish_passkey_registration(&key, &registration.state);
    remove(&auth.file, "Phone 1");
    let saved = auth.save_device(registration, checked.unwrap(), &seen);
    assert_eq!(saved, Err(StatusCode::FORBIDDEN));
    assert_eq!(names(&auth).last().unwrap(), "pairing failed");
}
