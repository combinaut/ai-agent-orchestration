use super::*;
use crate::external::remote::chat::DOWN;

fn waiting() -> (Hub, DeviceId) {
    let hub = Hub::default();
    let device = add(&hub, 1, 1).unwrap();
    hub.disconnect(device);
    let mut state = hub.lock().unwrap();
    state.previous.clear();
    drop(state);
    (hub, device)
}

fn choice(hub: &Hub, device: DeviceId, seat: Option<u64>) -> Result<(String, bool)> {
    let state = hub.lock()?;
    let target = state.selection(device, Id(7), "a1", seat)?;
    assert!(!target.changed || state.confirm(device, Id(7), &target));
    Ok((target.agent, target.changed))
}

#[test]
fn a_gone_agent_goes_on_as_the_one_agent_in_its_seat() {
    let (hub, device) = waiting();
    successor(&hub, "new", 10);
    assert_eq!(choice(&hub, device, Some(1)), Ok(("a1".into(), false)));
    hub.lock().unwrap().sources.remove("a1");
    assert_eq!(choice(&hub, device, Some(1)), Ok(("new".into(), true)));
    assert_eq!(choice(&hub, device, None), Err(STALE));
    assert_eq!(choice(&hub, device, Some(2)), Err(STALE));
}

#[test]
fn a_seat_gives_no_guess() {
    let (hub, device) = waiting();
    successor(&hub, "new", 10);
    hub.lock().unwrap().sources.remove("a1");
    hub.lock().unwrap().present.insert("a1".into());
    assert_eq!(choice(&hub, device, Some(1)), Err(DOWN));
    hub.lock().unwrap().present.clear();
    hub.lock().unwrap().omitted = true;
    assert_eq!(choice(&hub, device, Some(1)), Err(STALE));
    hub.lock().unwrap().omitted = false;
    hub.lock().unwrap().ambiguous.insert(1);
    assert_eq!(choice(&hub, device, Some(1)), Err(STALE));
    hub.lock().unwrap().ambiguous.clear();
    hub.lock().unwrap().refreshed = None;
    assert_eq!(choice(&hub, device, Some(1)), Err(DOWN));
}
