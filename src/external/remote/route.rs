use super::folder::Folder;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io;

pub(super) const FILE: &str = "route.json";

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Route {
    Free,
    Private(String),
    Live(String),
}

pub(super) trait Control {
    type Guard;
    fn status(&self, host: &str) -> io::Result<Route>;
    fn off(&self) -> io::Result<()>;
    fn restore(&self, target: &str) -> io::Result<()>;
    fn start(&self, port: u16) -> io::Result<Self::Guard>;
}

pub(super) fn target(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

fn plain(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let Some((host, port)) = rest.trim_end_matches('/').split_once(':') else {
        return false;
    };
    matches!(scheme, "http" | "https" | "https+insecure")
        && matches!(host, "127.0.0.1" | "localhost")
        && port
            .parse::<u16>()
            .is_ok_and(|n| n != 0 && port == n.to_string())
}

pub(super) fn unknown() -> io::Error {
    io::Error::other(crate::tui::remote::Problem::Unknown.text())
}

fn proxy(data: &Value, host: &str) -> io::Result<String> {
    let key = format!("{host}:443");
    let url = data["Web"][&key]["Handlers"]["/"]["Proxy"]
        .as_str()
        .filter(|s| plain(s))
        .ok_or_else(unknown)?;
    let expected =
        json!({"TCP":{"443":{"HTTPS":true}},"Web":{key:{"Handlers":{"/":{"Proxy":url}}}}});
    if data != &expected {
        return Err(unknown());
    }
    Ok(url.into())
}

fn check_sharing(data: &Value) -> io::Result<()> {
    if data["AllowFunnel"]
        .as_object()
        .is_some_and(|flags| flags.values().any(|v| v == true))
    {
        return Err(io::Error::other(
            "Tailscale Funnel is on. Turn off Funnel before retrying, or quit.",
        ));
    }
    if let Some(port) = data["TCP"].as_object().and_then(|ports| {
        ports
            .keys()
            .filter_map(|key| key.parse::<u16>().ok())
            .find(|port| *port != 443)
    }) {
        return Err(io::Error::other(format!(
            "Tailscale Serve also uses port {port}. Stop that service before retrying, or quit."
        )));
    }
    Ok(())
}

pub(super) fn read(data: &Value, host: &str) -> io::Result<Route> {
    if data.is_null() || data == &json!({}) {
        return Ok(Route::Free);
    }
    check_sharing(data)?;
    if let Some(children) = data.get("Foreground") {
        let children = children.as_object().ok_or_else(unknown)?;
        if children.len() != 1 || data.as_object().map(serde_json::Map::len) != Some(1) {
            return Err(unknown());
        }
        let config = children.values().next().ok_or_else(unknown)?;
        check_sharing(config)?;
        return proxy(config, host).map(Route::Live);
    }
    proxy(data, host).map(Route::Private)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    host: String,
    port: u16,
    previous: Option<String>,
}

pub(super) fn open<C: Control>(
    folder: &Folder,
    ctl: &C,
    host: &str,
    port: u16,
    approved: &Route,
) -> io::Result<C::Guard> {
    let previous = match approved {
        Route::Free => None,
        Route::Private(url) => Some(url.clone()),
        Route::Live(_) => return Err(unknown()),
    };
    if folder.read(FILE, 4096)?.is_some() || ctl.status(host)? != *approved {
        return Err(io::Error::other(
            "The route changed. Check Tailscale Serve and run orch remote again.",
        ));
    }
    let saved = Saved {
        host: host.into(),
        port,
        previous,
    };
    folder.replace(FILE, &serde_json::to_vec(&saved)?)?;
    if saved.previous.is_some() {
        ctl.off()?;
        if ctl.status(host)? != Route::Free {
            return Err(unknown());
        }
    }
    ctl.start(port)
}

fn previous(saved: Option<String>) -> io::Result<Route> {
    match saved {
        Some(url) if plain(&url) => Ok(Route::Private(url)),
        Some(_) => Err(unknown()),
        None => Ok(Route::Free),
    }
}

pub(super) fn recover(folder: &Folder, ctl: &impl Control) -> io::Result<()> {
    let Some(bytes) = folder.read(FILE, 4096)? else {
        return Ok(());
    };
    let saved: Saved = serde_json::from_slice(&bytes)?;
    let inspect = || ctl.status(&saved.host);
    let expected = previous(saved.previous)?;
    let mut current = inspect()?;
    if current == Route::Live(target(saved.port)) {
        std::thread::sleep(std::time::Duration::from_secs(2));
        current = inspect()?;
    }
    if current != expected && current == Route::Private(target(saved.port)) {
        let incomplete = || io::Error::other(crate::tui::remote::Problem::Off.text());
        ctl.off().map_err(|_| incomplete())?;
        current = inspect()?;
        if current == Route::Private(target(saved.port)) {
            return Err(incomplete());
        }
    }
    if current == Route::Free
        && let Route::Private(url) = &expected
    {
        ctl.restore(url)?;
        current = inspect()?;
    }
    if current != expected {
        return Err(conflict(current));
    }
    crate::external::publish::remove_if_exists(&folder.path(FILE))
}

fn conflict(current: Route) -> io::Error {
    let target = match current {
        Route::Private(url) | Route::Live(url) => url,
        Route::Free => "no proxy".into(),
    };
    io::Error::other(format!(
        "Route changed. Found {target}. Free this address in Tailscale Serve when safe, then run orch remote off to recover the saved route."
    ))
}

#[cfg(test)]
mod tests;
