pub(super) trait ScreenSnap: Clone {
    fn set_rev(&mut self, rev: u64);
    fn same_view(&self, other: &Self) -> bool;
    fn stale_from(&self, now: u64) -> Self;
    fn unavailable_at(since: u64) -> Self;
}

pub(super) struct ScreenSlot<S> {
    rev: u64,
    last: Option<S>,
    first_err: Option<u64>,
    html: String,
}

impl<S: ScreenSnap> ScreenSlot<S> {
    pub(super) fn new() -> Self {
        Self {
            rev: 0,
            last: None,
            first_err: None,
            html: String::new(),
        }
    }

    pub(super) fn update(
        &mut self,
        read: Result<S, String>,
        render: &(dyn Fn(&S) -> String + Send + Sync),
        now: u64,
    ) -> bool {
        let mut snap = match read {
            Ok(snap) => {
                self.first_err = None;
                snap
            }
            Err(_) => match &self.last {
                Some(prev) => prev.stale_from(now),
                None => S::unavailable_at(*self.first_err.get_or_insert(now)),
            },
        };
        if self.last.as_ref().is_some_and(|prev| prev.same_view(&snap)) {
            return false;
        }
        self.rev += 1;
        snap.set_rev(self.rev);
        self.html = render(&snap);
        self.last = Some(snap);
        true
    }

    pub(super) fn snapshot(&self, now: u64) -> S {
        self.last.clone().unwrap_or_else(|| S::unavailable_at(now))
    }

    pub(super) fn html(&self) -> String {
        self.html.clone()
    }
}
