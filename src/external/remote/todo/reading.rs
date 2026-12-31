#[derive(Default)]
pub(super) enum Reading<T> {
    Live(T),
    Stale {
        last: T,
        since: u64,
    },
    Unavailable(u64),
    #[default]
    Initial,
}

impl<T> Reading<T> {
    pub(super) fn last(&self) -> Option<&T> {
        match self {
            Self::Live(last) | Self::Stale { last, .. } => Some(last),
            Self::Initial | Self::Unavailable(_) => None,
        }
    }

    pub(super) fn update(
        &mut self,
        value: Option<T>,
        name: &'static str,
        now: u64,
        failures: &mut Vec<(&'static str, u64)>,
    ) -> Option<&T> {
        if let Some(value) = value {
            *self = Self::Live(value);
        } else {
            *self = match std::mem::take(self) {
                Self::Live(last) => Self::Stale { last, since: now },
                Self::Initial => Self::Unavailable(now),
                previous => previous,
            };
        }
        match self {
            Self::Live(value) => Some(value),
            Self::Stale { last, since } => {
                failures.push((name, *since));
                Some(last)
            }
            Self::Unavailable(since) => {
                failures.push((name, *since));
                None
            }
            Self::Initial => None,
        }
    }
}
