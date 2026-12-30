use crate::domain::remote::{Pairing, Window};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, to_value};
use std::time::{Duration, Instant};
use webauthn_rs::prelude::{
    Passkey, PasskeyAuthentication, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential, Uuid, Webauthn,
};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Request {
    Pair(String),
    Register(Box<RegisterPublicKeyCredential>),
    Login,
    Verify(Box<PublicKeyCredential>),
}

enum Challenge {
    Register(PasskeyRegistration),
    Login(PasskeyAuthentication),
}

pub(super) struct Auth {
    rp: Webauthn,
    pairing: Pairing,
    key: Option<Passkey>,
    pending: Option<(String, Instant, Challenge)>,
    starts: Window,
    attempts: Window,
}

impl Auth {
    pub(super) fn new(rp: Webauthn, code: String) -> Self {
        Self {
            rp,
            pairing: Pairing::new(code, Instant::now()),
            key: None,
            pending: None,
            starts: Window::new(20, 60),
            attempts: Window::new(5, 900),
        }
    }

    pub(super) fn process(&mut self, csrf: String, request: Request) -> Result<Value, StatusCode> {
        let now = Instant::now();
        match request {
            Request::Pair(code) => {
                if !self.pairing.redeem(&code, now) {
                    return Err(StatusCode::FORBIDDEN);
                }
                let id =
                    Uuid::from_u128(getrandom::u64().map_err(|_| StatusCode::FORBIDDEN)?.into());
                let (options, state) = self
                    .rp
                    .start_passkey_registration(id, "hello", "Hello", None)
                    .map_err(|_| StatusCode::FORBIDDEN)?;
                self.pending = Some((csrf, now, Challenge::Register(state)));
                to_value(options).map_err(|_| StatusCode::FORBIDDEN)
            }
            Request::Register(credential) => {
                let Challenge::Register(state) = self.take(&csrf, now)? else {
                    return Err(StatusCode::FORBIDDEN);
                };
                let key = self
                    .rp
                    .finish_passkey_registration(&credential, &state)
                    .map_err(|_| StatusCode::FORBIDDEN)?;
                self.key = Some(key);
                Ok(Value::Null)
            }
            Request::Login => self.login(csrf, now),
            Request::Verify(response) => self.verify(&csrf, &response, now),
        }
    }

    fn login(&mut self, csrf: String, now: Instant) -> Result<Value, StatusCode> {
        let key = self.key.as_ref().ok_or(StatusCode::FORBIDDEN)?;
        if !self.starts.allow(now) {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let (options, state) = self
            .rp
            .start_passkey_authentication(std::slice::from_ref(key))
            .map_err(|_| StatusCode::FORBIDDEN)?;
        self.pending = Some((csrf, now, Challenge::Login(state)));
        to_value(options).map_err(|_| StatusCode::FORBIDDEN)
    }

    fn verify(
        &mut self,
        csrf: &str,
        response: &PublicKeyCredential,
        now: Instant,
    ) -> Result<Value, StatusCode> {
        let Challenge::Login(state) = self.take(csrf, now)? else {
            return Err(StatusCode::FORBIDDEN);
        };
        if !self.attempts.allow(now) {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let result = self
            .rp
            .finish_passkey_authentication(response, &state)
            .map_err(|_| StatusCode::FORBIDDEN)?;
        self.key
            .as_mut()
            .ok_or(StatusCode::FORBIDDEN)?
            .update_credential(&result);
        self.attempts = Window::new(5, 900);
        Ok(Value::Null)
    }

    fn take(&mut self, csrf: &str, now: Instant) -> Result<Challenge, StatusCode> {
        let (owner, start, _) = self.pending.as_ref().ok_or(StatusCode::FORBIDDEN)?;
        if owner != csrf || now.duration_since(*start) >= Duration::from_secs(60) {
            return Err(StatusCode::FORBIDDEN);
        }
        self.pending
            .take()
            .map(|(_, _, state)| state)
            .ok_or(StatusCode::FORBIDDEN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use webauthn_rs::prelude::{Url, WebauthnBuilder};

    fn pending() -> Auth {
        let url = Url::parse("http://localhost:8765").unwrap();
        let rp = WebauthnBuilder::new("localhost", &url)
            .unwrap()
            .build()
            .unwrap();
        let mut auth = Auth::new(rp, "code".into());
        auth.process("owner".into(), Request::Pair("code".into()))
            .unwrap();
        auth
    }

    #[test]
    fn sixth_failed_verification_is_rate_limited() {
        let mut auth = pending();
        auth.key = Some(
            serde_json::from_value(serde_json::json!({"cred": {
                "cred_id": "AQ", "counter": 0, "user_verified": true,
                "backup_eligible": false, "backup_state": false,
                "registration_policy": "required", "extensions": {},
                "attestation": {"data": "None", "metadata": "None"},
                "attestation_format": "none",
                "cred": {"type_": "ES256", "key": {"EC_EC2": {
                    "curve": "SECP256R1", "x": [0], "y": [0]
                }}}
            }}))
            .unwrap(),
        );
        let assertion: PublicKeyCredential = serde_json::from_value(serde_json::json!({
            "id": "AQ", "rawId": "AQ", "type": "public-key",
            "response": {"clientDataJSON": "AQ", "authenticatorData": "AQ", "signature": "AQ"}
        }))
        .unwrap();
        for expected in [403, 403, 403, 403, 403, 429] {
            auth.process("owner".into(), Request::Login).unwrap();
            let result = auth.process("owner".into(), Request::Verify(Box::new(assertion.clone())));
            assert_eq!(result.unwrap_err().as_u16(), expected);
        }
    }

    #[test]
    fn challenge_is_bound_to_its_browser() {
        let mut auth = pending();
        assert!(auth.take("other", Instant::now()).is_err());
        assert!(auth.take("owner", Instant::now()).is_ok());
    }

    #[test]
    fn challenge_is_single_use() {
        let mut auth = pending();
        assert!(auth.take("owner", Instant::now()).is_ok());
        assert!(auth.take("owner", Instant::now()).is_err());
    }

    #[test]
    fn expired_challenge_fails() {
        let mut auth = pending();
        assert!(
            auth.take("owner", Instant::now() + Duration::from_secs(60))
                .is_err()
        );
    }
}
