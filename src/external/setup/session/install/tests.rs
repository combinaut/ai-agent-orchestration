use super::*;
#[test]
fn failed_link_reports_source_and_destination() {
    let mut failures = Failures::default();
    let action = Action::Link("/dest".into(), "/src".into());
    let result = failures.record(&action, &Error::Probe("denied".into()));
    assert!(matches!(result,Err(Error::Probe(s)) if s=="link /dest -> /src: denied"));
}

#[test]
fn failed_retirement_blocks_removal_and_new_jobs() {
    let mut failures = Failures::default();
    let old = PathBuf::from("com.combinaut.coord-watcher-hog.plist");
    let new = PathBuf::from("orch.coord-watcher-hog.plist");
    let event = failures
        .record(&Action::Stop(old.clone()), &Error::Probe("stuck".into()))
        .unwrap();
    assert!(matches!(event,Event::Failed(s) if s.contains("not removed")));
    assert!(failures.skip(&Action::Write(old.clone())));
    assert!(failures.skip(&Action::Remove(old)));
    assert!(failures.skip(&Action::Register(new.clone())));
    assert!(failures.skip(&Action::Restart(new)));
    let revision = PathBuf::from(".registered-revision");
    assert!(failures.skip(&Action::Write(revision.clone())));
    assert!(!failures.skip(&Action::Remove(revision)));
}

#[test]
fn failed_registration_and_restart_preserve_revision() {
    for action in [
        Action::Register("unit".into()),
        Action::Restart("unit".into()),
    ] {
        let mut failures = Failures::default();
        assert!(matches!(
            failures.record(&action, &Error::Probe("failed".into())),
            Ok(Event::Failed(_))
        ));
        assert!(failures.skip(&Action::Write(".registered-revision".into())));
        assert!(!failures.skip(&Action::Register("other".into())));
    }
}
