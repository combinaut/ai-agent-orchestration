use crate::{
    domain::{agents::name_format::NameFormat, settings::Values},
    external::{
        remote::{
            agents::Collector, auth::Auth, clock, jobs::Jobs, machine, pages, prs, site::Site,
            store::Store, stream, todo,
        },
        settings,
    },
    paths::Paths,
    watchers::remote::{AgentsHub, Collected, MultiSource, POLL_INTERVAL, Renderers},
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

#[derive(Default)]
struct Readings {
    todo: todo::Readings,
    prs: prs::Readings,
    machine: machine::Readings,
}
fn collect_all(readings: &mut Readings, now_utc: u64, include_medium: bool) -> Collected {
    let Ok(paths) = Paths::from_env() else {
        return Collected {
            agents: Err("missing HOME".into()),
            todo: Err("missing HOME".into()),
            prs: include_medium.then_some(Err(("Home folder", now_utc))),
            machine: include_medium.then_some(Err(("Home folder", now_utc))),
        };
    };
    let values = settings::values().unwrap_or_else(|_| Values::default());
    let format = NameFormat::settings(&values).unwrap_or_default();
    let (agents, raw) = match Collector::from_env() {
        Some(collector) => match collector.collect_with_raw(now_utc) {
            Ok((snap, raw)) => (Ok(snap), Some(raw)),
            Err(err) => (Err(err), None),
        },
        None => (Err("missing HOME".into()), None),
    };
    let todo_snap = readings
        .todo
        .collect(&paths, &values, &format, raw, now_utc);
    let prs_snap = include_medium.then(|| Ok(readings.prs.collect(&paths, &values, now_utc)));
    let machine_snap =
        include_medium.then(|| Ok(readings.machine.collect(&paths, &values, now_utc)));
    Collected {
        agents,
        todo: Ok(todo_snap),
        prs: prs_snap,
        machine: machine_snap,
    }
}

impl App {
    pub(in crate::external::remote) fn new(site: Site, auth: Auth) -> Self {
        let mut readings = Readings::default();
        let source: MultiSource =
            Box::new(move |now, medium| collect_all(&mut readings, now, medium));
        let renderers = Renderers {
            agents: Arc::new(pages::agents::fragment),
            todo: Arc::new(pages::todo::fragment),
            prs: Arc::new(pages::prs::fragment),
            machine: Arc::new(pages::machine::fragment),
        };
        let agents = AgentsHub::start_all(
            source,
            renderers,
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
