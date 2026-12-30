use super::*;
use crate::external::remote::phone::{Phone, challenge};
use webauthn_rs::prelude::{Url, WebauthnBuilder};

pub(super) fn paired() -> Auth {
    let url = Url::parse("http://localhost:8765").unwrap();
    let rp = WebauthnBuilder::new("localhost", &url)
        .unwrap()
        .build()
        .unwrap();
    let mut auth = Auth::new(rp, "code".into());
    let options = auth
        .process("pairing".into(), Request::Pair("code".into()))
        .unwrap();
    let key = Phone::local(1).register(&options);
    auth.process("pairing".into(), Request::Register(key))
        .unwrap();
    auth
}

pub(super) fn start(auth: &mut Auth, owner: &str) -> String {
    challenge(&auth.process(owner.into(), Request::Login).unwrap()).into()
}
