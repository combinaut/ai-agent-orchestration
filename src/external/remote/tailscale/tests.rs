use super::*;
use serde_json::json;

#[test]
fn running_requires_complete_identity_phone_and_certificate_facts() {
    let mut data = json!({"BackendState":"Running","Self":{"DNSName":"mac.demo.ts.net.","UserID":3},"User":{"3":{"LoginName":"person@example.org"}},"Peer":{"p":{"UserID":3,"Online":true,"OS":"iOS"}},"CertDomains":["mac.demo.ts.net"]});
    let Status::Ready(id) = parse(&data).unwrap() else {
        panic!()
    };
    assert_eq!(id.host, "mac.demo.ts.net");
    assert_eq!(id.login, "person@example.org");
    assert!(id.phone);
    assert!(id.https);
    data["Peer"]["p"]["UserID"] = json!(2);
    data["CertDomains"] = json!(null);
    let Status::Ready(id) = parse(&data).unwrap() else {
        panic!()
    };
    assert!(!id.phone);
    assert!(!id.https);
    reject_incomplete(data);
}

fn reject_incomplete(mut data: Value) {
    for key in ["BackendState", "Self", "Peer", "User", "CertDomains"] {
        let mut changed = data.clone();
        changed.as_object_mut().unwrap().remove(key);
        assert!(parse(&changed).is_err(), "{key}");
    }
    data["Self"]["DNSName"] = json!("evil.org.");
    assert!(parse(&data).is_err());
    assert!(matches!(
        parse(&json!({"BackendState":"NeedsLogin"})),
        Ok(Status::Login)
    ));
    assert!(parse(&json!({"BackendState":"Unknown"})).is_err());
}

#[test]
fn hung_and_flooding_children_are_stopped() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let fake = home.path().join("tailscale");
    for body in ["exec /bin/sleep 30", "/usr/bin/yes", "echo ok"] {
        std::fs::write(&fake, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut cmd = std::process::Command::new(&fake);
        cmd.env_clear()
            .env("HOME", home.path())
            .env("PATH", home.path());
        let start = std::time::Instant::now();
        let result = process::capture(cmd, Duration::from_millis(500));
        assert_eq!(result.is_ok(), body == "echo ok");
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
