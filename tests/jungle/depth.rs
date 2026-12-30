use super::*;
use crate::depth::Scan;
use crate::profile::{Api, Profile, history};
use std::sync::Arc;

#[ignore = "Reads a public, completed match of the signed-in account to verify the production path"]
#[tokio::test(flavor = "current_thread")]
async fn check_live_archive() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let local = lcu::discover().ok().expect("Local client");
    let c = lcu::Lcu::new(&local).ok().unwrap();
    let me: V = c
        .get("/lol-summoner/v1/current-summoner")
        .await
        .ok()
        .unwrap();
    let owner = text(&me["puuid"]);
    let api = Api::new(
        Arc::new(crate::client::Link::local_test(c)),
        1,
        owner.into(),
        1,
    );
    let own = api.read("history", owner).await.unwrap();
    let g = history(&own, owner)
        .unwrap()
        .into_iter()
        .find(|g| matches!(g.queue, 400 | 420 | 430 | 440 | 490))
        .unwrap();
    let full = api.read("game", &g.id.to_string()).await.unwrap();
    let mut key = "";
    let mut hero = 0;
    for rec in arr(&full["participantIdentities"]) {
        let k = text(&rec["player"]["puuid"]);
        if !k.is_empty()
            && rec["player"]["nameVisibilityType"] != "HIDDEN"
            && let Some(m) = game(&full, k)
            && m.jungler
        {
            key = k;
            hero = m.hero;
            break;
        }
    }
    assert!(!key.is_empty());
    let who = api.read("profile", key).await.unwrap();
    assert_ne!(who["privacy"], "PRIVATE");
    let raw = api.read("history", key).await.unwrap();
    let platform = text(&raw["platformId"]);
    let mut p = Profile::new("anonymous".into(), 1);
    p.games = history(&raw, key).unwrap();
    assert_eq!(p.games.len(), 50);
    for g in p.games.iter_mut().filter(|g| g.valid && g.jungler) {
        if let Err(e) = api.analyze(platform, g).await {
            assert!(!e.contains("429"));
        }
        tokio::time::sleep(std::time::Duration::from_millis(240)).await;
    }
    let before = p.details();
    let scan = Scan::new(&p.games, hero);
    p.depth = api.older_games(scan, platform, key).await;
    let now = Scout::context(p.scouting(), 0, hero, 0);
    println!(
        "Visible rows {}. Scanned {}. Loaded {} -> {}. Complete {} same {}. Interrupted {}. Failures {}.",
        p.games.len(),
        p.depth.scanned,
        before,
        p.details(),
        now.complete,
        now.same_hero,
        p.depth.unavailable,
        p.depth.failures
    );
    assert!(!p.depth.unavailable);
    assert_eq!(p.games.len(), 50);
    assert!(p.depth.scanned > 50 && p.depth.scanned <= 200);
    assert!(p.details() > before);
    assert!(now.complete >= 50 || p.depth.scanned == 200);
}

fn row(id: i64) -> V {
    json!({"gameType":"MATCHED_GAME","gameMode":"CLASSIC","queueId":420,"mapId":11,
    "gameId":id,"gameCreation":10000-id,"platformId":"HN1","participants":[
        {"championId":78,"teamId":100,"puuid":"visible","participantId":1,"spell2Id":11},
        {"championId":121,"teamId":200,"puuid":"other","participantId":6,"spell1Id":11}]})
}
fn recent50() -> Vec<Game> {
    (1..=50)
        .map(|id| Game {
            id,
            created: 10000 - id,
            ..Default::default()
        })
        .collect()
}
#[test]
fn pages_do_not_shift_history_or_mix_players() {
    let mut p = Profile::new("name".into(), 1);
    p.games = recent50();
    let mut scan = Scan::new(&p.games, 78);
    assert!(scan.candidate(&row(50), "visible", "HN1").is_none());
    let mut aram = row(51);
    aram["queueId"] = json!(450);
    assert!(scan.candidate(&aram, "visible", "HN1").is_none());
    let mut two = row(52);
    two["participants"][1]["teamId"] = json!(100);
    assert!(scan.candidate(&two, "visible", "HN1").is_none());
    for i in 53..=202 {
        if let Some(g) = scan.candidate(&row(i), "visible", "HN1") {
            assert_eq!(g.history_rank as i64, i - 1);
            assert_eq!(g.pid, 1);
            scan.data.older.push(g);
        }
    }
    p.depth = scan.data;
    assert_eq!(p.depth.scanned, 200);
    assert_eq!(p.games.len(), 50);
    assert_eq!(p.scouting().last().unwrap().id, 200);
    assert_eq!(p.depth.older.len(), 148);
    assert!(!p.depth.unavailable);
    let mut off_region = Scan::new(&p.games, 0);
    assert!(off_region.candidate(&row(51), "visible", "HN10").is_none());
    assert!(off_region.data.unavailable);
    assert!(crate::archive::region("bad.host").is_none());
}
#[test]
fn only_complete_games_fill_the_two_goals() {
    use crate::depth::Goal;
    let mut goal = Goal::new(78);
    let mut g = Game {
        hero: 121,
        analysis: Some(Jungle {
            observed: 4,
            ..Default::default()
        }),
        ..Default::default()
    };
    goal.observe(&g);
    assert_eq!(goal.complete, 0);
    g.analysis.as_mut().unwrap().observed = 14;
    for _ in 0..50 {
        goal.observe(&g)
    }
    assert!(!goal.want(121) && goal.want(78) && !goal.done());
    g.hero = 78;
    for _ in 0..15 {
        goal.observe(&g)
    }
    assert!(goal.done());
    let mut any = Goal::new(0);
    for _ in 0..50 {
        any.observe(&g)
    }
    assert!(any.done());
}
#[test]
fn distant_samples_keep_ordinal_and_weight() {
    let mut games = recent50();
    for rank in [50, 100, 199] {
        games.push(Game {
            hero: 78,
            team: 100,
            history_rank: rank,
            analysis: Some(Jungle {
                observed: 14,
                takedowns: vec![(121, 0, 1300, 8000)],
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    let old = Scout::context(games[..50].iter(), 0, 78, 100);
    let now = Scout::context(games.iter(), 0, 78, 100);
    assert_eq!(old.forecast(), None);
    assert_eq!(now.forecast(), Some((0, 121, 121)));
    assert_eq!(now.n, 3);
}
