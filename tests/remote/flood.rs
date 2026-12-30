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
    /// The most connections that were open at the same time.
    most: Arc<AtomicUsize>,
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
    /// Returns when all clients are connected at the same time. `shown` names the port at its end.
    pub(crate) fn start(shown: &str) -> Self {
        let port: u16 = shown
            .trim_end()
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        allow_open_files(1024);
        let most = Arc::new(AtomicUsize::new(0));
        let over = Arc::new(AtomicBool::new(false));
        let (count, stop) = (most.clone(), over.clone());
        let clients = thread::spawn(move || {
            while !stop.load(SeqCst) {
                let open = (0..CLIENTS).map_while(|_| TcpStream::connect(("127.0.0.1", port)).ok());
                let open: Vec<_> = open.collect();
                count.fetch_max(open.len(), SeqCst);
            }
        });
        let until = Instant::now() + Duration::from_secs(20);
        while most.load(SeqCst) < CLIENTS && Instant::now() < until {
            thread::yield_now();
        }
        Self {
            most,
            over,
            clients,
        }
    }

    /// Returns how many clients were connected at the same time.
    pub(crate) fn stop(self) -> usize {
        self.over.store(true, SeqCst);
        self.clients.join().unwrap();
        self.most.load(SeqCst)
    }
}
