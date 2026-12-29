use std::{env, fs, path::PathBuf, sync::RwLock};
use toml::Table;

mod palette;
pub(super) use palette::Palette;
use palette::{auto_switch, configured};

struct State {
    enabled: bool,
    auto: bool,
    config: Option<Table>,
    mode: Option<&'static str>,
    palette: Option<Palette>,
}

impl State {
    const fn disabled() -> Self {
        Self {
            enabled: false,
            auto: false,
            config: None,
            mode: None,
            palette: None,
        }
    }

    fn update_mode(&mut self, mode: &'static str) -> bool {
        if !self.enabled || !self.auto || self.mode == Some(mode) {
            return false;
        }
        self.mode = Some(mode);
        self.palette = Some(configured(self.config.as_ref(), Some(mode)));
        true
    }
}

static STATE: RwLock<State> = RwLock::new(State::disabled());

pub(super) fn palette() -> Option<Palette> {
    STATE.read().ok().and_then(|state| state.palette)
}

pub(in crate::tui) fn initialize(input: &mut crate::tui::window::Input) {
    if cfg!(test) || env::var_os("HERDR_SOCKET_PATH").is_none() {
        store(State::disabled());
        return;
    }
    let config: Option<Table> = config_path()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| toml::from_str(&text).ok());
    let auto = config.as_ref().is_some_and(|c| auto_switch(c.get("theme")));
    let mode = auto.then(|| input.watch_scheme()).flatten();
    let palette = Some(configured(config.as_ref(), mode));
    store(State {
        enabled: true,
        auto,
        config,
        mode,
        palette,
    });
}

pub(in crate::tui) fn apply_mode(mode: &'static str) -> bool {
    STATE.write().is_ok_and(|mut state| state.update_mode(mode))
}

fn store(next: State) {
    if let Ok(mut state) = STATE.write() {
        *state = next;
    }
}

fn config_path() -> Option<PathBuf> {
    if let Some(path) = env::var_os("HERDR_CONFIG_PATH") {
        return Some(path.into());
    }
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            crate::external::paths::Paths::from_env()
                .ok()
                .map(|paths| paths.claude.home().join(".config"))
        })?;
    Some(root.join("herdr/config.toml"))
}

#[cfg(test)]
mod tests;
