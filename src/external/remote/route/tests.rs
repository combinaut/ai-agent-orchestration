use super::*;
use serde_json::json;
use std::cell::RefCell;

const HOST: &str = "mac.demo.ts.net";
const OLD: &str = "http://127.0.0.1:3000";

#[test]
fn only_plain_private_proxies_are_replaceable() {
    let plain = json!({"TCP":{"443":{"HTTPS":true}},"Web":{"mac.demo.ts.net:443":{"Handlers":{"/":{"Proxy":OLD}}}}});
    assert_eq!(read(&plain, HOST).unwrap(), Route::Private(OLD.into()));
    for extra in [
        json!({"AllowFunnel":{"mac.demo.ts.net:443":true}}),
        json!({"Unknown":true}),
        json!({"Foreground":{"id":plain}}),
    ] {
        let mut bad = plain.clone();
        bad.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        assert!(read(&bad, HOST).is_err());
    }
    assert!(read(&plain, "other.demo.ts.net").is_err());
    assert_eq!(
        read(&json!({"Foreground":{"id":plain}}), HOST).unwrap(),
        Route::Live(OLD.into())
    );
    assert_eq!(read(&json!({}), HOST).unwrap(), Route::Free);
    assert_eq!(read(&json!(null), HOST).unwrap(), Route::Free);
    assert!(read(&json!({"TCP":{"443":{"HTTPS":true}}}), HOST).is_err());
}

struct Fake {
    route: RefCell<Route>,
    stuck: bool,
}
impl Control for Fake {
    type Guard = ();
    fn status(&self, _: &str) -> io::Result<Route> {
        Ok(self.route.borrow().clone())
    }
    fn off(&self) -> io::Result<()> {
        if !self.stuck {
            self.route.replace(Route::Free);
        }
        Ok(())
    }
    fn restore(&self, target: &str) -> io::Result<()> {
        self.route.replace(Route::Private(target.into()));
        Ok(())
    }
    fn start(&self, port: u16) -> io::Result<()> {
        self.route.replace(Route::Live(target(port)));
        Ok(())
    }
}

#[test]
fn consent_is_specific_and_recovery_preserves_an_intervening_change() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("state")).unwrap();
    let old = Route::Private(OLD.into());
    let fake = Fake {
        route: RefCell::new(old.clone()),
        stuck: false,
    };
    let error = open(&folder, &fake, HOST, 8765, &Route::Free).unwrap_err();
    assert!(error.to_string().contains("changed"), "{error}");
    assert_eq!(fake.status(HOST).unwrap(), old);
    open(&folder, &fake, HOST, 8765, &old).unwrap();
    assert_eq!(fake.status(HOST).unwrap(), Route::Live(target(8765)));
    fake.route.replace(Route::Private(target(4321)));
    let error = recover(&folder, &fake).unwrap_err().to_string();
    assert!(
        error.contains("Free") && error.contains("orch remote off"),
        "{error}"
    );
    assert_eq!(fake.status(HOST).unwrap(), Route::Private(target(4321)));
    fake.route.replace(Route::Private(target(8765)));
    recover(&folder, &fake).unwrap();
    assert_eq!(fake.status(HOST).unwrap(), old);
    assert!(folder.read(FILE, 4096).unwrap().is_none());
}

#[test]
fn a_proxy_still_present_after_off_blocks_serve() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("state")).unwrap();
    let old = Route::Private(target(9191));
    let fake = Fake {
        route: RefCell::new(old.clone()),
        stuck: true,
    };
    assert!(open(&folder, &fake, HOST, 8765, &old).is_err());
    assert_eq!(fake.status(HOST).unwrap(), old);
}
