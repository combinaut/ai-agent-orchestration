use crate::{
    external::remote::{
        agents::Collector, auth::Auth, clock, jobs::Jobs, pages, site::Site, store::Store, stream,
    },
    watchers::remote::{AgentsHub, POLL_INTERVAL, Source},
};
use std::{sync::Arc, time::Duration};

#[derive(Clone)]
pub(in crate::external::remote) struct App {
    pub(super) site: Arc<Site>,
    pub(in crate::external::remote) auth: Arc<Auth>,
    pub(super) jobs: Jobs,
    pub(in crate::external::remote) sessions: Store,
    pub(in crate::external::remote) agents: AgentsHub,
    pub(in crate::external::remote) stream_max: Duration,
}

impl App {
    pub(in crate::external::remote) fn new(site: Site, auth: Auth) -> Self {
        let source: Source = Arc::new(|now_utc| {
            let collector = Collector::from_env().ok_or_else(|| "missing HOME".to_owned())?;
            collector.collect(now_utc)
        });
        let agents = AgentsHub::start(
            source,
            Arc::new(pages::agents::fragment),
            POLL_INTERVAL,
            Arc::new(clock::since_1970),
        );
        Self::with_agents(site, auth, agents, stream::STREAM_MAX)
    }

    pub(in crate::external::remote) fn with_agents(
        site: Site,
        auth: Auth,
        agents: AgentsHub,
        stream_max: Duration,
    ) -> Self {
        if let Ok(paired) = auth.paired() {
            agents.set_paired(paired);
        }
        Self {
            site: Arc::new(site),
            auth: Arc::new(auth),
            jobs: Jobs::default(),
            sessions: Store::default(),
            agents,
            stream_max,
        }
    }

    /// Ends the sessions of devices that left, once per second.
    pub(in crate::external::remote) async fn follow_devices(self) {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            self.end_left_sessions();
        }
    }

    /// Changes nothing while the device file cannot be read; every request is refused then.
    fn end_left_sessions(&self) {
        let (Ok(paired), Ok(mut sessions)) = (self.auth.paired(), self.sessions.sessions()) else {
            return;
        };
        sessions.sweep(&paired, clock::now());
        self.agents.set_paired(paired);
    }
}
