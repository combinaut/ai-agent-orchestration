use super::registration::Registration;
use axum::http::StatusCode;
use std::time::Duration;
use webauthn_rs::prelude::PasskeyAuthentication;
use webauthn_rs_proto::CollectedClientData;

const MAX_OPEN: usize = 16;
const MAX_PER_BROWSER: usize = 4;
const LIFETIME: Duration = Duration::from_secs(60);

pub(super) enum Challenge {
    Register(Registration),
    Login(PasskeyAuthentication),
}

struct Open {
    owner: String,
    started: Duration,
    challenge: Vec<u8>,
    state: Challenge,
}

/// The challenges that wait for an answer, each bound to one browser.
#[derive(Default)]
pub(super) struct Challenges(Vec<Open>);

impl Challenges {
    /// Drops expired challenges first.
    pub(super) fn has_room(&mut self, owner: &str, now: Duration) -> bool {
        self.0
            .retain(|entry| now.saturating_sub(entry.started) < LIFETIME);
        let own = self.0.iter().filter(|entry| entry.owner == owner);
        own.count() < MAX_PER_BROWSER && self.0.len() < MAX_OPEN
    }

    pub(super) fn cancel_registration(&mut self) {
        self.0
            .retain(|entry| matches!(entry.state, Challenge::Login(_)));
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn open(
        &mut self,
        owner: String,
        now: Duration,
        challenge: &[u8],
        state: Challenge,
    ) {
        self.0.push(Open {
            owner,
            started: now,
            challenge: challenge.to_vec(),
            state,
        });
    }

    pub(super) fn take(
        &mut self,
        owner: &str,
        now: Duration,
        client_data: &[u8],
    ) -> Result<Challenge, StatusCode> {
        let client: CollectedClientData =
            serde_json::from_slice(client_data).map_err(|_| StatusCode::FORBIDDEN)?;
        let index = self
            .0
            .iter()
            .position(|entry| {
                entry.owner == owner
                    && entry.challenge == client.challenge
                    && now.saturating_sub(entry.started) < LIFETIME
            })
            .ok_or(StatusCode::FORBIDDEN)?;
        Ok(self.0.swap_remove(index).state)
    }
}
