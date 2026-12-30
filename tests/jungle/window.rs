//! Paired, walk-forward comparison. No outcome from the target game or a
//! newer game is used for prediction. Ordinary games occupy their own slots.
use super::*;
use crate::depth::{Goal, LIMIT};
use std::collections::{BTreeMap, HashSet};

// Independent copy of the 0.3.2 first-lane scoring rule, not today's Scout.
fn baseline032(rows: &[Game], hero: i64, team: i64) -> Alert {
    let mut times: [Vec<i64>; 3] = Default::default();
    let mut weights = [0; 3];
    let mut latest = None;
    for g in rows {
        let rank = g.history_rank;
        if rank >= 50 {
            break;
        }
        let Some(j) = g.analysis.as_ref().filter(|j| j.covers(4)) else {
            continue;
        };
        let mut parts = g.version.split('.');
        let version = (parts.next(), parts.next());
        let current = *latest.get_or_insert(version);
        let recent = if version == current {
            4
        } else if version.0 == current.0 {
            3
        } else {
            2
        };
        let h = hero > 0 && g.hero == hero;
        let b = team > 0 && g.team == team;
        if j.covers(14)
            && let Some(&(t, i, ..)) = j.takedowns.iter().min_by_key(|e| e.0)
        {
            times[i].push(t);
            weights[i] += recent
                * (100 - rank)
                * (4 + 2 * usize::from(h) + usize::from(b) + 2 * usize::from(h && b));
        }
    }
    let i = (0..3).max_by_key(|i| weights[*i])?;
    if times[i].len() < 3 || (0..3).any(|k| k != i && weights[k] * 100 >= weights[i] * 92) {
        return None;
    }
    times[i].sort_unstable();
    let n = times[i].len() - 1;
    Some((i, times[i][n / 4], times[i][(3 * n).div_ceil(4)]))
}

fn predictions(past: &[Game], rank: i64, hero: i64, team: i64) -> (Scout, Scout) {
    let mut history = Vec::new();
    let mut goal = Goal::new(hero);
    for row in past.iter().take_while(|g| g.created <= rank + LIMIT as i64) {
        assert!(row.created > rank);
        let offset = (row.created - rank - 1) as usize;
        if offset >= 50 && !goal.want(row.hero) {
            continue;
        }
        let mut g = row.clone();
        g.history_rank = offset;
        goal.observe(&g);
        history.push(g);
    }
    let old = Scout::context(
        history.iter().take_while(|g| g.history_rank < 50),
        0,
        hero,
        team,
    );
    assert_eq!(old.forecast(), baseline032(&history, hero, team));
    let new = Scout::context(history.iter(), 0, hero, team);
    assert_eq!(new.complete, goal.complete);
    (old, new)
}

#[derive(Default)]
struct Batch {
    players: HashSet<usize>,
    matches: HashSet<i64>,
    target: [usize; 4],
    before: Scores,
    after: Scores,
    bot_if_alert: [usize; 2],
    fill: [usize; 2],
    paired: [usize; 4],
    changed: [usize; 3],
    depth: [usize; 4],
    enough: [usize; 3],
    fixed_time: [usize; 2],
}
impl Batch {
    fn count(&mut self, player: usize, game: i64, truth: Actual, old: &Scout, new: &Scout) {
        self.players.insert(player);
        self.matches.insert(game);
        let lane = truth.map_or(3, |e| e.0);
        self.target[lane] += 1;
        let (a, b) = (old.forecast(), new.forecast());
        self.before.add(a, truth);
        self.after.add(b, truth);
        for (i, p) in [a, b].into_iter().enumerate() {
            self.bot_if_alert[i] += usize::from(p.is_some() && lane == 2);
            self.fill[i] += usize::from(p.map_or(2, |e| e.0) == lane);
        }
        if let (Some(l), Some(r)) = (a, b) {
            self.paired[0] += 1;
            self.paired[1] += usize::from(l.0 == lane);
            self.paired[2] += usize::from(r.0 == lane);
            self.paired[3] += usize::from(lane == 2);
            if let Some((_, sec)) = truth {
                for (i, (x, lo, hi)) in [l, r].into_iter().enumerate() {
                    self.fixed_time[i] += usize::from(x == lane && (sec * 2 - lo - hi).abs() <= 180)
                }
            }
            if l.0 != r.0 {
                self.changed[0] += 1;
                self.changed[1] += usize::from(l.0 == lane);
                self.changed[2] += usize::from(r.0 == lane);
            }
        }
        for (i, n) in [old.complete, new.complete, old.same_hero, new.same_hero]
            .into_iter()
            .enumerate()
        {
            self.depth[i] += n
        }
        self.enough[0] += usize::from(new.complete >= 50);
        self.enough[1] += usize::from(new.same_hero >= 15);
        self.enough[2] += usize::from(new.complete > old.complete);
    }
    fn report(&self) -> V {
        json!({
            "players":self.players.len(),"matches":self.matches.len(),"truth_TMB_quiet":self.target,
            "old":self.before.result(),"new":self.after.result(),
            "bot_on_alerts":self.bot_if_alert,"all_with_bot_fallback":self.fill,
            "both_n_old_new_bot":self.paired,"both_time_180":self.fixed_time,
            "different_n_old_new":self.changed,
            "sum_complete_old_new_same_hero_old_new":self.depth,
            "reached_50_15_increased":self.enough
        })
    }
}
fn reviewed(dir: &std::path::Path) -> Vec<(V, String)> {
    if std::env::var_os("AKARI_MATCH_REVIEW").is_none() {
        return vec![];
    }
    let series: V =
        serde_json::from_slice(&std::fs::read(dir.join("series.json")).unwrap()).unwrap();
    let review: V =
        serde_json::from_slice(&std::fs::read(dir.join("review.json")).unwrap()).unwrap();
    let mut out = vec![];
    let mut n = 0;
    for group in arr(&series) {
        let mut warmup = 0;
        for (idx, v) in arr(group).iter().enumerate().rev() {
            let mut g = record(v);
            g.analysis = analyze_time(&g, v);
            if !g.analysis.is_some_and(|j| j.covers(14)) {
                continue;
            }
            if warmup >= 5 {
                let code = review["labels"][n + idx].as_str().unwrap();
                if code != "?" {
                    out.push((v.clone(), code.into()))
                }
            }
            warmup += 1
        }
        n += arr(group).len();
    }
    assert_eq!(n, arr(&review["labels"]).len());
    out
}
fn record(v: &V) -> Game {
    Game {
        hero: num(&v["hero"]),
        team: num(&v["team"]),
        queue: num(&v["queueId"]),
        pid: num(&v["pid"]),
        valid: true,
        jungler: true,
        id: num(&v["match"]),
        created: num(&v["rank"]),
        version: text(&v["gameVersion"]).into(),
        ..Game::default()
    }
}

#[test]
#[ignore = "Needs local anonymized window snapshot"]
fn compare() {
    let dir = std::path::Path::new(".build/jungle-200");
    let data: V = serde_json::from_slice(&std::fs::read(dir.join("sample.json")).unwrap()).unwrap();
    let labels = reviewed(std::path::Path::new(".build/jungle-replay"));
    let mut batches = BTreeMap::<&str, Batch>::new();
    let mut subjects = vec![];
    let mut totals = [0usize; 6]; // histories, latest 50, short, ambiguous, warmup, scored
    let mut matches = HashSet::new();
    let mut patches = HashSet::new();
    let mut matched = HashSet::new();
    for (person, group) in arr(&data).iter().enumerate() {
        let n = num(&group["total"]);
        assert!((1..=250).contains(&n));
        let mut past = Vec::<Game>::new();
        let mut personal = Batch::default();
        let mut previous = n;
        let mut unique = HashSet::new();
        for v in arr(&group["games"]).iter().rev() {
            let mut g = record(v);
            let rank = g.created;
            assert!(g.id > 0 && unique.insert(g.id) && (0..previous).contains(&rank));
            previous = rank;
            totals[0] += 1;
            matches.insert(g.id);
            if rank < 50 {
                totals[1] += 1;
                // Only pass pre-game hero and side. Decode the target after predicting.
                let (old, new) = predictions(&past, rank, g.hero, g.team);
                g.analysis = analyze_time(&g, v);
                if let Some((idx, (_, label))) = labels.iter().enumerate().find(|(_, (r, _))| {
                    [
                        "rank",
                        "team",
                        "pid",
                        "hero",
                        "gameDuration",
                        "gameVersion",
                        "frames",
                    ]
                    .iter()
                    .all(|&k| r[k] == v[k])
                }) {
                    assert!(matched.insert(idx));
                    let truth = target(v, Some(label)).unwrap();
                    batches
                        .entry("previous_review")
                        .or_default()
                        .count(person, g.id, truth, &old, &new);
                    let (truncated, _) = predictions(
                        &past
                            .iter()
                            .filter(|g| g.created < 50)
                            .cloned()
                            .collect::<Vec<_>>(),
                        rank,
                        g.hero,
                        g.team,
                    );
                    batches
                        .entry("reproduce_original")
                        .or_default()
                        .count(person, g.id, truth, &truncated, &new);
                }
                if !g.analysis.as_ref().is_some_and(|j| j.covers(14)) {
                    totals[2] += 1
                } else if let Some(actual) = target(v, None) {
                    if past
                        .iter()
                        .filter(|g| g.analysis.as_ref().is_some_and(|j| j.covers(14)))
                        .count()
                        < 5
                    {
                        totals[4] += 1;
                    } else {
                        totals[5] += 1;
                        patches.insert(g.version.split('.').take(2).collect::<Vec<_>>().join("."));
                        personal.count(person, g.id, actual, &old, &new);
                        batches
                            .entry("latest")
                            .or_default()
                            .count(person, g.id, actual, &old, &new);
                        if n - rank > 200 {
                            batches
                                .entry("full_200")
                                .or_default()
                                .count(person, g.id, actual, &old, &new)
                        }
                        if n - rank > 50 {
                            batches
                                .entry("full_50")
                                .or_default()
                                .count(person, g.id, actual, &old, &new)
                        }
                        if new.complete > old.complete {
                            batches
                                .entry("expanded")
                                .or_default()
                                .count(person, g.id, actual, &old, &new)
                        }
                    }
                } else {
                    totals[3] += 1
                }
            } else {
                g.analysis = analyze_time(&g, v)
            }
            past.insert(0, g);
        }
        subjects.push(json!({"rows":n,"timelines":past.len(),"recent_200_jungle":past.iter().filter(|g|g.created<200).count(),"latest":personal.report()}));
    }
    let mut scores = json!({});
    for (k, batch) in batches {
        let result = batch.report();
        println!(
            "{k} paired {} all with fallback {} / {} fixed {}",
            result["both_n_old_new_bot"],
            result["all_with_bot_fallback"],
            result["old"]["eligible"],
            result["truth_TMB_quiet"][2]
        );
        scores[k] = result;
    }
    assert_eq!(totals[1], totals[2..].iter().sum::<usize>());
    assert!(totals[5] > 0);
    println!(
        "total {:?}, {} matches, {} previous labels matched",
        totals,
        matches.len(),
        matched.len()
    );
    std::fs::write(dir.join("report.json"),serde_json::to_vec_pretty(&json!({
        "players":subjects,"patches":patches,"totals":totals,"matches":matches.len(),"scores":scores,
        "matched_review":matched.len(),"old_scored":labels.len()
    })).unwrap()).unwrap()
}

#[path = "clock_replay.rs"]
mod clock_replay;
#[path = "forecast.rs"]
mod forecast;
