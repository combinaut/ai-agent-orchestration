mod auth;
mod clock;
mod commands;
mod devices;
mod folder;
mod http;
mod instance;
mod jobs;
mod log;
mod login;
mod pages;
#[cfg(test)]
mod phone;
mod server;
mod sessions;
mod site;
mod stop;
mod store;

use crate::domain::remote::Code;
pub(crate) use commands::{devices, lock_out, off};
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
pub(crate) use guide::guide;
mod tailscale;
pub(crate) use tailscale::control::watch;

mod route;
