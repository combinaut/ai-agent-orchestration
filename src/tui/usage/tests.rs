use super::{
    PERIOD,
    limits::{age, pace},
};
use crate::{Window, tui::readings::duration};
use std::time::Duration;

#[test]
fn reserve_and_runout_tick_use_the_observation() {
    let mut row = Window {
        duration: Some(1000.),
        reset: Some(2000.),
        observed: Some(1500.),
        used: Some(25.),
        ..Window::default()
    };
    assert_eq!(pace(&row, 1500.).0, "25% in reserve · lasts until reset");
    row.used = Some(80.);
    assert_eq!(pace(&row, 1500.).2, Some(5));
    row.used = Some(100.);
    assert_eq!(pace(&row, 1500.).2, Some(0));
    assert_eq!(pace(&row, 2000.).0, "pace unknown");
}

#[test]
fn refresh_and_age_units() {
    assert_eq!(PERIOD, Duration::from_secs(30));
    assert_eq!(age(95., 100.), "updated just now");
    assert_eq!(age(40., 100.), "updated 1m ago");
    assert_eq!(duration(0.), "<1m");
    assert_eq!(duration(90_061.), "1d 1h");
}
