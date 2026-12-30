use super::*;
use crate::external::remote::{
    folder::Folder,
    phone::{Phone, challenge},
};
use std::ops::{Deref, DerefMut};
use tempfile::TempDir;

/// Sign-in state with its own state folder.
pub(super) struct Fixture {
    auth: Auth,
    pub(super) home: TempDir,
}

impl Deref for Fixture {
    type Target = Auth;

    fn deref(&self) -> &Auth {
        &self.auth
    }
}

impl DerefMut for Fixture {
    fn deref_mut(&mut self) -> &mut Auth {
        &mut self.auth
    }
}

pub(super) fn open(home: &TempDir, add: Option<&str>) -> (Auth, Option<String>) {
    let folder = Folder::open(home.path().join("remote")).unwrap();
    let file = DeviceFile::new(folder, "localhost".into());
    let name = add.map(|name| name.parse().unwrap());
    let (auth, code) = Auth::new(Phone::local(1).site(), file, name).unwrap();
    (auth, code.map(|code| code.to_string()))
}

pub(super) fn pair(auth: &mut Auth, code: &str, seed: u8) -> Result<Value, StatusCode> {
    let options = auth.process("pairing".into(), Request::Pair(code.into()))?;
    let key = Phone::local(seed).register(&options);
    auth.process("pairing".into(), Request::Register(key))
}

pub(super) fn paired() -> Fixture {
    let home = tempfile::tempdir().unwrap();
    let (mut auth, code) = open(&home, Some("Phone 1"));
    pair(&mut auth, &code.unwrap(), 1).unwrap();
    Fixture { auth, home }
}

pub(super) fn start(auth: &mut Auth, owner: &str) -> String {
    challenge(&auth.process(owner.into(), Request::Login).unwrap()).into()
}
