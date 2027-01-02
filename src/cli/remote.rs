use crate::{domain::remote::DeviceName, external::remote, paths::Paths};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
    process::ExitCode,
};

#[derive(clap::Subcommand)]
enum Action {
    /// Read one message from the owner’s device.
    Take { id: String },
    /// Keep sharing after closing the window and logging back in.
    On,
    /// Show the address, phones and last fault.
    Status,
    #[command(hide = true)]
    Background,
    #[command(hide = true)]
    RestartBackground,
    /// List the paired devices.
    Devices,
    /// Remove a device and end its sessions.
    LockOut {
        /// Name of the device.
        name: DeviceName,
    },
    /// Stop the server and end all sessions.
    Off,
    #[command(hide = true)]
    WatchRoute,
}

#[derive(clap::Args)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
pub(super) struct Options {
    #[command(subcommand)]
    action: Option<Action>,
    /// Open Remote in Herdr.
    #[arg(long,conflicts_with_all=["popup","local","port"])]
    open_popup: bool,
    /// Show the Remote popup.
    #[arg(long,conflicts_with_all=["local","port"])]
    popup: bool,
    /// Serve localhost without Tailscale.
    #[arg(long, hide = true)]
    local: bool,
    /// Make a pairing code for a new device with this name.
    #[arg(long, requires = "local", hide = true, value_name = "NAME")]
    add: Option<DeviceName>,
    /// Loopback port (zero selects a free port).
    #[arg(long, hide = true, default_value_t = 8765)]
    port: u16,
}

impl Options {
    pub(super) fn run(self) -> io::Result<ExitCode> {
        if (self.popup || self.open_popup)
            && std::env::var_os("HERDR_SOCKET_PATH").is_none_or(|s| s.is_empty())
        {
            return Err(io::Error::other("Open Remote inside Herdr."));
        }
        if self.open_popup {
            return Ok(super::open("remote"));
        }
        let paths = Paths::from_env().map_err(io::Error::other)?;
        self.dispatch(paths.orch.state("remote"))
    }

    fn dispatch(self, state: PathBuf) -> io::Result<ExitCode> {
        if !matches!(self.action, Some(Action::Take { .. } | Action::Off)) {
            remote::expire_uploads(&state);
        }
        match self.action {
            None if self.popup && super::interactive() => remote::panel(state)?,
            None if self.popup => {
                return Err(io::Error::other("Remote needs a terminal in Herdr."));
            }
            None => self.serve(state)?,
            Some(Action::On) => {
                remote::background::on(state, false)?;
                println!("Background sharing enabled. Check orch remote status.");
            }
            Some(Action::Status) => {
                println!("{}\nPhones:", remote::background::summary(state.clone())?);
                list(state)?;
            }
            Some(Action::Background) => remote::background::run(state)?,
            Some(Action::RestartBackground) => remote::background::on(state, true)?,
            Some(Action::Take { id }) => return take(state, &id),
            Some(Action::Devices) => list(state)?,
            Some(Action::LockOut { name }) => lock_out(state, &name)?,
            Some(Action::WatchRoute) => remote::watch()?,
            Some(Action::Off) => off(state)?,
        }
        Ok(ExitCode::SUCCESS)
    }

    fn serve(self, state: PathBuf) -> io::Result<()> {
        if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
            return Err(io::Error::other("orch remote needs a terminal"));
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(4)
            .build()?;
        if !self.local {
            if !io::stdout().is_terminal() {
                return Err(io::Error::other("orch remote needs a terminal"));
            }
            let result = remote::guide(state, &runtime, self.port);
            runtime.shutdown_background();
            return result;
        }
        let options = remote::Options {
            port: self.port,
            add: self.add,
            state,
        };
        let served = runtime.block_on(remote::serve(options));
        // A normal drop waits for blocking work.
        runtime.shutdown_background();
        served.map_err(io::Error::other)
    }
}

fn list(state: PathBuf) -> io::Result<()> {
    for device in remote::devices(state).map_err(io::Error::other)? {
        let (name, id) = (device.name.as_str(), device.id.uuid());
        println!("{name}  {id}  paired {}", device.paired);
    }
    Ok(())
}

fn lock_out(state: PathBuf, name: &DeviceName) -> io::Result<()> {
    remote::lock_out(state, name).map_err(|e| {
        let name = name.as_str();
        io::Error::other(format!(
            "{name} is NOT locked out: {e}. To end all sessions run: orch remote off"
        ))
    })?;
    println!("{} is locked out.", name.as_str());
    Ok(())
}

fn off(state: PathBuf) -> io::Result<()> {
    let (off, retained) = remote::off(state)?;
    if retained {
        println!("Files taken by agents stay for up to 24 hours after pickup.");
    }
    println!(
        "{}",
        match off {
            remote::Off::Already => "The server is off already.",
            remote::Off::Stopped => "The server is off. All sessions ended.",
            remote::Off::Killed => "The server did not answer and was killed. All sessions ended.",
        }
    );
    Ok(())
}

fn take(state: PathBuf, id: &str) -> io::Result<ExitCode> {
    let Some(words) = remote::take(state, id)? else {
        println!("No new message with this id.");
        return Ok(ExitCode::FAILURE);
    };
    println!("From the owner's phone:\n{words}");
    Ok(ExitCode::SUCCESS)
}
