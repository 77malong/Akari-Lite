use super::*;
use crate::state::Bus;
use serde_json::json;

fn demo() -> State {
    let (tx, _) = tokio::sync::mpsc::unbounded_channel();
    let mut s = State::new(Bus(tx), Default::default(), Default::default(), true);
    s.snap = json!({"phase":"InProgress","gameId":7,"queueId":420});
    s
}

#[test]
fn clock_moves_fifteen_seconds_early_and_ends_on_the_boundary() {
    assert_eq!(slot(None), -1);
    for (t, i) in [
        (-1, -1),
        (0, 0),
        (105, 0),
        (164, 0),
        (165, 1),
        (284, 2),
        (285, 3),
        (765, 11),
        (839, 11),
        (840, 12),
    ] {
        assert_eq!(slot(Some(t)), i);
    }
}

#[test]
fn parse_only_rift_seconds() {
    assert_eq!(decode(br#"{"mapNumber":11,"gameTime":104.99}"#), Some(104));
    assert_eq!(decode(br#"{"gameTime":0,"mapNumber":11}"#), Some(0));
    for bad in [
        r#"{"mapNumber":12,"gameTime":120}"#,
        r#"{"mapNumber":11,"gameTime":-0.1}"#,
        r#"{"mapNumber":11,"gameTime":"120"}"#,
        r#"{"gameTime":50}"#,
        r#"{"mapNumber":11}"#,
        "not json",
    ] {
        assert_eq!(decode(bad.as_bytes()), None);
    }
}

#[test]
fn active_rift_only_and_no_simulated_network() {
    let mut s = demo();
    assert!(ticket(&mut s).is_some());
    for phase in [
        "GameStart",
        "Reconnect",
        "EndOfGame",
        "ChampSelect",
        "Offline",
    ] {
        s.snap["phase"] = json!(phase);
        assert!(ticket(&mut s).is_none());
    }
    s.snap["phase"] = json!("InProgress");
    s.snap["gameId"] = json!(0);
    assert!(ticket(&mut s).is_none());
    s.snap["gameId"] = json!(10);
    s.snap["queueId"] = json!(450);
    assert!(ticket(&mut s).is_none());
    s.snap["queueId"] = json!(420);
    s.snap["custom"] = json!(true);
    assert!(ticket(&mut s).is_none());
    s.snap["custom"] = json!(false);
    s.demo = false;
    assert!(ticket(&mut s).is_none());
}

#[test]
fn reject_inflight_samples_across_game_and_same_game_reconnect() {
    let mut s = demo();
    let token = ticket(&mut s).unwrap();
    accept(&mut s, token, Some(238));
    assert_eq!(seconds(&s), Some(238));
    s.snap["phase"] = json!("Reconnect");
    sync(&mut s);
    assert_eq!(seconds(&s), None);
    s.snap["phase"] = json!("InProgress");
    sync(&mut s);
    accept(&mut s, token, Some(239));
    assert_eq!(seconds(&s), None);
    let next = ticket(&mut s).unwrap();
    accept(&mut s, next, Some(310));
    assert_eq!(seconds(&s), Some(310));
    s.snap["gameId"] = json!(8);
    assert_eq!(seconds(&s), None);
    accept(&mut s, next, Some(311));
    assert_eq!(seconds(&s), None);
    inject(&mut s, 9);
    assert_eq!(seconds(&s), Some(9));
    s.failed = 1;
    assert_eq!(seconds(&s), None);
    assert!(ticket(&mut s).is_none());
}

#[test]
fn samples_never_advance_locally_timeout_and_finish_without_revision() {
    let mut s = demo();
    let revision = s.revision;
    let token = ticket(&mut s).unwrap();
    accept(&mut s, token, Some(164));
    s.clock.sample.as_mut().unwrap().1 -= Duration::from_secs(2);
    assert_eq!(seconds(&s), Some(164));
    s.clock.sample.as_mut().unwrap().1 -= Duration::from_secs(2);
    assert_eq!(seconds(&s), None);
    inject(&mut s, 165);
    accept(&mut s, token, None);
    assert_eq!(seconds(&s), None);
    inject(&mut s, 839);
    assert_eq!(ticket(&mut s), Some(token));
    inject(&mut s, 919);
    assert_eq!(seconds(&s), Some(840));
    assert_eq!(ticket(&mut s), None);
    assert_eq!(s.revision, revision);
}
