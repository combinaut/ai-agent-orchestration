mod auth;
mod http;
#[cfg(test)]
mod phone;
mod server;
mod site;
mod store;

pub(crate) use server::serve;
use std::io;

fn secret() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map(|()| hex::encode(bytes))
        .map_err(|_| io::Error::other("random source unavailable"))
}
