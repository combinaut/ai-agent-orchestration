use crate::{
    Provider, Quota, Response,
    domain::settings::avoidance,
    external::popup::{lock, now},
};
use serde_json::Value;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

pub(crate) struct Alert {
    socket: String,
    path: PathBuf,
    pub data: Value,
    pub reset: f64,
}

pub(crate) fn avoided(path: &Path, providers: &[Provider]) -> Vec<(Provider, f64)> {
    let state = super::read(path).unwrap_or_default();
    providers
        .iter()
        .filter_map(|&p| Some((p, avoidance(&state, p.name(), now())?)))
        .collect()
}

impl Alert {
    pub(crate) fn current(path: PathBuf) -> Option<Self> {
        let socket = env::var("HERDR_SOCKET_PATH").ok()?;
        let data = super::read(&path)?.get("active")?.get(&socket)?.clone();
        let reset = data["reset"].as_f64()?;
        data["key"].as_str()?;
        for field in ["at", "left", "remaining"] {
            data[field].as_f64()?;
        }
        Provider::ALL
            .into_iter()
            .find(|p| data["provider"] == p.name())?;
        (reset > now()).then_some(Self {
            socket,
            path,
            data,
            reset,
        })
    }

    pub(crate) fn lost(&self) -> bool {
        super::read(&self.path).is_some_and(|state| state["active"][&self.socket] != self.data)
    }

    pub(crate) fn suggestion(&self) -> Option<Provider> {
        let target = Provider::ALL
            .into_iter()
            .find(|p| self.data["suggestion"] == p.name())?;
        (!avoided(&self.path, &Provider::ALL)
            .iter()
            .any(|(p, _)| *p == target))
        .then_some(target)
    }

    pub(crate) fn update(&self, choice: Option<Response>) -> io::Result<bool> {
        let _guard = claim_lock(&self.path.with_extension("lock"))?;
        let mut state: Value = serde_json::from_slice(&fs::read(&self.path)?)?;
        let changed = match choice {
            None => Quota::claim(&mut state, &self.socket, &self.data, now()),
            Some(action) => Quota::respond(&mut state, &self.socket, &self.data, action, now()),
        };
        if changed {
            crate::external::publish::replace_synced(
                &self.path.with_file_name("."),
                &self.path,
                &serde_json::to_vec(&state)?,
            )?;
        }
        Ok(changed)
    }
}

fn claim_lock(path: &Path) -> io::Result<fs::File> {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match lock(path) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            result => return result,
        }
    }
}
