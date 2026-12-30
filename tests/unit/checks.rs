use super::{analysis::*, gameplay::*};
use super::{
    profile::{Reward, history},
    state::{Bus, State},
};
use serde_json::{Value as V, json};
use std::{fs, path::Path};
#[path = "../jungle/baseline031.rs"]
mod baseline;
#[path = "../jungle/replay.rs"]
mod replay;
fn isolated() -> State {
    let (tx, _) = tokio::sync::mpsc::unbounded_channel();
    State::new(Bus(tx), Default::default(), Default::default(), true)
}
#[tokio::test(flavor = "current_thread")]
async fn visible_roster_reuse_and_round_isolation() {
    let mut s = isolated();
    s.demo = false;
    s.prefs.online = false;
    // No supervisor and no client. All fake lookups stay in this isolated runtime.
    let allies = (0..5)
        .map(|i| json!({"puuid":format!("team{i}"),"championId":i+1}))
        .collect::<Vec<_>>();
    let enemies = (0..5)
        .map(|i| json!({"puuid":format!("enemy{i}"),"championId":i+8}))
        .collect::<Vec<_>>();
    let draft = json!({"key":3,"me":allies[0],"phase":"ChampSelect","draft":{"id":"a","gameId":321,"myTeam":allies,"theirTeam":[{"nameVisibilityType":"HIDDEN","puuid":"excluded"}]}});
    s.apply(draft.clone());
    s.apply(draft.clone());
    assert!(s.show_select);
    assert_eq!(s.history_calls, 5);
    assert_eq!(s.people.len(), 5);
    assert!(!s.profiles.contains_key("excluded"));
    let old = s.api.clone();
    let mut game = json!({"key":3,"me":allies[0],"gameId":988,"mode":"CLASSIC","phase":"GameStart","teamOne":enemies,"teamTwo":allies});
    for p in s.profiles.values_mut() {
        p.loading = false;
        p.fetched -= std::time::Duration::from_secs(250)
    }
    s.apply(game.clone());
    assert_eq!(s.history_calls, 10);
    assert_eq!(s.people.len(), 10);
    assert!(!s.show_select);
    assert!(!s.people[0].enemy);
    assert_eq!(s.people[0].id, "team0");
    game["phase"] = json!("InProgress");
    s.apply(game.clone());
    assert_eq!(s.history_calls, 10);
    assert_eq!(s.phase(), "InProgress");
    assert!(old.ok());
    game["me"] = json!({"puuid":"other"});
    game["phase"] = json!("Lobby");
    s.apply(game);
    assert!(!old.ok());
    assert!(s.profiles.is_empty());
    assert!(s.study.modal.is_none());
}
#[test]
fn rewards_picks_and_confirmation() {
    let mut r=Reward::parse("missions",&json!({"id":"x","status":"SELECT_REWARDS","rewards":[{"rewardGroup":"x1"},{"rewardGroup":"x2"}],"rewardStrategy":{"selectMaxGroupCount":1}})).unwrap();
    r.toggle(0);
    r.toggle(1);
    assert_eq!(r.selected, vec!["x2"]);
    r.toggle(1);
    assert!(r.selected.is_empty());
    let mut s = isolated();
    s.gifts.push(r);
    s.confirming = true;
    s.command("reward", 0, "0".into());
    assert!(!s.confirming);
    assert_eq!(s.gifts[0].selected, vec!["x1"]);
    assert!(
        Reward::parse(
            "events",
            &json!({"eventId":"y","eventInfo":{"unclaimedRewardCount":0}})
        )
        .is_none()
    );
}
#[test]
fn canceled_swap_and_prediction_sample_size() {
    let s = isolated();
    let a = s.api;
    assert!(!a.allows_swap(0));
    a.current_swap
        .store(9, std::sync::atomic::Ordering::Release);
    assert!(a.allows_swap(9));
    a.current_swap
        .store(10, std::sync::atomic::Ordering::Release);
    assert!(!a.allows_swap(9));
    let mut j = Jungle {
        first_lane: vec![225, 199],
        ..Default::default()
    };
    assert!(crate::scouting::window(&j.first_lane).contains("不足"));
    j.first_lane.extend([170, 297, 210]);
    assert!(crate::scouting::window(&j.first_lane).contains("3:19–3:45"));
}
#[test]
fn offline_sending_is_disabled() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    s.command("send", 0, "".into());
    assert!(!s.sending);
    s.command("page", 1, "".into());
    assert_eq!(s.page, 1);
}
#[test]
fn fifty_game_profile_cost() {
    let doc = read(&format!("{BASE}/current-summoner-matches.json"));
    let id = text(&doc["games"]["games"][0]["participantIdentities"][0]["player"]["puuid"]);
    let mut costs = Vec::new();
    for i in 0..241 {
        let start = std::time::Instant::now();
        let gs = history(std::hint::black_box(&doc), id).unwrap();
        let s = std::hint::black_box(summary(gs.iter()));
        let cost = start.elapsed().as_nanos();
        assert_eq!(s.n, 50);
        if i >= 40 {
            costs.push(cost)
        }
    }
    costs.sort_unstable();
    println!(
        "Rust 50 matches 201 runs median_ns={} p95_ns={}",
        costs[100], costs[190]
    );
}
const BASE: &str = "tests/fixtures/match-history";
fn read(p: &str) -> V {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}
#[test]
fn compare_v6_stats() {
    let refs: Vec<V> = serde_json::from_slice(include_bytes!("../reference.json")).unwrap();
    let mut errors = vec![];
    let mut jungle = 0;
    let mut count = 0;
    for r in &refs {
        let file = text(&r["file"]);
        let slot = num(&r["slot"]) as usize;
        let mut gs = vec![];
        if file.starts_with("current") {
            let recent = read(&format!("{BASE}/{file}"));
            let data = arr(&recent["games"]["games"]);
            let puuid = text(&data[0]["participantIdentities"][slot]["player"]["puuid"]);
            gs.extend(data.iter().filter_map(|g| game(g, puuid)));
        } else {
            let g = read(&format!("{BASE}/games/{file}"));
            let mut row = game(
                &g,
                text(&g["participantIdentities"][slot]["player"]["puuid"]),
            )
            .unwrap();
            let path = format!("{BASE}/timelines/{file}");
            if Path::new(&path).exists() {
                let t = read(&path);
                // V6 compatibility belongs to the frozen 0.3.1 reader. New labels
                // have their own tests and do not overwrite the old oracle.
                let p = arr(&g["participants"])
                    .iter()
                    .find(|p| p["participantId"] == row.pid)
                    .unwrap();
                row.jungler = row.map == 11 && (p["spell1Id"] == 11 || p["spell2Id"] == 11);
                if row.jungler {
                    row.analysis = baseline::analyze_time(&row, &t);
                }
                crate::facts::timeline(&mut row, &t);
            }
            gs.push(row);
        }
        let a = summary(gs.iter());
        let mut ok = true;
        let stats = crate::facts::Metrics::calculate(&gs, &a);
        let tags = &r["tags"];
        assert_eq!(tags["flash"], json!(stats.flash));
        assert_eq!(tags["streak"], stats.streak);
        assert_eq!(tags["pings"].as_f64(), stats.pings);
        assert_eq!(tags["solo"].as_f64(), stats.solo);
        assert_eq!(tags["early"].as_f64(), stats.early, "early {file} {slot}");
        for (i, score) in stats.score.iter().enumerate() {
            assert!(
                (score - tags["parts"][i].as_f64().unwrap()).abs() < 1e-8,
                "score {file} {slot} {i}"
            );
        }
        if stats.teams > 0 {
            for (i, share) in stats.shares.iter().enumerate() {
                assert!(
                    (share - tags["shares"][i].as_f64().unwrap()).abs() < 1e-8,
                    "share {file} {slot} {i}"
                );
            }
            if let Some(eff) = stats.efficiency
                && let Some(expected) = tags["efficiency"].as_f64()
            {
                assert!((eff - expected).abs() < 1e-8, "eff {file} {slot}")
            }
        }
        for (k, v) in [
            ("cs", stats.cs),
            ("conversion", stats.conversion),
            ("vision", stats.vision.unwrap_or_default()),
        ] {
            assert!(
                (tags[k].as_f64().unwrap() - v).abs() < 1e-8,
                "{k} {file} {slot}"
            );
        }
        for (k, v) in [
            ("n", a.n as f64),
            ("wr", a.wr),
            ("kda", a.kda),
            ("kp", a.kp),
            ("score", a.score),
        ] {
            let original = r[k].as_f64().unwrap();
            if !v.is_finite() || (original - v).abs() > 1e-8 {
                ok = false;
                errors.push(format!("{file} {slot} {k}: {v} v6={original}"))
            }
        }
        let j = Jungle::aggregate(gs.iter());
        let v = &r["jungle"];
        if v.is_object() {
            jungle += 1;
            assert_eq!(j.n, 1);
            assert_eq!(v["zones"], json!(j.zones));
            assert_eq!(v["ganks"], json!(j.ganks));
            assert_eq!(v["first"], json!(j.early));
            for (i, team) in ["blue", "red", "blueInvade", "redInvade"]
                .iter()
                .enumerate()
            {
                for (k, c) in ["blue", "wolves", "red", "raptors"].iter().enumerate() {
                    assert_eq!(v["camp"][*team][*c], j.camp[i][k])
                }
            }
            assert_eq!(v["obj"], json!(j.obj));
            assert_eq!(v["drake"], j.first);
            assert!((v["at"].as_f64().unwrap_or_default() - j.times[0]).abs() < 0.001);
            assert_eq!(v["points"], j.points.iter().filter(|p| p.2 > 0).count());
        } else {
            assert_eq!(j.n, 0)
        }
        count += usize::from(ok)
    }
    println!(
        "V6 reference {count}/{} rows, {jungle} jungle timelines",
        refs.len()
    );
    assert!(
        errors.is_empty(),
        "{:?}",
        errors.iter().take(8).collect::<Vec<_>>()
    );
    assert_eq!(count, 165);
    assert_eq!(jungle, 8)
}
fn draft(f: &V) -> V {
    json!({"phase":"ChampSelect","gameId":777,"draft":f,"picks":[53,104,112]})
}
#[test]
fn compare_six_v6_bench_checkpoints() {
    let f: V = serde_json::from_slice(include_bytes!("../draft.json")).unwrap();
    let refs = read("tests/fixtures/v6-replay.json");
    let refs = arr(&refs);
    let board = |i: usize| Board::read(&draft(&f[i]));
    let mut w = Watch::default();
    let mut log = vec![];
    let check = |i: usize, w: &Watch, b: &Board, log: &Vec<i64>| {
        let v = &refs[i];
        assert_eq!(v["calls"], json!(log));
        assert_eq!(v["held"], b.held);
        assert_eq!(v["target"], w.target);
        assert_eq!(
            v["status"],
            if w.pending > 0 {
                "pending"
            } else if w.failed {
                "failed"
            } else {
                "idle"
            }
        );
    };
    w.choose(53);
    for i in 0..4 {
        assert!(w.tick(&board(i), &[], 10).is_none())
    }
    let fire = |w: &mut Watch, b: Board, t, log: &mut Vec<i64>| {
        let msg = w.tick(&b, &[], t).unwrap();
        log.push(num(&msg["target"]));
    };
    fire(&mut w, board(4), 30, &mut log);
    w.tick(&board(5), &[], 100);
    check(0, &w, &board(5), &log);
    w.choose(104);
    fire(&mut w, board(5), 150, &mut log);
    let old = w.token;
    w.tick(&board(6), &[], 200);
    check(1, &w, &board(6), &log);
    w.choose(112);
    fire(&mut w, board(6), 240, &mut log);
    w.fail(old, "late".into());
    check(2, &w, &board(6), &log);
    let mut changed = board(6);
    changed.held = 112;
    changed.entries.retain(|&v| v != 112);
    w.tick(&changed, &[], 300);
    check(3, &w, &changed, &log);
    w.choose(104);
    fire(&mut w, board(5), 380, &mut log);
    assert!(w.tick(&board(5), &[], 2379).is_none());
    assert_eq!(w.pending, 104);
    assert!(w.tick(&board(5), &[], 2380).is_none());
    check(4, &w, &board(5), &log);
    w.choose(104);
    fire(&mut w, board(5), 2500, &mut log);
    for i in 6..13 {
        assert!(w.tick(&board(i), &[], 2600 + i as u64 * 200).is_none())
    }
    check(5, &w, &board(12), &log);
    assert!(!board(12).open);
    w.clear();
    assert_eq!(w.target, 0);
    println!("V6 bench 6/6, calls {log:?}")
}
#[test]
fn bench_modes() {
    let f: V = serde_json::from_slice(include_bytes!("../draft.json")).unwrap();
    let mut s = draft(&f[5]);
    s["mode"] = json!("ARURF");
    s["draft"]["queueId"] = json!(900);
    let mut w = Watch::default();
    assert!(w.tick(&Board::read(&s), &[53, 104], 0).is_none());
    assert!(w.tick(&Board::read(&s), &[104, 53], 0).is_some());
    w.pause();
    assert!(w.tick(&Board::read(&s), &[104], 1).is_none());
    for k in ["isSpectating", "isCustomGame", "benchEnabled"] {
        let mut t = s.clone();
        t["draft"][k] = json!(k != "benchEnabled");
        assert!(!Board::read(&t).enabled)
    }
    let mut next = s.clone();
    next["draft"]["id"] = json!("new");
    assert!(reset(&s, &next))
}
#[test]
fn ready_once() {
    let mut a = Accept::default();
    let s = json!({"phase":"ReadyCheck","ready":{"playerResponse":"None","state":"InProgress"}});
    assert!(!a.tick(&s, true, 2, 1));
    assert!(a.tick(&s, true, 2, 2001));
    assert!(!a.tick(&s, true, 2, 5001));
    a.tick(&V::Null, true, 0, 5002);
    a.done = true;
    assert!(!a.tick(&s, true, 0, 5200))
}

#[test]
fn live_header_distinguishes_red_allies_and_unknown_sides() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    s.demo = false;
    s.snap = json!({"teamOne":[{"puuid":"sample6"}],"teamTwo":[{"puuid":"sample0"}]});
    // Two opponents with a shared history must only appear under their own header.
    let shared = s.profiles["sample6"].games.clone();
    s.profiles.get_mut("sample5").unwrap().games = shared;
    let ours = crate::live::team_header(&s, false);
    let theirs = crate::live::team_header(&s, true);
    assert!(ours.side && ours.title == "红队" && ours.sub.is_empty());
    assert!(!theirs.side && theirs.title == "蓝队" && theirs.sub.contains("半夏微凉"));
    assert_eq!(ours.wr, "55%");
    assert_eq!(ours.kda, "2.98");
    s.snap = json!({"phase":"ChampSelect"});
    assert_eq!(crate::live::team_header(&s, false).title, "我方");
    assert_eq!(crate::live::team_header(&s, true).title, "对方");
}
#[test]
fn live_card_parses_both_rank_formats_and_short_history() {
    use crate::profile::{queue_rank, rank};
    let r = json!({"queueMap":{"RANKED_SOLO_5x5":{"tier":"GOLD","division":"III","leaguePoints":28}},
       "queues":[{"queueType":"RANKED_FLEX_SR","tier":"EMERALD","division":"I","leaguePoints":37}]});
    assert_eq!(rank(&r), "黄金 III · 28 LP");
    assert_eq!(queue_rank(&r, "RANKED_FLEX_SR"), "翡翠 I · 37 LP");
    assert_eq!(queue_rank(&V::Null, "RANKED_FLEX_SR"), "暂无排位");
    let data = json!({"games":[{"gameId":5,"gameType":"MATCHED_GAME","gameCreation":1798356600000i64,"queueId":420,"gameDuration":1200,
        "participantIdentities":[{"participantId":3,"player":{"puuid":"player"}}],
        "participants":[{"participantId":3,"teamId":100,"championId":99,"stats":{"totalMinionsKilled":120,"visionScore":19,"gameEndedInEarlySurrender":true}}]}]});
    let games = history(&data, "player").unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].played.len(), 11);
    assert_eq!(games[0].vision, Some(19.));
    assert_eq!(games[0].cs_per_min, 6.);
    assert!(games[0].neutral);
    assert_eq!(summary(games.iter()).n, 0);
    assert_eq!(local_match_time(0), "");
}

#[test]
fn all_player_card_tags_and_switches() {
    use slint::Model;
    let mut s = isolated();
    crate::demo::populate(&mut s);
    let imgs = crate::view::Images::default();
    let mut mask = 0u32;
    let mut demo = vec![];
    for i in 0..11 {
        let id = format!("sample{}", i % 10);
        if i == 10 {
            let p = s.profiles.get_mut(&id).unwrap();
            p.private = true;
            p.summary.wr = 0.85;
            p.summary.score = 8.08;
        }
        let project = |s: &State| {
            let mut card = crate::Player::default();
            card.info.key = id.clone().into();
            crate::tags::fill(
                &mut card,
                s,
                &s.profiles[&id],
                &imgs,
                &crate::tags::groups(s),
                crate::tags::iqr(s),
            );
            card
        };
        let card = project(&s);
        let p = &s.profiles[&id];
        let m = crate::facts::Metrics::calculate(&p.games, &p.summary);
        let labels = card
            .badges
            .iter()
            .map(|c| c.title.to_string())
            .collect::<Vec<_>>();
        let a = &p.summary;
        demo.push(json!({"tags":labels,"stats":{"count":m.n,"winLoss":{"all":{"winRate":a.wr,"count":m.n,"wins":(a.wr*m.n as f64).round(),"losses":m.n as f64-(a.wr*m.n as f64).round(),"winningStreak":m.streak.max(0),"losingStreak":(-m.streak).max(0)}},
        "spells":{"flashOnD":m.flash[0],"flashOnF":m.flash[1]},"detailsCount":m.early_n,"details":{"avgEarlyDeathsWithEnemyJunglerInvolved":m.early},
        "akariScore":{"total":a.score,"extraordinary":a.score>=8.0,"outstanding":a.score>=6.5},
        "summary":{"avgKda":a.kda,"avgChampionDamagePercentageOfTeam":m.shares[0],"avgDamageTakenPercentageOfTeam":m.shares[1],"avgGoldPercentageOfTeam":m.shares[2],
        "avgCsPerMinute":m.cs,"avgCsPercentageOfTeam":m.shares[3],"avgDamageGoldEfficiency":m.conversion,"avgKillDamageEfficiency":m.efficiency,
        "avgEnemyMissingPings":m.pings,"avgSoloKills":m.solo,"avgVisionScore":m.vision}}}));
        for chip in card.badges.iter() {
            mask |= 1 << chip.kind;
            s.prefs.card_tags = 1 << chip.kind;
            let single = project(&s);
            assert_eq!(single.badges.row_count(), 1);
            assert_eq!(single.badges.row_data(0).unwrap().title, chip.title);
        }
        s.prefs.card_tags = 0;
        assert_eq!(project(&s).badges.row_count(), 0);
        s.prefs.card_tags = crate::tags::ALL;
    }
    assert_eq!(mask, crate::tags::ALL);
    // Actual text from V6's TagsArea.vue rendered with these same ten simulated
    // profiles. V6 orders seats by lane, while populate() starts with each jungler.
    let reference: Vec<V> = serde_json::from_slice(include_bytes!("../v6-card-tags.json")).unwrap();
    for (index, seat) in [1usize, 0, 2, 3, 4, 6, 5, 7, 8, 9].into_iter().enumerate() {
        assert_eq!(reference[index], demo[seat]["tags"]);
    }
    println!(
        "V6 card labels 10/10 players, {} labels in order",
        reference.iter().map(|t| arr(t).len()).sum::<usize>()
    );
    if std::env::var_os("AKARI_EXPORT_DEMO_TAGS").is_some() {
        fs::create_dir_all(".build").unwrap();
        fs::write(
            ".build/demo-tags.json",
            serde_json::to_vec_pretty(&demo).unwrap(),
        )
        .unwrap();
    }
    println!("All 21 player tags triggered, filtered individually and hidden");
}

#[test]
fn encounter_labels_and_premades_do_not_mix_players() {
    use slint::Model;
    let mut s = isolated();
    crate::demo::populate(&mut s);
    let imgs = crate::view::Images::default();
    let relation = |s: &State| {
        let mut card = crate::Player::default();
        card.info.key = "sample1".into();
        crate::tags::fill(
            &mut card,
            s,
            &s.profiles["sample1"],
            &imgs,
            &[],
            crate::tags::iqr(s),
        );
        let chip = card.badges.iter().find(|c| c.kind == 4).unwrap();
        (chip.title.to_string(), card.met.row_count())
    };
    assert_eq!(relation(&s), ("遇到过".into(), 1));
    s.profiles.get_mut("sample1").unwrap().games[0].id = 10000;
    assert_eq!(relation(&s), ("上局队友".into(), 2));
    s.profiles.get_mut("sample1").unwrap().games[0].team = 200;
    assert_eq!(relation(&s), ("上局对手".into(), 2));
    s.remember_encounters();
    s.remember_encounters();
    s.profiles.get_mut("sample1").unwrap().games.clear();
    assert_eq!(relation(&s), ("遇到过".into(), 2));
    let groups = crate::tags::groups(&s);
    assert_eq!(groups.len(), 1);
    assert!(groups[0].enemy);
    assert_eq!(groups[0].header.title, "2 黑");
    for key in ["sample8", "sample9"] {
        s.profiles.get_mut(key).unwrap().summary.wr = 0.2
    }
    assert_eq!(crate::tags::groups(&s)[0].header.extra, "败率队");
    for key in ["sample7", "sample8", "sample9"] {
        let p = s.profiles.get_mut(key).unwrap();
        p.summary.wr = if key == "sample7" { 0.9 } else { 0.6 };
        for (i, g) in p.games.iter_mut().take(5).enumerate() {
            g.id = 10400 + i as i64;
            g.win = true
        }
    }
    assert_eq!(crate::tags::groups(&s)[0].header.extra, "胜率队");
}

#[test]
fn history_menu_retains_context_and_handles_empty_or_closed_tabs() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    s.open_profile("sample0".into());
    s.command("q-page", 3, String::new());
    s.prepare_history();
    assert_eq!(s.study.page, 3);
    assert_eq!(s.study.boards.len(), 10);
    s.command("q-expand", 0, "10030".into());
    s.command("q-tab", 0, "sample1".into());
    assert_eq!(s.study.expanded, 0);
    assert_eq!(s.study.page, 0);
    s.command("q-filter", 420, String::new());
    s.command("q-result", 1, String::new());
    let filtered = s.games(&s.profiles["sample1"].games);
    assert!(!filtered.is_empty() && filtered.iter().all(|g| g.queue == 420 && g.win));
    s.command("q-tab", 0, "sample0".into());
    assert_eq!(s.study.page, 3);
    assert_eq!(s.filter, 0);
    assert_eq!(s.study.result, 0);
    s.command("q-close", 0, "sample0".into());
    assert_eq!(s.focus, "sample1");
    assert_eq!(s.filter, 420);
    assert_eq!(s.study.result, 1);
    s.command("q-hero", 9999, String::new());
    s.prepare_history();
    assert!(s.games(&s.profiles["sample1"].games).is_empty());
    assert_eq!(s.study.page, 0);
    s.command("q-reset", 0, String::new());
    assert_eq!(s.games(&s.profiles["sample1"].games).len(), 50);
    s.command("q-close", 0, "sample1".into());
    assert!(s.focus.is_empty() && s.study.tabs.is_empty());
    s.command("search", 0, "星港".into());
    assert_eq!(s.focus, "sample1");
    s.command("q-size", 50, String::new());
    s.prepare_history();
    assert_eq!(s.study.page_size(), 50);
}
#[test]
fn lane_events_exclude_walkbys_multikills_and_unobserved_frames() {
    use crate::scouting::{Scout, points};
    let mut j = Jungle {
        n: 1,
        observed: 14,
        // Use an actual bottom-lane point. (11000,3000) is a river entrance.
        points: vec![(2100, 11500, 3), (11000, 1700, 8), (7000, 7000, 12)],
        ..Default::default()
    };
    let a = Scout::read([&j].into_iter(), 0);
    assert_eq!(a.hits, [0; 3]);
    assert_eq!(a.lanes, [1, 1, 1]);
    assert!(a.short().1.contains("暂不估时"));
    j.takedowns = vec![
        (154, 2, 12000, 2300),
        (163, 2, 12000, 2200),
        (240, 0, 1800, 12000),
        (241, 2, 12100, 2000),
        (481, 1, 6000, 5900),
    ];
    let no_data = Jungle::default();
    let a = Scout::read([&j, &no_data].into_iter(), 0);
    assert_eq!(a.n, 1);
    assert_eq!(a.hits, [1, 1, 1]);
    assert_eq!(a.repeat, [0, 0, 1]);
    assert_eq!(a.openings, [0, 0, 1]);
    assert_eq!(a.times[2], [154]);
    for (i, hits, kills) in [(1, [1, 0, 1], 3), (2, [0, 0, 1], 1), (3, [0, 1, 0], 1)] {
        let a = Scout::read([&j].into_iter(), i);
        assert_eq!(a.hits, hits);
        assert_eq!(a.seen, 1);
        assert_eq!(points(&j, i).iter().filter(|p| p.kill).count(), kills);
    }
    let a = Scout::read([&j, &j, &j].into_iter(), 0);
    assert!(a.short().0.contains("下路"));
    assert!(a.short().1.contains("2:34"));
    let b = Scout::read([&j, &j].into_iter(), 0);
    assert!(b.short().1.contains("暂不估时"));
}
#[test]
fn match_timeline_uses_participant_ids_and_team_totals() {
    use crate::query::{Line, asset_path, record, review};
    let rows = [
        Line {
            pid: 7,
            team: 100,
            ..Default::default()
        },
        Line {
            pid: 2,
            team: 200,
            ..Default::default()
        },
    ];
    let t = json!({"frames":[{"timestamp":60000,"participantFrames":{"7":{"totalGold":1100,"xp":500},"2":{"totalGold":1050,"xp":555}},"events":[{"type":"CHAMPION_KILL","killerId":7,"victimId":2,"timestamp":47321},{"type":"ITEM_PURCHASED","participantId":7,"itemId":1036,"timestamp":6000}]}]});
    let r = review(&t, &rows);
    assert_eq!(r.chart, [[60, 1100, 1050, 500, 555]]);
    let mut partial = t.clone();
    partial["frames"][0]["participantFrames"]["2"] = V::Null;
    let incomplete = review(&partial, &rows);
    assert!(incomplete.chart.is_empty());
    assert!(crate::review::series(&incomplete, &rows, 0, 0).is_empty());
    assert_eq!(
        crate::review::series(&incomplete, &rows, 7, 0),
        [(60, 1100)]
    );
    assert_eq!(r.events[0], (47, 7, 2, "击杀".into()));
    assert_eq!(r.builds[0], (6, 7, 1036, "购买".into()));
    assert!(asset_path(
        "/lol-game-data/assets/ASSETS/Items/Icons2D/3031_Infinity_Edge.png"
    ));
    for v in [
        "/lol-game-data/assets/../foo.png",
        "http://other/1.png",
        "/lol-game-data/assets/v1/1.json",
        "/lol-game-data/assets/1.png?x",
    ] {
        assert!(!asset_path(v))
    }
    let rec = record(
        &json!({"queues":[{"queueType":"test","wins":7,"losses":3,"highestTier":"EMERALD","highestDivision":"II"}]}),
        "test",
    );
    assert_eq!(rec.1, "翡翠 II");
    assert!(rec.0.contains("70%"));
}
#[test]
fn v6_archived_match_detail_kit_roster_and_timeline() {
    let mut inspected = 0;
    let mut timelines = 0;
    for file in fs::read_dir(format!("{BASE}/games")).unwrap().flatten() {
        let path = file.path();
        if path.extension().is_none_or(|v| v != "json") {
            continue;
        }
        let raw = read(path.to_str().unwrap());
        let lines = crate::query::roster(&raw);
        if lines.len() != 10 || raw["mapId"] != 11 {
            continue;
        }
        assert!(
            lines
                .iter()
                .all(|p| p.pid > 0 && p.hero > 0 && p.kit.spells[0] > 0)
        );
        assert!(lines.iter().any(|p| p.kit.items.iter().any(|id| *id > 0)));
        inspected += 1;
        let time = Path::new(BASE).join("timelines").join(file.file_name());
        if time.exists() {
            let t = read(time.to_str().unwrap());
            let replay = crate::query::review(&t, &lines);
            if !replay.chart.is_empty()
                && !replay.events.is_empty()
                && lines.iter().any(|p| p.kit.runepage[2] > 0)
            {
                timelines += 1
            }
        }
    }
    println!("V6 detail rosters={inspected} runes_event_timeline={timelines}");
    assert!(inspected > 0 && timelines > 0)
}

#[test]
fn live_review_keeps_profile_context_and_ignores_closed_results() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    s.open_profile("sample2".into());
    s.command("q-page", 1, String::new());
    let old = s.profiles["sample2"].games[10].id;
    s.command("q-expand", 0, old.to_string());
    s.command("q-section", 5, String::new());
    s.command("page", 0, String::new());
    let key = s.profiles["sample0"].games[0].id;
    s.command("match", 0, format!("sample0\n{key}"));
    s.prepare_history();
    assert_eq!(s.study.review_cursor(), (key, 0, 0));
    assert_eq!(s.study.modal.as_ref().unwrap().owner, "sample0");
    assert_eq!(s.study.boards[&key].len(), 10);
    s.command("q-section", 2, String::new());
    s.prepare_history();
    assert!(!s.study.reviews[&key].events.is_empty());
    assert_eq!(s.study.review_cursor(), (key, 2, 0));
    s.command("close-match", 0, String::new());
    s.study.boards.insert(key, vec![]); // a late network result only updates the cache
    s.prepare_history();
    assert!(s.study.modal.is_none());
    assert_eq!(s.focus, "sample2");
    assert_eq!(s.study.page, 1);
    assert_eq!(s.study.review_cursor(), (old, 5, 0));
    s.command("match", 0, format!("sample0\n{key}"));
    s.prepare_history();
    assert_eq!(s.study.boards[&key].len(), 10);
    s.command("q-tab", 0, "sample2".into());
    s.prepare_history();
    assert_eq!(s.page, 1);
    assert!(s.study.modal.is_none());
    assert_eq!(s.study.review_cursor(), (old, 5, 0));
}
#[test]
fn historical_encounter_can_open_without_recent_slot() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    let mut other = s.profiles["sample1"].games[0].clone();
    other.id = 5_000_000_300;
    s.met
        .insert("sample1".into(), vec![(Game::default(), other)]);
    s.command("match", 0, "sample1\n5000000300".into());
    s.prepare_history();
    assert_eq!(s.study.review_cursor().0, 5_000_000_300);
    assert_eq!(s.study.boards[&5_000_000_300].len(), 10);
    s.command("close-match", 0, String::new());
    s.command("match", 0, "sample0\n5000000300".into());
    s.prepare_history();
    assert!(s.study.modal.is_none());
}
#[test]
fn previous_preferences_load_without_removed_options() {
    let old = json!({"cd":true,"countdown":false,"reverse":true,"auto":true,"delay":7,"shortcuts":true,"wishes":[104]});
    let preferences: crate::state::Prefs = serde_json::from_value(old).unwrap();
    assert!(preferences.shortcuts && preferences.auto);
    assert_eq!(preferences.delay, 7);
    assert_eq!(preferences.wishes, [104]);
    let saved = serde_json::to_value(preferences).unwrap();
    for removed in ["cd", "reverse", "countdown"] {
        assert!(saved.get(removed).is_none())
    }
}

#[test]
fn tab_actions_keep_the_active_player_and_isolate_recent_visits() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    for key in ["sample1", "sample2", "sample3"] {
        s.command("q-tab", 0, key.into());
    }
    s.command("desk-tab", 0, "sample2".into());
    assert_eq!(s.study.tabs[0], "sample2");
    s.command("desk-pin", 0, "sample3".into());
    assert_eq!(s.desk.pins, ["sample3"]);
    s.command("desk-close", 2, "sample1".into());
    assert_eq!(s.focus, "sample1");
    assert!(!s.study.tabs.contains(&"sample3".into()));
    s.command("desk-close", 1, "sample1".into());
    assert_eq!(s.study.tabs, ["sample1"]);
    s.command("desk-clear", 0, String::new());
    assert!(s.study.recent.is_empty() && s.desk.pins.is_empty());
    assert_eq!(s.focus, "sample1");
}
#[test]
fn peer_and_time_filter_use_only_loaded_rosters_and_follow_tabs() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    s.command("q-tab", 0, "sample1".into());
    s.prepare_history();
    s.command("desk-hours", 12, "".into());
    s.command("desk-peer", 0, "sample2".into());
    assert_eq!(s.games(&s.profiles["sample1"].games).len(), 3);
    s.command("q-tab", 0, "sample3".into());
    assert!(s.study.peer.is_empty());
    assert_eq!(s.study.hours, 0);
    s.command("q-tab", 0, "sample1".into());
    assert_eq!(s.study.hours, 12);
    assert_eq!(s.study.peer, "sample2");
    s.command("q-reset", 0, "".into());
    assert_eq!(s.games(&s.profiles["sample1"].games).len(), 50);
}
#[test]
fn desired_list_respects_order_and_holding_policy() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    for id in [112, 53, 22] {
        s.command("star", id, String::new())
    }
    s.command("desk-wish", 0, "22".into());
    s.command("list", 0, String::new());
    assert!(s.use_wishes());
    assert_eq!(s.prefs.wishes, [22, 112, 53]);
    s.command("desk-option", 0, "upgrade".into());
    assert!(!s.use_wishes());
    s.board.held = 104;
    assert!(s.use_wishes());
    s.command("target", 112, String::new());
    assert_eq!(s.watch.target, 112);
}
#[test]
fn presets_preview_fields_slot_isolation_and_collision() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    s.command("send-one", 0, "sample2".into());
    assert_eq!(s.lines().len(), 1);
    assert!(s.lines()[0].contains("评分"));
    s.command("desk-field", 2, "".into());
    assert!(!s.lines()[0].contains("评分"));
    s.command("desk-bind", 4, "".into());
    s.command("preset", 3, "".into());
    s.command("text", 0, "first\nsecond".into());
    s.command("desk-bind", 4, "".into());
    assert_eq!(s.desk.bindings[3], 0);
    s.command("desk-bind", 1, "".into());
    assert_eq!(s.hotkey_mask(), (1 << 4) | (1 << 1));
    s.command("desk-template", 0, "new".into());
    s.command("text", 0, "third".into());
    assert_eq!(s.lines(), ["third"]);
    s.command("desk-template", 0, "move".into());
    assert_eq!(s.compose(4), ["first", "second"]);
    assert_eq!(s.desk.bindings[4], 1);
    s.command("desk-template", 0, "delete".into());
    assert_eq!(s.lines(), ["first", "second"]);
    assert!(!serde_json::to_string(&s.prefs).unwrap().contains("first"));
    s.command("desk-interval", 0, "1".into());
    assert_eq!(s.prefs.interval, 500);
}
#[test]
fn timeline_damage_events_skills_and_missing_samples() {
    use crate::query::{Line, review, team_info};
    let roster = [
        Line {
            pid: 3,
            team: 100,
            ..Default::default()
        },
        Line {
            pid: 1,
            team: 200,
            ..Default::default()
        },
    ];
    let data = json!({"frames":[{"timestamp":60000,"participantFrames":{"1":{"xp":25,"totalGold":510},"3":{"xp":52,"totalGold":650,"damageStats":{"totalDamageTaken":31}}},"events":[{"type":"CHAMPION_KILL","timestamp":48900,"victimId":1,"killerId":3,"position":{"x":123,"y":456},"victimDamageReceived":[{"physicalDamage":73},{"physicalDamage":9,"magicDamage":4}]},{"type":"SKILL_LEVEL_UP","timestamp":58900,"participantId":3,"skillSlot":4}]}]});
    let r = review(&data, &roster);
    assert_eq!(crate::review::series(&r, &roster, 0, 0), [(60, 140)]);
    assert_eq!(crate::review::series(&r, &roster, 3, 4), [(60, 31)]);
    assert!(crate::review::series(&r, &roster, 0, 4).is_empty());
    assert_eq!(r.logs[0].0, Some((123, 456)));
    assert!(r.logs[0].1.contains("82"));
    assert_eq!(r.skills[0], (58, 3, "R".into()));
    let game = json!({"teams":[{"teamId":100,"bans":[{"championId":-1},{"championId":53},{"championId":112}]}]});
    assert_eq!(crate::query::team_bans(&game, 100), [53, 112]);
    assert!(crate::query::team_bans(&game, 200).is_empty());
    assert_eq!(
        team_info(&json!({"teams":[{"teamId":200,"towerKills":2}]}), 200),
        "塔 2"
    );
}
#[test]
fn reward_sections_cannot_include_other_sources_in_confirmation() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    for i in 0..3 {
        s.command("reward", i, "-1".into());
    }
    for i in 0..3 {
        let selected: Vec<_> = s
            .gifts
            .iter()
            .filter(|r| r.enabled && crate::messaging::group(&r.source) == i)
            .collect();
        assert_eq!(selected.len(), 1);
    }
    s.command("claim", 0, String::new());
    assert!(!s.claiming && !s.confirming);
}

#[test]
fn small_demo_uses_no_sample_images() {
    let mut s = isolated();
    crate::demo::populate(&mut s);
    assert!(s.icons.is_empty());
    assert_eq!(s.people.len(), 10);
    assert!(!s.champion(s.people[0].hero).is_empty());
}
