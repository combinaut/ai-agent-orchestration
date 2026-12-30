use super::{Auth, Challenge, challenges::SIGN_IN, refusal};
use crate::domain::remote::{DeviceId, Event, Try};
use axum::http::StatusCode;
use serde_json::{Value, to_value};
use std::time::Duration;
use webauthn_rs::prelude::{
    AuthenticationResult, Passkey, PasskeyAuthentication, PublicKeyCredential,
};

impl Auth {
    pub(super) fn login(&self, csrf: String, now: Duration) -> Result<Value, StatusCode> {
        let mut state = self.state()?;
        let keys: Vec<Passkey> = state.registry.keys().cloned().collect();
        if keys.is_empty() {
            return Err(StatusCode::FORBIDDEN);
        }
        if !state.pending.has_room(&csrf, now) || !state.starts.allow(now) {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let (mut options, login) = self
            .rp
            .start_passkey_authentication(&keys)
            .map_err(|_| StatusCode::FORBIDDEN)?;
        options.public_key.timeout = u32::try_from(SIGN_IN.as_millis()).ok();
        let challenge = &options.public_key.challenge;
        let login = Challenge::Login(login);
        state.pending.open(csrf, now, challenge, login);
        to_value(options).map_err(|_| StatusCode::FORBIDDEN)
    }

    /// Returns the device that signed in.
    pub(super) fn verify(
        &self,
        csrf: &str,
        response: &PublicKeyCredential,
        now: Duration,
    ) -> Result<DeviceId, StatusCode> {
        let (login, device) = self.count_try(csrf, response, now)?;
        let checked = self.rp.finish_passkey_authentication(response, &login);
        let accepted = checked
            .map_err(|_| StatusCode::FORBIDDEN)
            .and_then(|result| self.accept(&result));
        if accepted == Err(StatusCode::FORBIDDEN) {
            self.note(Event::SignInFailed(device));
        }
        accepted
    }

    pub(super) fn count_try(
        &self,
        csrf: &str,
        response: &PublicKeyCredential,
        now: Duration,
    ) -> Result<(PasskeyAuthentication, Option<DeviceId>), StatusCode> {
        let mut state = self.state()?;
        let client = &response.response.client_data_json;
        let Challenge::Login(login) = state.pending.take(csrf, now, client)? else {
            return Err(StatusCode::FORBIDDEN);
        };
        let mut devices = state.registry.devices.iter();
        let device = devices
            .find(|device| device.key.cred_id() == response.get_credential_id())
            .map(|device| device.id);
        let counted = state.tries.count(device, now);
        drop(state);
        if counted == Try::FirstRefused {
            self.note(Event::SignInPaused(device));
        }
        let allowed = counted == Try::Allowed;
        allowed
            .then_some((login, device))
            .ok_or(StatusCode::TOO_MANY_REQUESTS)
    }

    /// Reads the device file again, so a device that left during the check stays out.
    pub(super) fn accept(&self, result: &AuthenticationResult) -> Result<DeviceId, StatusCode> {
        let device = self.file.record(result).map_err(|e| refusal(&e))?;
        self.write(Event::SignedIn(device))?;
        self.state()?.tries.forget(device);
        Ok(device)
    }
}
