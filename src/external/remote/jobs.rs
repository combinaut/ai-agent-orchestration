use axum::http::StatusCode;
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub(super) const MAX_JOBS: usize = 2;

/// Runs blocking work, at most two at a time and without a queue for callers of `run`.
#[derive(Clone)]
pub(super) struct Jobs(Arc<Semaphore>);

impl Default for Jobs {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(MAX_JOBS)))
    }
}

impl Jobs {
    #[cfg(test)]
    pub(super) fn full(&self) -> bool {
        self.0.available_permits() == 0
    }

    pub(super) async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, StatusCode> {
        let permit = self.0.clone().try_acquire_owned();
        let permit = permit.map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
        start(permit, work).await
    }

    pub(super) async fn run_soon<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, StatusCode> {
        let place = self.0.clone().acquire_owned();
        let permit = tokio::time::timeout(std::time::Duration::from_secs(1), place)
            .await
            .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        start(permit, work).await
    }

    /// Waits for a place instead of refusing.
    pub(super) async fn run_later<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, StatusCode> {
        let permit = self.0.clone().acquire_owned().await;
        let permit = permit.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        start(permit, work).await
    }
}

/// The work keeps its place until it ends, also when the caller goes away.
async fn start<T: Send + 'static>(
    permit: OwnedSemaphorePermit,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, StatusCode> {
    let job = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    });
    job.await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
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

    #[test]
    fn later_job_waits_for_a_place() {
        let runtime = tokio::runtime::Builder::new_current_thread().build();
        runtime.unwrap().block_on(async {
            let jobs = Jobs::default();
            let (first, second) = (hold(&jobs), hold(&jobs));
            free_places(&jobs, 0).await;
            let own = jobs.clone();
            let later = tokio::spawn(async move { own.run_later(|| 7).await });
            tokio::task::yield_now().await;
            assert!(!later.is_finished());
            first.0.send(()).unwrap();
            assert_eq!(later.await.unwrap(), Ok(7));
            second.0.send(()).unwrap();
            assert_eq!(second.1.await.unwrap(), Ok(true));
        });
    }

    #[test]
    fn busy_admission_times_out_without_starting_work() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            let jobs = Jobs::default();
            let (first, second) = (hold(&jobs), hold(&jobs));
            free_places(&jobs, 0).await;
            assert_eq!(
                jobs.run_soon(|| 7).await,
                Err(StatusCode::TOO_MANY_REQUESTS)
            );
            first.0.send(()).unwrap();
            assert_eq!(jobs.run_soon(|| 7).await, Ok(7));
            second.0.send(()).unwrap();
            assert_eq!(second.1.await.unwrap(), Ok(true));
        });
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
