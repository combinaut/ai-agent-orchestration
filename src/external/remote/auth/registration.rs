use super::{Auth, Challenge, refusal};
use crate::{
    domain::remote::{Code, DeviceId, DeviceName, MAX_DEVICES},
    external::remote::{
        code,
        devices::{Device, Error},
        random,
    },
};
use axum::http::StatusCode;
use serde_json::{Value, to_value};
use std::time::{Instant, SystemTime};
use webauthn_rs::prelude::{CredentialID, PasskeyRegistration, RegisterPublicKeyCredential};

pub(super) struct Registration {
    id: DeviceId,
    name: DeviceName,
    state: PasskeyRegistration,
}

fn since_1970() -> u64 {
    let elapsed = SystemTime::UNIX_EPOCH.elapsed();
    elapsed.unwrap_or_default().as_secs()
}

pub(super) fn new_code(devices: &[Device], name: DeviceName) -> Result<(Code, DeviceName), Error> {
    if devices.len() >= MAX_DEVICES {
        return Err(Error::Full);
    }
    if devices.iter().any(|device| device.name.same(&name)) {
        return Err(Error::Duplicate);
    }
    Ok((code()?, name))
}

impl Auth {
    pub(super) fn pair(
        &mut self,
        csrf: String,
        typed: &str,
        now: Instant,
    ) -> Result<Value, StatusCode> {
        let name = self
            .pairing
            .redeem(typed, now)
            .ok_or(StatusCode::FORBIDDEN)?;
        let id = random().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let id = DeviceId::from_random(id);
        let known: Vec<CredentialID> = self.keys().map(|key| key.cred_id().clone()).collect();
        let (options, state) = self
            .rp
            .start_passkey_registration(id.uuid(), name.as_str(), name.as_str(), Some(known))
            .map_err(|_| StatusCode::FORBIDDEN)?;
        let challenge = Challenge::Register(Registration { id, name, state });
        self.pending
            .open(csrf, now, &options.public_key.challenge, challenge);
        to_value(options).map_err(|_| StatusCode::FORBIDDEN)
    }

    pub(super) fn register(
        &mut self,
        csrf: &str,
        credential: &RegisterPublicKeyCredential,
        now: Instant,
    ) -> Result<Value, StatusCode> {
        let Challenge::Register(Registration { id, name, state }) =
            self.pending
                .take(csrf, now, &credential.response.client_data_json)?
        else {
            return Err(StatusCode::FORBIDDEN);
        };
        let key = self
            .rp
            .finish_passkey_registration(credential, &state)
            .map_err(|_| StatusCode::FORBIDDEN)?;
        let device = Device {
            id,
            name,
            paired: since_1970(),
            key,
        };
        self.devices = self.file.add(device).map_err(|e| refusal(&e))?;
        Ok(Value::Null)
    }
}
