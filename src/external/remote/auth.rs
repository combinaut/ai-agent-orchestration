mod challenges;
mod registration;
mod registry;
mod sign_in;

use super::{
    devices::{self, DeviceFile, Listed},
    log::{Glance, Log},
};
use crate::domain::remote::{Code, DeviceId, DeviceName, Event, Pairing, Tries, Window};
use axum::http::StatusCode;
use challenges::{Challenge, Challenges};
use registry::Registry;
use serde::Deserialize;
use serde_json::Value;
use std::{
    sync::{Arc, Mutex, MutexGuard},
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

/// Checks of passkey answers and file changes run without the state lock.
pub(super) struct Auth {
    rp: Webauthn,
    pub(super) file: DeviceFile,
    pub(super) log: Arc<Log>,
    state: Mutex<State>,
    registered: Mutex<Option<DeviceId>>,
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
        Error::Rejected | Error::Unknown => StatusCode::FORBIDDEN,
        Error::Full | Error::Duplicate | Error::TooLarge => StatusCode::CONFLICT,
        Error::Damaged(..) | Error::Running | Error::Busy | Error::Log(_) | Error::Io(_) => {
            StatusCode::SERVICE_UNAVAILABLE
        }
    }
}

impl Auth {
    /// Makes no pairing code without a name.
    pub(super) fn new(
        rp: Webauthn,
        file: DeviceFile,
        log: Arc<Log>,
        name: Option<DeviceName>,
        now: Duration,
    ) -> Result<(Self, Option<Code>), devices::Error> {
        let mut registry = Registry::default();
        registry.refresh(&file)?;
        let open = name
            .map(|name| registration::new_code(&registry.devices, name))
            .transpose()?;
        log.write(Event::Started)?;
        if open.is_some() {
            log.write(Event::CodeMade)?;
        }
        let code = open.as_ref().map(|(code, _)| code.clone());
        let state = Mutex::new(State {
            pairing: Pairing::new(open, now),
            registry,
            pending: Challenges::default(),
            starts: Window::new(20, 60),
            tries: Tries::default(),
        });
        Ok((
            Self {
                rp,
                file,
                log,
                state,
                registered: Mutex::default(),
            },
            code,
        ))
    }

    pub(super) fn issue(&self, name: DeviceName, now: Duration) -> Result<Code, devices::Error> {
        let mut state = self.state().map_err(|_| devices::Error::Busy)?;
        let open = registration::new_code(&state.registry.devices, name)?;
        let code = open.0.clone();
        if !state.pairing.replace(open, now) {
            return Err(
                std::io::Error::other("Too many tries. Wait for the five minutes to end.").into(),
            );
        }
        state.pending.cancel_registration();
        if let Err(e) = self.log.write(Event::CodeMade) {
            state.pairing.close();
            return Err(e.into());
        }
        Ok(code)
    }

    pub(super) fn cancel_pairing(&self) -> Result<(), StatusCode> {
        let mut state = self.state()?;
        state.pairing.close();
        state.pending.cancel_registration();
        Ok(())
    }

    pub(super) fn just_registered(&self, id: DeviceId) -> bool {
        self.registered.lock().is_ok_and(|saved| *saved == Some(id))
    }

    pub(super) fn expired(&self, now: Duration) -> bool {
        self.state().is_ok_and(|state| state.pairing.expired(now))
    }
    pub(super) fn remaining(&self, now: Duration) -> u64 {
        self.state().map_or(0, |state| state.pairing.remaining(now))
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

    /// Ignores a failed write to the log.
    pub(super) fn note(&self, event: Event) {
        let _ = self.log.write(event);
    }

    /// Returns 503 when the event cannot be recorded.
    pub(super) fn write(&self, event: Event) -> Result<(), StatusCode> {
        let written = self.log.write(event);
        written.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
    }

    pub(super) fn paired(&self) -> Result<Vec<DeviceId>, StatusCode> {
        let state = self.state()?;
        Ok(state.registry.devices.iter().map(|one| one.id).collect())
    }

    pub(super) fn devices(&self) -> Result<Vec<Listed>, StatusCode> {
        let state = self.state()?;
        Ok(state.registry.devices.iter().map(Listed::from).collect())
    }

    /// Returns `None` when the log cannot be read.
    pub(super) fn glance(&self) -> Option<Glance> {
        self.log.read().ok()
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
