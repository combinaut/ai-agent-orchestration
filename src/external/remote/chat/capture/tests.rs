use super::super::{BUSY, Id, Instant, Runtime};
use super::*;
use crate::domain::remote::{agents::AgentState, chat::Binding};

fn add(hub: &Hub, index: u8, role: u8) -> Result<DeviceId> {
    let device = DeviceId::from_random([index; 16]);
    let id = Id(i128::from(index));
    let lease = hub.connect(device, id)?;
    let agent = format!("a{role}");
    let generation = u64::from(role);
    let target = Target {
        role: generation,
        generation,
        agent: agent.clone(),
        changed: false,
    };
    let binding = Binding {
        agent: agent.clone(),
        role: generation,
        generation,
        runtime: Runtime::Claude,
        session: "s".into(),
        state: AgentState::Working,
    };
    let mut state = hub.lock()?;
    state.refreshed = Some(Instant::now());
    state.sources.insert(
        agent,
        Source {
            binding,
            root: "".into(),
        },
    );
    drop(state);
    hub.install(device, id, &lease, 0, target)?;
    Ok(device)
}

#[test]
fn eight_phones_share_one_log_read_and_release_it() {
    let hub = Hub::default();
    let phones: Vec<_> = (0..8).map(|i| add(&hub, i, 1).unwrap()).collect();
    assert_eq!(hub.work().unwrap().logs.len(), 1);
    assert_eq!(add(&hub, 9, 1), Err(BUSY));
    for d in phones {
        hub.disconnect(d);
    }
    assert!(hub.work().unwrap().logs.is_empty());
}

#[test]
fn fifth_role_waits_for_a_departure() {
    let hub = Hub::default();
    for i in 1..5 {
        add(&hub, i, i).unwrap();
    }
    for i in 5..9 {
        assert_eq!(add(&hub, i, i), Err(BUSY));
    }
    assert_eq!(hub.work().unwrap().logs.len(), 4);
    hub.disconnect(DeviceId::from_random([1; 16]));
    add(&hub, 10, 5).unwrap();
    assert_eq!(hub.work().unwrap().logs.len(), 4);
}

#[test]
fn occupant_swap_discards_an_inflight_read() {
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    let (source, _) = hub.work().unwrap().logs.remove(0);
    hub.lock()
        .unwrap()
        .sources
        .get_mut("a1")
        .unwrap()
        .binding
        .role = 9;
    assert_eq!(hub.store(&source, None), Err(STALE));
    assert!(hub.work().unwrap().logs.is_empty());
    assert_eq!(hub.event(device).unwrap().page.items, vec![]);
}
