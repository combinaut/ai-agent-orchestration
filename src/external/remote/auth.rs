mod challenges;
mod registration;

use super::devices::{self, Device, DeviceFile};
use crate::domain::remote::{Code, DeviceName, Pairing, Window};
use axum::http::StatusCode;
use challenges::{Challenge, Challenges};
use serde::Deserialize;
use serde_json::{Value, to_value};
use std::time::Instant;
use webauthn_rs::prelude::{Passkey, PublicKeyCredential, RegisterPublicKeyCredential, Webauthn};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Request {
    Pair(String),
    Register(Box<RegisterPublicKeyCredential>),
    Login,
    Verify(Box<PublicKeyCredential>),
}

pub(super) struct Auth {
    rp: Webauthn,
    pairing: Pairing,
    file: DeviceFile,
    devices: Vec<Device>,
    pending: Challenges,
    starts: Window,
    attempts: Window,
}

fn refusal(error: &devices::Error) -> StatusCode {
    match error {
        devices::Error::Full | devices::Error::Duplicate | devices::Error::TooLarge => {
            StatusCode::CONFLICT
        }
        devices::Error::Damaged(..) | devices::Error::Busy | devices::Error::Io(_) => {
            StatusCode::SERVICE_UNAVAILABLE
        }
    }
}

impl Auth {
    /// Makes no pairing code without a name.
    pub(super) fn new(
        rp: Webauthn,
        file: DeviceFile,
        name: Option<DeviceName>,
    ) -> Result<(Self, Option<Code>), devices::Error> {
        let devices = file.load()?;
        let open = name
            .map(|name| registration::new_code(&devices, name))
            .transpose()?;
        let code = open.as_ref().map(|(code, _)| code.clone());
        let auth = Self {
            rp,
            pairing: Pairing::new(open, Instant::now()),
            file,
            devices,
            pending: Challenges::default(),
            starts: Window::new(20, 60),
            attempts: Window::new(5, 900),
        };
        Ok((auth, code))
    }

    pub(super) fn process(&mut self, csrf: String, request: Request) -> Result<Value, StatusCode> {
        let now = Instant::now();
        match request {
            Request::Pair(code) => self.pair(csrf, &code, now),
            Request::Register(credential) => self.register(&csrf, &credential, now),
            Request::Login => self.login(csrf, now),
            Request::Verify(response) => self.verify(&csrf, &response, now),
        }
    }

    fn keys(&self) -> impl Iterator<Item = &Passkey> {
        self.devices.iter().map(|device| &device.key)
    }

    fn login(&mut self, csrf: String, now: Instant) -> Result<Value, StatusCode> {
        if self.devices.is_empty() {
            return Err(StatusCode::FORBIDDEN);
        }
        if !self.pending.has_room(&csrf, now) || !self.starts.allow(now) {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let keys: Vec<Passkey> = self.keys().cloned().collect();
        let (options, state) = self
            .rp
            .start_passkey_authentication(&keys)
            .map_err(|_| StatusCode::FORBIDDEN)?;
        self.pending.open(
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
        let Challenge::Login(state) =
            self.pending
                .take(csrf, now, &response.response.client_data_json)?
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
        self.devices
            .iter_mut()
            .find(|device| device.key.cred_id() == result.cred_id())
            .ok_or(StatusCode::FORBIDDEN)?
            .key
            .update_credential(&result);
        self.attempts = Window::new(5, 900);
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests;
