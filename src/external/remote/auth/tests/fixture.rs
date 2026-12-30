use super::*;
use crate::external::remote::{
    folder::Folder,
    phone::{Phone, challenge},
};
use std::ops::Deref;
use tempfile::TempDir;

pub(super) const NOW: Duration = Duration::from_secs(1000);

/// Sign-in state with its own state folder.
pub(super) struct Fixture {
    auth: Auth,
    pub(super) home: TempDir,
}

impl Fixture {
    pub(super) fn restart(self) -> Self {
        let (auth, _) = open(&self.home, None);
        Self { auth, ..self }
    }
}

impl Deref for Fixture {
    type Target = Auth;

    fn deref(&self) -> &Auth {
        &self.auth
    }
}

pub(super) fn file(home: &TempDir) -> DeviceFile {
    let folder = Folder::open(home.path().join("remote")).unwrap();
    DeviceFile::new(folder, "localhost".into())
}

pub(super) fn open(home: &TempDir, add: Option<&str>) -> (Auth, Option<String>) {
    let name = add.map(|name| name.parse().unwrap());
    let (auth, code) = Auth::new(Phone::local(1).site(), file(home), name, NOW).unwrap();
    (auth, code.map(|code| code.to_string()))
}

pub(super) fn options(reply: Reply) -> Value {
    let Reply::Json(value) = reply else {
        panic!("signed in")
    };
    value
}

pub(super) fn pair(auth: &Auth, code: &str, seed: u8) -> Result<Reply, StatusCode> {
    let request = Request::Pair(code.into());
    let options = options(auth.process("pairing".into(), request, NOW)?);
    let key = Phone::local(seed).register(&options);
    auth.process("pairing".into(), Request::Register(key), NOW)
}

pub(super) fn paired() -> Fixture {
    let home = tempfile::tempdir().unwrap();
    let (auth, code) = open(&home, Some("Phone 1"));
    pair(&auth, &code.unwrap(), 1).unwrap();
    Fixture { auth, home }
}

/// Phone 1 is paired, a code for phone 2 is open.
pub(super) fn paired_with_open_code() -> (Fixture, String) {
    let Fixture { home, .. } = paired();
    let (auth, code) = open(&home, Some("Phone 2"));
    (Fixture { auth, home }, code.unwrap())
}

pub(super) fn try_start(auth: &Auth, owner: &str, now: Duration) -> Result<String, StatusCode> {
    let reply = auth.process(owner.into(), Request::Login, now)?;
    Ok(challenge(&options(reply)).into())
}

pub(super) fn start(auth: &Auth, owner: &str) -> String {
    try_start(auth, owner, NOW).unwrap()
}
