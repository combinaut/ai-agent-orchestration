//! A software passkey for the tests.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use webauthn_rs::prelude::{Passkey, Url, Uuid, Webauthn, WebauthnBuilder};

pub(super) const PRESENT: u8 = 1;
pub(super) const VERIFIED: u8 = 5;
const ATTESTED: u8 = 0x40;

pub(super) struct Phone {
    pub(super) seed: u8,
    pub(super) rp: &'static str,
    pub(super) origin: &'static str,
}

impl Phone {
    pub(super) fn local(seed: u8) -> Self {
        Self {
            seed,
            rp: "localhost",
            origin: "http://localhost:8765",
        }
    }

    pub(super) fn site(&self) -> Webauthn {
        let url = Url::parse(self.origin).unwrap();
        let builder = WebauthnBuilder::new(self.rp, &url).unwrap();
        builder.build().unwrap()
    }

    pub(super) fn passkey(&self) -> Passkey {
        let site = self.site();
        let (options, state) = site
            .start_passkey_registration(Uuid::nil(), "phone", "Phone", None)
            .unwrap();
        let options = serde_json::to_value(options).unwrap();
        let credential = self.register(&options);
        site.finish_passkey_registration(&credential, &state)
            .unwrap()
    }

    fn id(&self) -> String {
        URL_SAFE_NO_PAD.encode([self.seed; 16])
    }

    fn key(&self) -> SigningKey {
        SigningKey::from_slice(&[self.seed; 32]).unwrap()
    }

    fn client(&self, kind: &str, challenge: &str) -> String {
        json!({"type": kind, "origin": self.origin, "challenge": challenge}).to_string()
    }

    fn data(&self, flags: u8, counter: u32) -> Vec<u8> {
        let mut data = Sha256::digest(self.rp.as_bytes()).to_vec();
        data.push(flags);
        data.extend(counter.to_be_bytes());
        data
    }

    fn wrap(&self, response: &Value) -> Value {
        json!({"id": self.id(), "rawId": self.id(), "type": "public-key", "response": response})
    }

    pub(super) fn register<T: DeserializeOwned>(&self, options: &Value) -> T {
        let point = self.key().verifying_key().to_sec1_point(false);
        let mut data = self.data(VERIFIED | ATTESTED, 0);
        data.extend([0; 16]);
        data.extend([0, 16]);
        data.extend([self.seed; 16]);
        data.extend([0xa5, 1, 2, 3, 0x26, 0x20, 1, 0x21, 0x58, 32]);
        data.extend(point.x().unwrap());
        data.extend([0x22, 0x58, 32]);
        data.extend(point.y().unwrap());
        let mut object = b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData\x58".to_vec();
        object.push(u8::try_from(data.len()).unwrap());
        object.extend(data);
        let client = self.client("webauthn.create", challenge(options));
        let response = json!({
            "clientDataJSON": URL_SAFE_NO_PAD.encode(client),
            "attestationObject": URL_SAFE_NO_PAD.encode(object),
        });
        serde_json::from_value(self.wrap(&response)).unwrap()
    }

    pub(super) fn sign<T: DeserializeOwned>(&self, challenge: &str, counter: u32, flags: u8) -> T {
        let client = self.client("webauthn.get", challenge);
        let data = self.data(flags, counter);
        let mut message = data.clone();
        message.extend(Sha256::digest(client.as_bytes()));
        let signature: Signature = self.key().sign(&message);
        let response = json!({
            "clientDataJSON": URL_SAFE_NO_PAD.encode(client),
            "authenticatorData": URL_SAFE_NO_PAD.encode(data),
            "signature": URL_SAFE_NO_PAD.encode(signature.to_der().as_bytes()),
        });
        serde_json::from_value(self.wrap(&response)).unwrap()
    }
}

pub(super) fn challenge(options: &Value) -> &str {
    options["publicKey"]["challenge"].as_str().unwrap()
}
