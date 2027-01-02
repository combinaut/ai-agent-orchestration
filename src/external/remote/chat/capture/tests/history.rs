use super::*;
use crate::domain::remote::chat::ChatEarlier;

#[test]
fn eight_phones_can_each_burst_four_times() {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(bursts());
}

async fn bursts() {
    let dir = tempfile::tempdir().unwrap();
    let hub = Hub::default();
    let phones = (0..8)
        .map(|i| add(&hub, i, i % 4).unwrap())
        .collect::<Vec<_>>();
    seed_logs(&hub, &dir);
    for (source, stamp) in hub.work().unwrap().logs {
        hub.store(&source, source.read(None, stamp), Some(true))
            .unwrap();
    }
    for device in phones {
        check_phone(&hub, device).await;
    }
}

async fn check_phone(hub: &Hub, device: DeviceId) {
    hub.lock().unwrap().refreshed = Some(Instant::now());
    let live = hub.event(device).unwrap();
    let id = hub.lock().unwrap().phones[&device].id;
    let mut before = live.page.before.unwrap();
    for _ in 0..4 {
        let req = ChatEarlier {
            lease: live.lease.clone(),
            epoch: live.epoch,
            before,
        };
        let page = hub.earlier(device, id, req).await.unwrap();
        assert_eq!(page.agent, live.agent);
        assert_eq!(page.can_send, Some(true));
        let size = serde_json::to_vec(&page).unwrap().len();
        assert!((120 * 1024..=128 * 1024).contains(&size), "{size}");
        before = page.page.before.unwrap();
    }
}

pub(super) fn seed_logs(hub: &Hub, dir: &tempfile::TempDir) {
    use std::fs;
    for source in hub.lock().unwrap().sources.values_mut() {
        source.root = dir
            .path()
            .canonicalize()
            .unwrap()
            .join(&source.binding.agent);
        let folder = source.root.join("projects/test");
        fs::create_dir_all(&folder).unwrap();
        let words = format!("{} {}", source.binding.agent, "🌊".repeat(100));
        let row =
            serde_json::json!({"sessionId":"s","type":"assistant","message":{"content":words}});
        fs::write(folder.join("s.jsonl"), format!("{row}\n").repeat(4096)).unwrap();
    }
}
