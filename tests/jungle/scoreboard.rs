use super::super::{accept, publish, ticket};
use super::*;
use crate::state::Bus;
use serde_json::json;

fn sample() -> State {
    let (tx, _) = tokio::sync::mpsc::unbounded_channel();
    let mut s = State::new(Bus(tx), Default::default(), Default::default(), true);
    s.prefs.live_context = true;
    s.snap = json!({"phase":"InProgress","gameId":7,"queueId":420,
        "teamOne":[{"puuid":"blue"}],"teamTwo":[{"puuid":"red"}]});
    s.people = ["blue", "red"]
        .map(|id| Seat {
            id: id.into(),
            hero: 64,
            lane: "JUNGLE".into(),
            ..Default::default()
        })
        .to_vec();
    s.champs.insert(64, ("盲僧".into(), "leesin".into()));
    s
}

fn players() -> V {
    json!([
        {"team":"CHAOS","riotId":"X#2","rawChampionName":"game_character_displayname_LeeSin","scores":{"creepScore":19},"level":3},
        {"team":"ORDER","riotId":"A#3","rawChampionName":"game_character_displayname_Annie","position":"JUNGLE"},
        {"team":"ORDER","riotId":"X#1","rawChampionName":"game_character_displayname_LeeSin",
        "scores":{"creepScore":18,"kills":0,"deaths":1,"assists":1},"isDead":true,"respawnTimer":4.2,
        "level":4,"items":[{"itemID":12},{"itemID":13}]}])
}

#[test]
fn public_rows_resolve_mirror_match_and_ignore_ambiguous_or_future_events() {
    let mut s = sample();
    let token = ticket(&mut s).unwrap();
    let events = json!({"Events":[
        {"EventName":"ChampionKill","EventTime":180.3,"KillerName":"X#2","VictimName":"X#1"},
        {"EventName":"ChampionKill","EventTime":166.9,"KillerName":"A","Assisters":["X#1"],"VictimName":"X#2"},
        {"EventName":"ChampionKill","EventTime":182.0,"KillerName":"X","VictimName":"A"},
        {"EventName":"DragonKill","EventTime":150.1},
        {"EventName":"HeraldKill","EventTime":169.9},
        {"EventName":"BaronKill","EventTime":198},
        {"EventName":"ChampionKill","EventTime":200,"KillerName":"A","VictimName":"X#1"}]});
    publish(&mut s, token, Some(184), Some((players(), events)));
    let a = context(&s, &s.people[0]).unwrap();
    let b = context(&s, &s.people[1]).unwrap();
    assert_eq!(
        (a.cs, b.cs, a.level, a.items),
        (Some(18), Some(19), Some(4), Some(2))
    );
    assert_eq!((a.dead, a.respawn, b.dead), (Some(true), Some(5), None));
    assert_eq!((a.kills, a.deaths, a.assists), (Some(0), Some(1), Some(1)));
    assert_eq!(
        (a.ka, a.death, b.ka, b.death),
        (Some(166), Some(180), Some(180), Some(166))
    );
    assert_eq!(
        (b.fight, b.last_team, b.dragon, b.objective),
        (Some(182), None, Some(150), Some(169))
    );
    assert_eq!(a.cs_change, None);
}

#[test]
fn role_and_id_fallback_are_unique_and_reject_contradictions() {
    let mut s = sample();
    let player = &mut s.people[0];
    player.name = "X#1".into();
    let mut rows = players();
    let seat = &s.people[0];
    assert!(resolve(&s, arr(&rows), 100, seat).is_some());
    rows[2]["rawChampionName"] = json!("game_character_displayname_Annie");
    assert!(resolve(&s, arr(&rows), 100, seat).is_none());
    s.champs.clear();
    assert_eq!(resolve(&s, arr(&rows), 100, seat).unwrap()["riotId"], "X#1");
    s.people[0].name.clear();
    let seat = &s.people[0];
    assert_eq!(resolve(&s, arr(&rows), 100, seat).unwrap()["riotId"], "A#3");
    rows[2]["position"] = json!("JUNGLE");
    assert!(resolve(&s, arr(&rows), 100, seat).is_none());
}

#[test]
fn cs_change_is_local_to_valid_consecutive_polls_and_resets_on_interruptions() {
    let mut s = sample();
    let token = ticket(&mut s).unwrap();
    let revision = s.revision;
    let update = |s: &mut State, at, cs: i64| {
        let mut rows = players();
        rows[2]["scores"]["creepScore"] = json!(cs);
        let events =
            json!({"Events":[{"EventName":"ChampionKill","EventTime":119.7,"KillerName":"X#1"}]});
        publish(s, token, Some(at), Some((rows, events)));
        context(s, &s.people[0]).unwrap()
    };
    assert_eq!(update(&mut s, 120, 18).last_team, Some(100));
    assert_eq!(update(&mut s, 121, 22).cs_change, Some(121));
    assert_eq!(update(&mut s, 122, 22).cs_change, Some(121));
    assert_eq!(update(&mut s, 123, 20).cs_change, None);
    assert_eq!(update(&mut s, 129, 26).cs_change, None);
    assert_eq!(update(&mut s, 100, 28).cs_change, None);
    accept(&mut s, token, Some(130));
    assert_eq!(seconds(&s), Some(130));
    assert_eq!(context(&s, &s.people[0]), None);
    assert_eq!(update(&mut s, 131, 40).cs_change, None);
    s.prefs.live_context = false;
    assert_eq!(context(&s, &s.people[0]), None);
    publish(&mut s, token, Some(132), Some((players(), V::Null)));
    s.prefs.live_context = true;
    assert_eq!(context(&s, &s.people[0]), None);
    assert_eq!(s.revision, revision);
}

#[test]
fn invalid_clock_ended_session_and_stale_network_cannot_publish_a_board() {
    let mut s = sample();
    let token = ticket(&mut s).unwrap();
    publish(&mut s, token, None, Some((players(), V::Null)));
    assert_eq!(context(&s, &s.people[0]), None);
    publish(&mut s, token, Some(180), Some((players(), V::Null)));
    assert_eq!(context(&s, &s.people[0]).unwrap().cs, Some(18));
    s.snap["gameId"] = json!(8);
    assert_eq!(context(&s, &s.people[0]), None);
    let new = ticket(&mut s).unwrap();
    accept(&mut s, new, Some(20));
    publish(&mut s, token, Some(181), Some((players(), V::Null)));
    assert_eq!(seconds(&s), Some(20));
    assert_eq!(context(&s, &s.people[0]), None);
    publish(&mut s, new, Some(840), Some((players(), V::Null)));
    assert_eq!(context(&s, &s.people[0]), None);
}

#[test]
fn ui_fixture_is_bound_to_one_jungler_and_expires_with_the_clock() {
    let mut s = sample();
    super::super::inject(&mut s, 180);
    let sig = Signals {
        cs: Some(23),
        level: Some(4),
        ..Default::default()
    };
    super::super::inject_context(&mut s, 100, sig);
    assert_eq!(context(&s, &s.people[0]), Some(sig));
    assert_eq!(context(&s, &s.people[1]), None);
    s.people[0].hero = 92;
    assert_eq!(context(&s, &s.people[0]), None);
    s.people[0].hero = 64;
    s.clock.sample.as_mut().unwrap().1 -= std::time::Duration::from_secs(4);
    assert_eq!(context(&s, &s.people[0]), None);
}
