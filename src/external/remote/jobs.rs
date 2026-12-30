use axum::http::StatusCode;
use std::sync::Arc;
use tokio::sync::Semaphore;

pub(super) const MAX_JOBS: usize = 2;

/// Runs blocking work, at most two at a time and without a queue.
#[derive(Clone)]
pub(super) struct Jobs(Arc<Semaphore>);

impl Default for Jobs {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(MAX_JOBS)))
    }
}

impl Jobs {
    /// The work keeps its place until it ends, also when the caller goes away.
    pub(super) async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, StatusCode> {
        let permit = self.0.clone().try_acquire_owned();
        let permit = permit.map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
        let job = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        });
        job.await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use tokio::task::JoinHandle;

    #[test]
    fn two_jobs_run_and_the_rest_is_refused() {
        let runtime = tokio::runtime::Builder::new_current_thread().build();
        runtime.unwrap().block_on(overload());
    }

    type Held = (mpsc::Sender<()>, JoinHandle<Result<bool, StatusCode>>);

    fn hold(jobs: &Jobs) -> Held {
        let (release, wait) = mpsc::channel();
        let jobs = jobs.clone();
        let work = move || wait.recv().is_ok();
        (release, tokio::spawn(async move { jobs.run(work).await }))
    }

    async fn free_places(jobs: &Jobs, count: usize) {
        while jobs.0.available_permits() != count {
            tokio::task::yield_now().await;
        }
    }

    async fn refuses_two(jobs: &Jobs) -> bool {
        let answers = [jobs.run(|| ()).await, jobs.run(|| ()).await];
        answers == [Err(StatusCode::TOO_MANY_REQUESTS); 2]
    }

    async fn overload() {
        let jobs = Jobs::default();
        let (first, second) = (hold(&jobs), hold(&jobs));
        free_places(&jobs, 0).await;
        first.1.abort();
        assert!(first.1.await.unwrap_err().is_cancelled());
        assert!(refuses_two(&jobs).await);
        second.0.send(()).unwrap();
        assert_eq!(second.1.await.unwrap(), Ok(true));
        assert_eq!(jobs.0.available_permits(), 1);
        first.0.send(()).unwrap();
        free_places(&jobs, MAX_JOBS).await;
    }
}
