use super::*;

#[test]
fn setup_resumes_at_the_first_unfinished_step() {
    let mut facts = Facts::default();
    assert_eq!(facts.next(), Step::Install);
    facts.mac = Mac::Login;
    assert_eq!(facts.next(), Step::Login);
    facts.mac = Mac::Ready;
    assert_eq!(facts.next(), Step::Phone);
    facts.phone = true;
    assert_eq!(facts.next(), Step::Name);
    facts.name = Name::Changed;
    assert_eq!(facts.next(), Step::Forget);
    facts.name = Name::Accepted;
    assert_eq!(facts.next(), Step::Https);
    facts.https = true;
    assert_eq!(facts.next(), Step::Route);
}

#[test]
fn only_dns_labels_can_be_new_names() {
    for bad in ["", "-flag", "x-", "x.y", "A", "a b", &"x".repeat(64)] {
        assert!(!valid_name(bad));
    }
    assert!(valid_name("office-2"));
}
