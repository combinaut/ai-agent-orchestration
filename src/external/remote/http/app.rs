use crate::{
    domain::agents::name_format::NameFormat,
    external::{
        remote::{
            agents::Collector, auth::Auth, clock, jobs::Jobs, pages, site::Site, store::Store,
            stream, todo,
        },
        settings,
    },
    paths::Paths,
    watchers::remote::{AgentsHub, Collected, MultiSource, POLL_INTERVAL},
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

fn collect_all(readings: &mut todo::Readings, now_utc: u64) -> Collected {
    let Ok(paths) = Paths::from_env() else {
        return Collected {
            agents: Err("missing HOME".into()),
            todo: Err("missing HOME".into()),
        };
    };
    let values = settings::values().ok();
    let config = values
        .as_ref()
        .and_then(|v| Some((v, NameFormat::settings(v).ok()?)));
    let (agents, raw) = match config
        .as_ref()
        .map(|(values, _)| Collector::configured(&paths, values))
    {
        Some(collector) => match collector.collect_with_raw(now_utc, &mut readings.pane_checks) {
            Ok((snap, raw)) => (Ok(snap), Some(raw)),
            Err(err) => (Err(err), None),
        },
        None => (Err("Settings unavailable".into()), None),
    };
    let todo_snap = readings.collect(&paths, config, raw, now_utc);
    Collected {
        agents,
        todo: Ok(todo_snap),
    }
}

impl App {
    pub(in crate::external::remote) fn new(site: Site, auth: Auth) -> Self {
        let mut readings = todo::Readings::default();
        let source: MultiSource = Box::new(move |now| collect_all(&mut readings, now));
        let agents = AgentsHub::start_all(
            source,
            Arc::new(pages::agents::fragment),
            Arc::new(pages::todo::fragment),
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
