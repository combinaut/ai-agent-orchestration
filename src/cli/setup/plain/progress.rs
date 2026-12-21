use super::{Error, Facts, Write, io, stages};
pub(super) const STEPS: [&str; 5] = [
    "Link shared files",
    "Update settings",
    "Set up the environment",
    "Set up background services",
    "Update agent rules",
];

pub(super) struct Progress {
    pub(super) enabled: bool,
    pub(super) step: usize,
    pub(super) failed: bool,
    remaining: usize,
    sizes: [usize; 5],
}

impl Progress {
    pub(super) fn begin(facts: &Facts, out: &mut impl Write) -> Result<Self, Error> {
        let enabled =
            !facts.links_only && std::env::var("ORCH_INSTALL_PROGRESS").as_deref() == Ok("1");
        let sizes = stages(facts).map(|v| v.len());
        if enabled {
            for name in STEPS {
                writeln!(out, "@step plan {name}")?;
            }
            writeln!(out, "@step running {}", STEPS[0])?;
        }
        Ok(Self {
            enabled,
            failed: false,
            step: 0,
            remaining: sizes[0],
            sizes,
        })
    }
    pub(super) fn advance(&mut self, out: &mut impl Write) -> io::Result<()> {
        if !self.enabled {
            return Ok(());
        }
        while self.remaining == 0 && self.step + 1 < STEPS.len() {
            let state = if self.failed { "failed" } else { "done" };
            writeln!(out, "@step {state} {}", STEPS[self.step])?;
            self.failed = false;
            self.step += 1;
            self.remaining = self.sizes[self.step];
            writeln!(out, "@step running {}", STEPS[self.step])?;
        }
        self.remaining = self.remaining.saturating_sub(1);
        Ok(())
    }
}
