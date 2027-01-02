mod mailbox;
use crate::{
    domain::{agents::name_format::NameFormat, remote::Stay},
    external::{
        remote::{
            agents::Collector, auth::Auth, clock, jobs::Jobs, machine, prs, site::Site,
            store::Store, stream, todo,
        },
        settings,
    },
    paths::Paths,
    watchers::remote::{AgentsHub, Collected, MultiSource, POLL_INTERVAL},
};
use axum::http::StatusCode;
use std::{io, sync::Arc, time::Duration};

#[derive(Clone)]
pub(in crate::external::remote) struct App {
    pub(super) progress: Arc<std::sync::Mutex<super::Progress>>,
    pub(in crate::external::remote) site: Arc<Site>,
    pub(in crate::external::remote) auth: Arc<Auth>,
    pub(super) jobs: Jobs,
    pub(super) rates: Arc<std::sync::Mutex<super::visits::message::Rates>>,
    pub(in crate::external::remote) sessions: Store,
    pub(in crate::external::remote) agents: AgentsHub,
    pub(in crate::external::remote) chat: crate::external::remote::chat::Hub,
    pub(in crate::external::remote) stream_max: Duration,
}

#[derive(Default)]
struct Readings {
    chat: crate::external::remote::chat::Hub,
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
    let values = settings::values().ok();
    let config = values
        .as_ref()
        .and_then(|v| Some((v, NameFormat::settings(v).ok()?)));
    let settings = config.as_ref().map(|(v, _)| *v);
    let (agents, raw) = collect_agents(&paths, settings, now_utc, readings);
    if agents.is_err() {
        readings.chat.clear();
    }
    let todo = readings.todo.collect(&paths, config, raw, now_utc);
    let settings = settings.ok_or_else(|| readings.todo.settings_error(now_utc));
    let prs = include_medium.then(|| {
        settings.map(|values| {
            let mut snap = readings.prs.collect(&paths, values, now_utc);
            readings.todo.resolve_owners(&mut snap);
            snap
        })
    });
    let machine = include_medium
        .then(|| settings.map(|values| readings.machine.collect(&paths, values, now_utc)));
    Collected {
        agents,
        todo: Ok(todo),
        prs,
        machine,
    }
}

impl App {
    pub(in crate::external::remote) fn new(site: Site, auth: Auth, sessions: Store) -> Self {
        let mut readings = Readings::default();
        let chat = readings.chat.clone();
        let source: MultiSource =
            Box::new(move |now, medium| collect_all(&mut readings, now, medium));
        let agents = AgentsHub::start_all(source, POLL_INTERVAL, Arc::new(clock::since_1970));
        Self {
            sessions,
            chat,
            ..Self::with_agents(site, auth, agents, stream::STREAM_MAX)
        }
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
            progress: Arc::default(),
            chat: crate::external::remote::chat::Hub::default(),
            site: Arc::new(site),
            auth: Arc::new(auth),
            jobs: Jobs::default(),
            rates: Arc::default(),
            sessions: Store::default(),
            agents,
            stream_max,
        }
    }

    /// Follows the paired devices and the setting once per second, and keeps the file up to date.
    pub(in crate::external::remote) async fn follow(self, stay: impl Fn() -> Option<Stay>) {
        let app = self.clone();
        let mut inbox = mailbox::Mailbox::default();
        let worker = crate::watchers::remote::mailbox::start(move || inbox.tick(&app));
        let _stop = mailbox_started(worker, io::stderr());
        tokio::select! {()=self.chat.follow(self.auth.clone(),self.sessions.clone())=>(),()=self.sessions_loop(stay)=>()}
    }
    async fn sessions_loop(&self, stay: impl Fn() -> Option<Stay>) {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            self.follow_stay(stay());
            self.end_left_sessions();
            self.keep_sessions().await;
        }
    }

    /// The last known time counts while the settings cannot be read.
    fn follow_stay(&self, stay: Option<Stay>) {
        if let (Some(stay), Ok(mut sessions)) = (stay, self.sessions.sessions()) {
            sessions.set_stay(stay);
        }
    }

    async fn keep_sessions(&self) {
        if self.sessions.sessions().is_ok_and(|all| all.is_changed()) {
            let store = self.sessions.clone();
            let _ = self.jobs.run_later(move || store.keep()).await;
        }
    }

    pub(in crate::external::remote) fn stay(&self) -> Result<Stay, StatusCode> {
        let sessions = self.sessions.sessions();
        let sessions = sessions.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        Ok(sessions.stay())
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

fn collect_agents(
    paths: &Paths,
    values: Option<&crate::domain::settings::Values>,
    now: u64,
    readings: &mut Readings,
) -> (
    Result<crate::domain::remote::agents::AgentsSnapshot, String>,
    Option<todo::Live>,
) {
    let Some(mut collector) = values.map(|values| Collector::configured(paths, values)) else {
        return (Err("Settings unavailable".into()), None);
    };
    collector.chat = Some(readings.chat.clone());
    match collector.collect_with_raw(now, &mut readings.todo.pane_checks) {
        Ok((snap, raw)) => (Ok(snap), Some(raw)),
        Err(err) => (Err(err), None),
    }
}

#[cfg(test)]
impl App {
    pub(in crate::external::remote) fn jobs_full(&self) -> bool {
        self.jobs.full()
    }
}

fn mailbox_started<T>(worker: io::Result<T>, mut faults: impl io::Write) -> Option<T> {
    if let Err(error) = &worker {
        let _ = writeln!(
            faults,
            "orch: cannot start mailbox ({error}), restart to deliver queued messages"
        );
    }
    worker.ok()
}

#[test]
fn a_failed_mailbox_start_reports_the_cause_and_recovery() {
    let mut faults = Vec::new();
    let failure = io::Error::other("no threads");
    assert!(mailbox_started::<()>(Err(failure), &mut faults).is_none());
    let text = String::from_utf8(faults).unwrap();
    assert!(text.contains("mailbox") && text.contains("no threads") && text.contains("restart"));
}
