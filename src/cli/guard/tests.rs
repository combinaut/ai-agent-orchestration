use super::*;
use guard::tests::{DATA, FIXTURE};

#[test]
fn agy_events() {
    let events = DATA[1][0].as_array().unwrap();
    assert_eq!(events.len(), 64);
    for row in events {
        let actual = match agy(&row[0]) {
            Some(Request::Skip) => Value::Null,
            Some(Request::Check(command, dir)) => {
                reply(guard::tests::denial(&FIXTURE, &command, &dir).as_deref())
            }
            None => reply(Some(EVENT)),
        };
        assert_eq!(actual, row[1], "{}", row[0]);
    }
}
#[test]
fn agy_replies() {
    let cases = DATA[1][1].as_array().unwrap();
    assert_eq!(cases.len(), 34);
    for row in cases {
        let status = serde_json::from_value(row[0].clone()).unwrap();
        let stdout = row[1].as_str().unwrap().as_bytes();
        let stderr = row[2].as_str().unwrap().as_bytes();
        let got = adapter::translate(status, stdout, stderr).unwrap_or_else(|| reply(Some(ERROR)));
        assert_eq!(got, row[3], "{row}");
    }
}

#[test]
fn agy_failure_reasons() {
    let timeout = Err(io::ErrorKind::TimedOut.into());
    assert_eq!(
        adapter::decision(&timeout).unwrap_err(),
        "The shared Bash guard timed out while checking the command."
    );
    let unavailable = Err(io::ErrorKind::NotFound.into());
    assert_eq!(adapter::decision(&unavailable).unwrap_err(), ERROR);
}
