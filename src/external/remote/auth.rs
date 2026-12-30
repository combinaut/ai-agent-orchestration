mod challenges;
mod registration;
mod registry;
mod sign_in;

use super::devices::{self, DeviceFile};
use crate::domain::remote::{Code, DeviceId, DeviceName, Pairing, Tries, Window};
use axum::http::StatusCode;
use challenges::{Challenge, Challenges};
use registry::Registry;
use serde::Deserialize;
use serde_json::Value;
use std::{
    sync::{Mutex, MutexGuard},
    time::Duration,
};
use webauthn_rs::prelude::{PublicKeyCredential, RegisterPublicKeyCredential, Webauthn};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Request {
    Pair(String),
    Register(Box<RegisterPublicKeyCredential>),
    Login,
    Verify(Box<PublicKeyCredential>),
}

#[derive(Debug, PartialEq)]
pub(super) enum Reply {
    Json(Value),
    SignedIn(DeviceId),
}

/// Crypto and file changes run without the state lock.
pub(super) struct Auth {
    rp: Webauthn,
    file: DeviceFile,
    state: Mutex<State>,
}

struct State {
    pairing: Pairing,
    registry: Registry,
    pending: Challenges,
    starts: Window,
    tries: Tries,
}

fn refusal(error: &devices::Error) -> StatusCode {
    use devices::Error;
    match error {
        Error::Rejected => StatusCode::FORBIDDEN,
        Error::Full | Error::Duplicate | Error::TooLarge => StatusCode::CONFLICT,
        Error::Damaged(..) | Error::Busy | Error::Io(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}

impl Auth {
    /// Makes no pairing code without a name.
    pub(super) fn new(
        rp: Webauthn,
        file: DeviceFile,
        name: Option<DeviceName>,
        now: Duration,
    ) -> Result<(Self, Option<Code>), devices::Error> {
        let mut registry = Registry::default();
        registry.refresh(&file)?;
        let open = name
            .map(|name| registration::new_code(&registry.devices, name))
            .transpose()?;
        let code = open.as_ref().map(|(code, _)| code.clone());
        let state = Mutex::new(State {
            pairing: Pairing::new(open, now),
            registry,
            pending: Challenges::default(),
            starts: Window::new(20, 60),
            tries: Tries::default(),
        });
        Ok((Self { rp, file, state }, code))
    }

    pub(super) fn process(
        &self,
        csrf: String,
        request: Request,
        now: Duration,
    ) -> Result<Reply, StatusCode> {
        match request {
            Request::Pair(code) => self.pair(csrf, &code, now).map(Reply::Json),
            Request::Register(key) => self.register(&csrf, &key, now).map(Reply::Json),
            Request::Login => self.login(csrf, now).map(Reply::Json),
            Request::Verify(answer) => self.verify(&csrf, &answer, now).map(Reply::SignedIn),
        }
    }

    pub(super) fn is_paired(&self, device: DeviceId) -> Result<bool, StatusCode> {
        let state = self.state()?;
        Ok(state.registry.devices.iter().any(|one| one.id == device))
    }

    /// Fails while the device file cannot be read.
    pub(super) fn check(&self) -> Result<(), StatusCode> {
        self.state().map(drop)
    }

    /// Follows the device file. A device that left takes all open challenges and the code along.
    fn state(&self) -> Result<MutexGuard<'_, State>, StatusCode> {
        let unavailable = StatusCode::SERVICE_UNAVAILABLE;
        let mut state = self.state.lock().map_err(|_| unavailable)?;
        if state
            .registry
            .refresh(&self.file)
            .map_err(|_| unavailable)?
        {
            state.pending.clear();
            state.pairing.close();
        }
        Ok(state)
    }
}

#[cfg(test)]
mod tests;
