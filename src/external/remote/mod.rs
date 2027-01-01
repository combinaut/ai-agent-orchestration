pub(crate) mod agents;
mod auth;
mod chat;
mod clock;
mod commands;
mod devices;
mod folder;
mod http;
mod instance;
mod jobs;
mod kept;
mod log;
mod login;
pub(crate) mod machine;
pub(crate) mod peers;
#[cfg(test)]
mod phone;
pub(crate) mod prs;
mod reading;
mod safety;
mod server;
mod sessions;
mod site;
mod stop;
mod store;
mod stream;
pub(crate) mod todo;

use crate::domain::remote::Code;
pub(crate) use commands::{devices, expire_uploads, lock_out, off, take};
pub(crate) use instance::Off;
pub(crate) use server::{Options, serve};
use std::io;

fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| io::Error::other("random source unavailable"))?;
    Ok(bytes)
}

fn secret() -> io::Result<String> {
    random::<16>().map(hex::encode)
}

fn code() -> io::Result<Code> {
    loop {
        if let Some(code) = Code::from_random(&random::<16>()?) {
            return Ok(code);
        }
    }
}

mod guide;
pub(crate) use guide::{guide, panel};
mod tailscale;
pub(crate) use tailscale::control::watch;

pub(crate) mod background;
mod route;
