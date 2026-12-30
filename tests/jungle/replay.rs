use super::baseline;
use crate::{
    analysis::*,
    jungle::{Area, CAMPS, area},
    scouting::Scout,
};
use serde_json::{Value as V, json};
include!("comparison.rs");
#[path = "depth.rs"]
mod depth;
#[path = "window.rs"]
mod window;
fn sample(queue: i64, pid: i64) -> (Game, V) {
    let g = super::read(&format!("{}/games/q_{queue}.json", super::BASE));
    let seat = arr(&g["participantIdentities"])
        .iter()
        .find(|a| a["participantId"] == pid)
        .unwrap();
    let row = game(&g, text(&seat["player"]["puuid"])).unwrap();
    let t = super::read(&format!("{}/timelines/q_{queue}.json", super::BASE));
    (row, t)
}
#[test]
fn jungle_camps_are_not_lane_kills() {
    for (x, y) in CAMPS {
        assert!(!matches!(area(x, y), Area::Lane(_)))
    }
    assert_eq!(area(3969, 7684), Area::Woods(0));
    assert_eq!(area(394, 461), Area::Base);
    assert_eq!(area(9860, 4400), Area::Pit);
    assert_eq!(area(11000, 3000), Area::River);
    let (g, t) = sample(440, 7);
    let before = baseline::analyze_time(&g, &t).unwrap();
    let after = analyze_time(&g, &t).unwrap();
    assert!(before.takedowns.iter().any(|v| v.0 == 580));
    assert!(!after.takedowns.iter().any(|v| v.0 == 580));
    assert!(after.takedowns.iter().any(|v| v.0 == 261 && v.1 == 1));
}
#[test]
fn sampled_route_and_takedowns_not_levels() {
    let (g, mut t) = sample(420, 7);
    let j = analyze_time(&g, &t).unwrap();
    assert_eq!(j.routes, [1, 0, 0, 0]);
    assert_eq!(j.early, [0, 1]);
    assert!(!j.tendency().contains("级"));
    let s = Scout::read([&j].into_iter(), 0);
    assert_eq!(s.early_first, [0, 0, 1]);
    assert_eq!(s.repeat, [0; 3]);
    t["frames"][1]["timestamp"] = json!(1000);
    assert!(analyze_time(&g, &t).is_none());
    let (g, t) = sample(440, 2);
    let a = analyze_time(&g, &t).unwrap();
    assert_eq!(a.contests, 1);
    assert!(a.takedowns.iter().all(|e| e.0 > 240));
    let (g, t) = sample(480, 2);
    assert!(!g.jungler);
    assert!(analyze_time(&g, &t).is_none())
}

fn fake(i: usize, hero: i64, side: i64) -> Game {
    let t = if i == 0 { 166 } else { 402 };
    let j = Jungle {
        n: 1,
        observed: 14,
        takedowns: vec![(t, i, 1400, 11200)],
        ..Default::default()
    };
    Game {
        valid: true,
        hero,
        team: side,
        analysis: Some(j),
        ..Default::default()
    }
}
#[test]
fn current_hero_and_side_change_ranking_not_denominator() {
    let mut games = vec![];
    for _ in 0..4 {
        games.push(fake(2, 121, 200));
        games.push(fake(0, 104, 100))
    }
    let a = Scout::context(games.iter(), 0, 104, 100);
    let b = Scout::context(games.iter(), 0, 121, 200);
    assert_eq!(a.forecast(), Some((0, 166, 166)));
    assert_eq!(b.forecast(), Some((2, 402, 402)));
    assert_eq!(a.openings, b.openings);
    assert_eq!((a.n, a.matched, a.same_side), (8, 4, 4));
    assert_eq!(
        Scout::context(games.iter().take(4), 0, 121, 200).lead(),
        None
    );
    assert_eq!(Scout::context(games.iter(), 0, 0, 0).lead(), None);
}
#[test]
fn gaps_quiet_games_and_return_visits() {
    let mut game = fake(0, 64, 100);
    let g = game.analysis.as_mut().unwrap();
    g.takedowns.push((280, 0, 1400, 11000));
    assert_eq!(Scout::read([&*g].into_iter(), 0).repeat[0], 0);
    g.points.push((12000, 1700, 4));
    assert_eq!(Scout::read([&*g].into_iter(), 0).repeat[0], 1);
    g.coverage = 0b1111;
    let quiet = Jungle {
        observed: 14,
        n: 1,
        ..Default::default()
    };
    let a = Scout::read([&*g, &quiet].into_iter(), 0);
    assert_eq!(
        (a.n, a.complete, a.in_period, a.early_first[0], a.hits[0]),
        (2, 1, 1, 1, 0)
    );
    assert_eq!(Scout::read([&*g, &quiet].into_iter(), 1).hits[0], 1);
    assert!(crate::scouting::period_map([&game].into_iter(), 0).is_empty());
}
#[test]
fn objectives_credit_only_the_recorded_participants() {
    let (g, t) = sample(440, 7);
    let j = analyze_time(&g, &t).unwrap();
    assert_eq!(j.obj[0], 3);
    assert_eq!(j.joined[0], 0);
    let (g, t) = sample(420, 2);
    let j = analyze_time(&g, &t).unwrap();
    assert_eq!(j.joined[0], 1);
    assert_eq!(j.joined[1], 1);
}
#[test]
fn map_side_and_automatic_expansion_require_a_real_jungler() {
    use crate::gameplay::{Seat, active_jungler, team_for};
    let v = json!({"phase":"GameStart","queueId":420,"teamTwo":[{"puuid":"b"}],"teamOne":[{"puuid":"a"}]});
    assert_eq!(team_for(&v, "b"), 200);
    assert_eq!(team_for(&v, "a"), 100);
    assert_eq!(team_for(&v, "c"), 0);
    let p = Seat {
        spells: [4, 11],
        ..Default::default()
    };
    assert!(active_jungler(&v, &p));
    assert!(!active_jungler(&v, &Seat::default()));
    assert!(!active_jungler(
        &json!({"phase":"InProgress","queueId":2400}),
        &p
    ));
    assert!(!active_jungler(
        &json!({"phase":"ChampSelect","queueId":420}),
        &p
    ))
}
#[test]
fn route_abstains_after_death_missing_growth_or_a_distant_start() {
    let (g, mut t) = sample(420, 7);
    let pf = &mut t["frames"][1]["participantFrames"]["7"];
    pf["position"] = json!({"x":7000,"y":7000});
    assert_eq!(analyze_time(&g, &t).unwrap().opening, None);
    let (_, mut t) = sample(420, 7);
    t["frames"][2]["participantFrames"]["7"]["jungleMinionsKilled"] = json!(0);
    assert_eq!(analyze_time(&g, &t).unwrap().opening, None);
    let (_, mut t) = sample(420, 7);
    t["frames"][2]["events"] = json!([{"type":"CHAMPION_KILL","victimId":7,"timestamp":95000}]);
    assert_eq!(analyze_time(&g, &t).unwrap().routes, [0; 4])
}
