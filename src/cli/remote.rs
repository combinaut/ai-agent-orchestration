use crate::{domain::remote::DeviceName, external::remote, paths::Paths};
use std::{io, process::ExitCode};

#[derive(clap::Args)]
pub(super) struct Options {
    /// Exact machine.tailnet.ts.net name for Tailscale Serve.
    #[arg(long, requires = "login", required_unless_present = "local")]
    host: Option<String>,
    /// Expected Tailscale-User-Login header.
    #[arg(long, requires = "host")]
    login: Option<String>,
    /// Serve localhost without Tailscale.
    #[arg(long, hide = true, conflicts_with = "host")]
    local: bool,
    /// Make a pairing code for a new device with this name.
    #[arg(long, value_name = "NAME")]
    add: Option<DeviceName>,
    /// Loopback port (zero selects a free port).
    #[arg(long, default_value_t = 8765)]
    port: u16,
}

impl Options {
    pub(super) fn run(self) -> io::Result<ExitCode> {
        let paths = Paths::from_env().map_err(io::Error::other)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(2)
            .build()?;
        let options = remote::Options {
            port: self.port,
            serve: self.host.zip(self.login),
            add: self.add,
            state: paths.orch.state("remote"),
        };
        runtime
            .block_on(remote::serve(options))
            .map_err(io::Error::other)?;
        Ok(ExitCode::SUCCESS)
    }
}
