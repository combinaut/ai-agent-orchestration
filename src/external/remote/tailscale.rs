pub(super) mod control;
pub(super) mod process;
use super::site::Site;
use crate::domain::remote::steps::valid_name;
use serde_json::Value;
use std::io;
#[cfg(test)]
use std::time::Duration;

pub(super) struct Identity {
    pub host: String,
    pub login: String,
    pub phone: bool,
    pub https: bool,
}

pub(super) enum Status {
    Login,
    Ready(Identity),
}

fn unknown() -> io::Error {
    io::Error::other("Cannot read Tailscale status. Check Tailscale and try again.")
}

fn phone(peer: &Value, owner: u64) -> io::Result<bool> {
    let mut found = false;
    for device in peer.as_object().ok_or_else(unknown)?.values() {
        let os = device["OS"].as_str().ok_or_else(unknown)?;
        let online = device["Online"].as_bool().ok_or_else(unknown)?;
        let user = device["UserID"].as_u64().ok_or_else(unknown)?;
        found |= online && os.eq_ignore_ascii_case("ios") && user == owner;
    }
    Ok(found)
}

fn identity(data: &Value) -> io::Result<(String, String, u64)> {
    let me = &data["Self"];
    let owner = me["UserID"]
        .as_u64()
        .filter(|n| *n != 0)
        .ok_or_else(unknown)?;
    let host = me["DNSName"]
        .as_str()
        .and_then(|s| s.strip_suffix('.'))
        .ok_or_else(unknown)?;
    let login = data["User"][owner.to_string()]["LoginName"]
        .as_str()
        .ok_or_else(unknown)?;
    if !host.split('.').all(valid_name) || login.len() > 254 || login.chars().any(char::is_control)
    {
        return Err(unknown());
    }
    Site::new(0, Some((host.into(), login.into()))).map_err(|_| unknown())?;
    Ok((host.into(), login.into(), owner))
}

pub(super) fn parse(data: &Value) -> io::Result<Status> {
    match data["BackendState"].as_str() {
        Some("NeedsLogin") => return Ok(Status::Login),
        Some("Running") => {}
        Some("Stopped" | "Starting" | "NeedsMachineAuth") => {
            return Err(io::Error::other(
                "Open Tailscale on this Mac and connect, then try again.",
            ));
        }
        _ => return Err(unknown()),
    }
    let (host, login, owner) = identity(data)?;
    let phone = match data.get("Peer") {
        Some(Value::Null) => false,
        Some(peers) => phone(peers, owner)?,
        None => return Err(unknown()),
    };
    let https = match data.get("CertDomains") {
        Some(Value::Null) => false,
        Some(Value::Array(names)) if names.iter().all(Value::is_string) => {
            names.iter().any(|s| s == &host)
        }
        _ => return Err(unknown()),
    };
    Ok(Status::Ready(Identity {
        host,
        login,
        phone,
        https,
    }))
}

fn serve_config(bytes: &[u8]) -> io::Result<Value> {
    serde_json::from_slice::<Value>(bytes)
        .ok()
        .filter(|value| value.is_object() || value.is_null())
        .ok_or_else(|| {
            io::Error::other("Cannot read Tailscale Serve status. Check Tailscale and try again.")
        })
}

#[cfg(test)]
mod tests;
