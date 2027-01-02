use super::*;
use hyper::service::Service;
use std::{future::poll_fn, task::Poll, time::Instant};

fn disconnect(phone: &Browser, own: &Own, permits: &Arc<Semaphore>) {
    let service = TowerToHyperService::new(http::router(own.app.clone()));
    let permit = permits.clone().try_acquire_owned().unwrap();
    let request = hyper::Request::post("/signout")
        .extension(Arc::new(permit))
        .header("host", HOST)
        .header("origin", ORIGIN)
        .header("tailscale-user-login", "owner@example.org")
        .header("cookie", &phone.cookie)
        .header("x-csrf", &phone.token)
        .body(axum::body::Body::empty())
        .unwrap();
    tokio::runtime::Handle::current().block_on(async {
        let mut request = std::pin::pin!(service.call(request));
        poll_fn(|cx| {
            assert!(request.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
    });
    assert_eq!(own.app.sessions.sessions().unwrap().signed_in(), 0);
}

#[test]
fn signout_cleanup_survives_disconnect_with_both_jobs_busy() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        assert_eq!(status(&upload(&phone, "upload", "abc")), "200");
        let dir = own.app.auth.log.directory().unwrap();
        let db = rusqlite::Connection::open(own.path.with_file_name("log.db")).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        let permits = Arc::new(Semaphore::new(1));
        std::thread::scope(|scope| {
            let read = || phone.get("api/safety");
            scope.spawn(read);
            scope.spawn(read);
            super::super::api::wait_for_full_pool(own);
            disconnect(&phone, own, &permits);
            assert_eq!(permits.available_permits(), 0);
            db.execute_batch("ROLLBACK").unwrap();
        });
        let until = Instant::now() + Duration::from_secs(3);
        while permits.available_permits() == 0 {
            assert!(
                Instant::now() < until,
                "cleanup did not release the connection"
            );
            std::thread::yield_now();
        }
        assert!(std::fs::read_dir(dir).unwrap().next().is_none());
    });
}
