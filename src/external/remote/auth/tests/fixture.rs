use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use serde_json::json;
use sha2::{Digest, Sha256};
use webauthn_rs::prelude::{Url, WebauthnBuilder};

fn signing_key() -> SigningKey {
    SigningKey::from_slice(&[1; 32]).unwrap()
}

pub(super) fn paired() -> Auth {
    let url = Url::parse("http://localhost:8765").unwrap();
    let rp = WebauthnBuilder::new("localhost", &url)
        .unwrap()
        .build()
        .unwrap();
    let mut auth = Auth::new(rp, "code".into());
    let point = signing_key().verifying_key().to_sec1_point(false);
    auth.key = Some(
        serde_json::from_value(json!({"cred": {
            "cred_id": "AQ", "counter": 0, "user_verified": true,
            "backup_eligible": false, "backup_state": false,
            "registration_policy": "required", "extensions": {},
            "attestation": {"data": "None", "metadata": "None"},
            "attestation_format": "none",
            "cred": {"type_": "ES256", "key": {"EC_EC2": {
                "curve": "SECP256R1", "x": point.x().unwrap(), "y": point.y().unwrap()
            }}}
        }}))
        .unwrap(),
    );
    auth
}

pub(super) fn start(auth: &mut Auth, owner: &str) -> String {
    auth.process(owner.into(), Request::Login).unwrap()["publicKey"]["challenge"]
        .as_str()
        .unwrap()
        .into()
}

pub(super) fn assertion(
    challenge: &str,
    counter: u32,
    origin: &str,
    flags: u8,
) -> PublicKeyCredential {
    let client = json!({"type":"webauthn.get", "origin":origin, "challenge":challenge}).to_string();
    let mut data = Sha256::digest(b"localhost").to_vec();
    data.push(flags);
    data.extend(counter.to_be_bytes());
    let mut message = data.clone();
    message.extend(Sha256::digest(client.as_bytes()));
    let signature: Signature = signing_key().sign(&message);
    serde_json::from_value(json!({
        "id": "AQ", "rawId": "AQ", "type": "public-key",
        "response": {
            "clientDataJSON": URL_SAFE_NO_PAD.encode(client),
            "authenticatorData": URL_SAFE_NO_PAD.encode(data),
            "signature": URL_SAFE_NO_PAD.encode(signature.to_der().as_bytes())
        }
    }))
    .unwrap()
}
