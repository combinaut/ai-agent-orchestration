use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use std::{
    net::TcpStream,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const CLIENTS: usize = 300;

/// Clients that connect all at once, over and over.
pub(crate) struct Flood {
    connected: Arc<AtomicUsize>,
    over: Arc<AtomicBool>,
    clients: JoinHandle<()>,
}

fn allow_open_files(count: u64) {
    let limit = getrlimit(Resource::Nofile);
    let wanted = Rlimit {
        current: limit.current.map(|now| now.max(count)),
        ..limit
    };
    setrlimit(Resource::Nofile, wanted).unwrap();
}

impl Flood {
    /// Returns when every client has been connected once. `shown` names the port at its end.
    pub(crate) fn start(shown: &str) -> Self {
        let port: u16 = shown
            .trim_end()
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        allow_open_files(1024);
        let connected = Arc::new(AtomicUsize::new(0));
        let over = Arc::new(AtomicBool::new(false));
        let (count, stop) = (connected.clone(), over.clone());
        let clients = thread::spawn(move || {
            while !stop.load(SeqCst) {
                let open = (0..CLIENTS).map_while(|_| TcpStream::connect(("127.0.0.1", port)).ok());
                count.fetch_add(open.collect::<Vec<_>>().len(), SeqCst);
            }
        });
        let until = Instant::now() + Duration::from_secs(20);
        while connected.load(SeqCst) < CLIENTS && Instant::now() < until {
            thread::yield_now();
        }
        Self {
            connected,
            over,
            clients,
        }
    }

    /// Returns how many connections were made.
    pub(crate) fn stop(self) -> usize {
        self.over.store(true, SeqCst);
        self.clients.join().unwrap();
        self.connected.load(SeqCst)
    }
}
