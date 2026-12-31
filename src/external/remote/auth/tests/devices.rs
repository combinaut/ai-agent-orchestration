use super::*;
use crate::external::remote::devices::{
    Error,
    tests::{device, remove},
};
use fixture::{file, log, paired_with_open_code};

#[test]
fn counter_must_advance_also_after_a_restart() {
    let mut auth = paired();
    for (counter, accepted) in [(5, true), (5, false), (6, true)] {
        let challenge = start(&auth, "owner");
        let result = verify(&auth, "owner", &challenge, counter);
        assert_eq!(result.is_ok(), accepted);
        auth = auth.restart();
    }
}

#[test]
fn passkey_without_counter_signs_in_again() {
    let auth = paired();
    for _ in 0..2 {
        let challenge = start(&auth, "owner");
        verify(&auth, "owner", &challenge, 0).unwrap();
    }
}

#[test]
fn older_of_two_open_sign_ins_is_refused() {
    let auth = paired();
    let older = start(&auth, "owner");
    let newer = start(&auth, "owner");
    verify(&auth, "owner", &newer, 2).unwrap();
    assert_eq!(verify(&auth, "owner", &older, 1), FORBIDDEN);
}

#[test]
fn device_locked_out_during_its_check_stays_out() {
    let auth = paired();
    let challenge = start(&auth, "owner");
    let credential: PublicKeyCredential = Phone::local(1).sign(&challenge, 1, VERIFIED);
    let (login, _) = auth.count_try("owner", &credential, NOW).unwrap();
    let result = auth.rp.finish_passkey_authentication(&credential, &login);
    remove(&auth.file, "Phone 1");
    assert_eq!(auth.accept(&result.unwrap()), Err(StatusCode::FORBIDDEN));
}

#[test]
fn lock_out_during_a_registration_check_keeps_the_new_device_out() {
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
    assert!(auth.file.load().unwrap().is_empty());
}

#[test]
fn lock_out_ends_open_challenges_and_the_code() {
    let (auth, code) = paired_with_open_code();
    auth.file.add(device(3), &[]).unwrap();
    let challenge = start(&auth, "owner");
    remove(&auth.file, "Phone 3");
    assert_eq!(verify(&auth, "owner", &challenge, 1), FORBIDDEN);
    assert_eq!(pair(&auth, &code, 2), FORBIDDEN);
    let challenge = start(&auth, "owner");
    verify(&auth, "owner", &challenge, 1).unwrap();
}

#[test]
fn paired_devices_sign_in_after_a_restart() {
    let (auth, code) = paired_with_open_code();
    pair(&auth, &code, 2).unwrap();
    let auth = auth.restart();
    let ids = [1, 2].map(|seed| {
        let challenge = start(&auth, "owner");
        let credential = Phone::local(seed).sign(&challenge, 1, VERIFIED);
        answer(&auth, "owner", credential).unwrap()
    });
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn an_unsaved_device_is_not_paired() {
    let home = tempfile::tempdir().unwrap();
    let (auth, code) = open(&home, Some("Phone 1"));
    let request = Request::Pair(code.unwrap());
    let options = options(auth.process("owner".into(), request, NOW).unwrap());
    std::fs::create_dir(home.path().join("remote/devices.json.tmp")).unwrap();
    let key = Phone::local(1).register(&options);
    let result = auth.process("owner".into(), Request::Register(key), NOW);
    assert_eq!(result, Err(StatusCode::SERVICE_UNAVAILABLE));
    assert_eq!(auth.process("owner".into(), Request::Login, NOW), FORBIDDEN);
}

#[test]
fn no_code_for_a_taken_name_or_a_ninth_device() {
    let first = paired();
    let add = |name: &str| {
        let name = Some(name.parse().unwrap());
        Auth::new(
            Phone::local(1).site(),
            file(&first.home),
            log(&first.home),
            name,
            NOW,
        )
        .map(drop)
    };
    assert!(matches!(add("phone 1"), Err(Error::Duplicate)));
    for seed in 2..=8 {
        add("New").unwrap();
        file(&first.home).add(device(seed), &[]).unwrap();
    }
    assert!(matches!(add("New"), Err(Error::Full)));
}
