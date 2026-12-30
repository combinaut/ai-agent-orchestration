use crate::external::remote;
use std::{io, process::ExitCode};

#[derive(clap::Args)]
pub(super) struct Options {
    /// Exact machine.tailnet.ts.net name for Tailscale Serve.
    #[arg(long, requires = "login")]
    host: Option<String>,
    /// Expected Tailscale-User-Login header.
    #[arg(long, requires = "host")]
    login: Option<String>,
    /// Loopback port (zero selects a free port).
    #[arg(long, default_value_t = 8765)]
    port: u16,
}

impl Options {
    pub(super) fn run(self) -> io::Result<ExitCode> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(2)
            .build()?;
        runtime.block_on(remote::serve(self.port, self.host.zip(self.login)))?;
        Ok(ExitCode::SUCCESS)
    }
}
