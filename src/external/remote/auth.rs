use crate::domain::remote::{Pairing, Window};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, to_value};
use std::time::{Duration, Instant};
use webauthn_rs::prelude::{
    Passkey, PasskeyAuthentication, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential, Uuid, Webauthn,
};
use webauthn_rs_proto::CollectedClientData;

const MAX_PENDING: usize = 16;
const MAX_PER_BROWSER: usize = 4;
const LIFETIME: Duration = Duration::from_secs(60);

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

struct Pending {
    owner: String,
    started: Instant,
    challenge: Vec<u8>,
    state: Challenge,
}

pub(super) struct Auth {
    rp: Webauthn,
    pairing: Pairing,
    key: Option<Passkey>,
    pending: Vec<Pending>,
    starts: Window,
    attempts: Window,
}

impl Auth {
    pub(super) fn new(rp: Webauthn, code: String) -> Self {
        Self {
            rp,
            pairing: Pairing::new(code, Instant::now()),
            key: None,
            pending: Vec::new(),
            starts: Window::new(20, 60),
            attempts: Window::new(5, 900),
        }
    }

    pub(super) fn process(&mut self, csrf: String, request: Request) -> Result<Value, StatusCode> {
        let now = Instant::now();
        match request {
            Request::Pair(code) => self.pair(csrf, &code, now),
            Request::Register(credential) => {
                let Challenge::Register(state) =
                    self.take(&csrf, now, &credential.response.client_data_json)?
                else {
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

    fn pair(&mut self, csrf: String, code: &str, now: Instant) -> Result<Value, StatusCode> {
        if !self.pairing.redeem(code, now) {
            return Err(StatusCode::FORBIDDEN);
        }
        let id = Uuid::from_u128(getrandom::u64().map_err(|_| StatusCode::FORBIDDEN)?.into());
        let (options, state) = self
            .rp
            .start_passkey_registration(id, "hello", "Hello", None)
            .map_err(|_| StatusCode::FORBIDDEN)?;
        self.remember(
            csrf,
            now,
            &options.public_key.challenge,
            Challenge::Register(state),
        );
        to_value(options).map_err(|_| StatusCode::FORBIDDEN)
    }

    fn login(&mut self, csrf: String, now: Instant) -> Result<Value, StatusCode> {
        let key = self.key.as_ref().ok_or(StatusCode::FORBIDDEN)?;
        self.pending
            .retain(|entry| now.duration_since(entry.started) < LIFETIME);
        let open = self.pending.iter().filter(|entry| entry.owner == csrf);
        if open.count() >= MAX_PER_BROWSER
            || self.pending.len() >= MAX_PENDING
            || !self.starts.allow(now)
        {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let (options, state) = self
            .rp
            .start_passkey_authentication(std::slice::from_ref(key))
            .map_err(|_| StatusCode::FORBIDDEN)?;
        self.remember(
            csrf,
            now,
            &options.public_key.challenge,
            Challenge::Login(state),
        );
        to_value(options).map_err(|_| StatusCode::FORBIDDEN)
    }

    fn verify(
        &mut self,
        csrf: &str,
        response: &PublicKeyCredential,
        now: Instant,
    ) -> Result<Value, StatusCode> {
        let Challenge::Login(state) = self.take(csrf, now, &response.response.client_data_json)?
        else {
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

    fn remember(&mut self, owner: String, now: Instant, challenge: &[u8], state: Challenge) {
        self.pending.push(Pending {
            owner,
            started: now,
            challenge: challenge.to_vec(),
            state,
        });
    }

    fn take(
        &mut self,
        csrf: &str,
        now: Instant,
        client_data: &[u8],
    ) -> Result<Challenge, StatusCode> {
        let client: CollectedClientData =
            serde_json::from_slice(client_data).map_err(|_| StatusCode::FORBIDDEN)?;
        let index = self
            .pending
            .iter()
            .position(|entry| {
                entry.owner == csrf
                    && entry.challenge == client.challenge
                    && now.duration_since(entry.started) < LIFETIME
            })
            .ok_or(StatusCode::FORBIDDEN)?;
        Ok(self.pending.swap_remove(index).state)
    }
}

#[cfg(test)]
mod tests;
