//! Offline walk-forward check. Everything in Frozen is computed without
//! opening the target timeline. Never stop the clock based on later outcomes.
use super::*;
use serde::Serialize;

#[path = "context_replay.rs"]
mod context_replay;

const BOT: usize = 2;
const FIRST: usize = 3;
const MINUTES: usize = 12;
fn start(i: usize) -> i64 {
    (2 + i as i64) * 60
}

#[derive(Clone, Copy, Default)]
struct Estimate {
    lane: Option<usize>,
    focus: bool,
    chance: Option<f64>,
}
struct Frozen {
    alternatives: [Option<usize>; MINUTES],
    original: Actual,
    phase: [Option<usize>; MINUTES],
    clock: [Estimate; MINUTES],
    intent: Option<f64>,
    complete: usize,
}
impl Frozen {
    fn lock(s: &Scout) -> Self {
        Self {
            alternatives: std::array::from_fn(|i| s.plan.alternative(start(i))),
            original: s.plan.pick(180), // unchanged 0.3.4, including its choice of start
            phase: std::array::from_fn(|i| s.plan.phase(start(i))),
            clock: std::array::from_fn(|i| {
                let t = start(i);
                Estimate {
                    lane: s.plan.timed(t),
                    focus: s.plan.focus(t),
                    chance: s.plan.chance(t),
                }
            }),
            intent: s.plan.intent(),
            complete: s.complete,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Outcome {
    first: Option<usize>,
    any: [bool; 3],
    episodes: usize,
}
impl Outcome {
    fn push(&mut self, lane: usize) {
        self.first.get_or_insert(lane);
        self.any[lane] = true;
        self.episodes += 1;
    }
}
#[derive(Default)]
struct Labels {
    minutes: [Outcome; MINUTES],
    shared: Option<bool>,
    late_ambiguous: usize,
    late_merged: usize,
}
// Reuse the independent narrow-lane adjudicator on each individual event.
// An ambiguous event is neither an episode nor evidence of a solo kill.
fn labels(v: &V, truth: Actual) -> Labels {
    let pid = num(&v["pid"]);
    let mut kills: Vec<_> = arr(&v["frames"])
        .iter()
        .flat_map(|f| arr(&f["events"]))
        .filter(|e| {
            e["type"] == "CHAMPION_KILL"
                && (90000..=840000).contains(&num(&e["timestamp"]))
                && (e["killerId"] == pid
                    || arr(&e["assistingParticipantIds"]).iter().any(|p| *p == pid))
        })
        .collect();
    kills.sort_by_key(|e| num(&e["timestamp"]));
    let mut out = Labels::default();
    let mut first = None;
    let mut last = None;
    for e in kills {
        let ms = num(&e["timestamp"]);
        let narrow = target(&json!({"pid":pid,"frames":[{"events":[e]}]}), None);
        let Some(Some((lane, t))) = narrow else {
            out.late_ambiguous += usize::from(narrow.is_none() && (300000..840000).contains(&ms));
            continue;
        };
        if first.is_none() {
            first = Some((lane, t));
            let other = |n: i64| (1..=10).contains(&n) && n != pid && (n <= 5) == (pid <= 5);
            let assists = &e["assistingParticipantIds"];
            out.shared = if other(num(&e["killerId"])) || arr(assists).iter().any(|a| other(num(a)))
            {
                Some(true)
            } else if e["killerId"] == pid && assists.as_array().is_some_and(Vec::is_empty) {
                Some(false)
            } else {
                None
            };
            if (120..300).contains(&t) {
                out.minutes[(t / 60 - 2) as usize].push(lane);
            }
        }
        // Chain consecutive participations <30s apart before slicing by minute,
        // including chains which started before 5:00. Exactly 30s starts anew.
        let gap = last.replace(ms).is_some_and(|earlier| ms - earlier < 30000);
        if (300000..840000).contains(&ms) {
            if gap {
                out.late_merged += 1;
            } else {
                out.minutes[(t / 60 - 2) as usize].push(lane);
            }
        }
    }
    assert_eq!(first, truth);
    out
}

#[derive(Default, Serialize)]
struct Binary {
    n: usize,
    positive: usize,
    calls: usize,
    positive_on_calls: usize,
    predicted_yes: usize,
    true_positive: usize,
    correct: usize,
    baseline_correct: usize,
    brier: Option<f64>,
    baseline_brier: Option<f64>,
}
impl Binary {
    fn add(&mut self, prediction: Option<f64>, yes: bool, reference: f64) {
        self.n += 1;
        self.positive += usize::from(yes);
        let Some(p) = prediction else { return };
        assert!((0.0..=1.0).contains(&p));
        self.calls += 1;
        self.positive_on_calls += usize::from(yes);
        self.predicted_yes += usize::from(p >= 0.5);
        self.true_positive += usize::from(p >= 0.5 && yes);
        self.correct += usize::from((p >= 0.5) == yes);
        self.baseline_correct += usize::from((reference >= 0.5) == yes);
        for (mean, prob) in [(&mut self.brier, p), (&mut self.baseline_brier, reference)] {
            let avg = mean.get_or_insert(0.);
            *avg += ((prob - u8::from(yes) as f64).powi(2) - *avg) / self.calls as f64;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Slot {
    old: Option<usize>,
    phase: Option<usize>,
    pick: Estimate,
    truth: Outcome,
}
#[derive(Default, Serialize)]
struct Calls {
    calls: usize,
    on_time: usize,
    hit: usize,
    any_hit: usize,
    bottom_same_windows: usize,
    old_same_windows: usize,
}
impl Calls {
    // Score either a single candidate or a whole game (at most one hit per game).
    // Controls use precisely those minutes on which this method issued a lane.
    fn add(&mut self, slots: &[Slot], pick: impl Fn(&Slot) -> Option<usize>) {
        let mut call = false;
        let mut time = false;
        let mut hit = false;
        let mut any = false;
        let mut bot = false;
        let mut old = false;
        for slot in slots {
            let Some(lane) = pick(slot) else { continue };
            call = true;
            let y = slot.truth.first;
            time |= y.is_some();
            hit |= y == Some(lane);
            any |= slot.truth.any[lane];
            bot |= y == Some(BOT);
            old |= y.is_some() && y == slot.old;
        }
        self.calls += usize::from(call);
        self.on_time += usize::from(time);
        self.hit += usize::from(hit);
        self.any_hit += usize::from(any);
        self.bottom_same_windows += usize::from(bot);
        self.old_same_windows += usize::from(old);
    }
}
#[derive(Default, Serialize)]
struct Comparison {
    n: usize,
    events: usize,
    bottom: usize,
    bottom_any: usize,
    repeat034: Calls,
    phase034: Calls,
    clock035: Calls,
    focus035: Calls,
}
impl Comparison {
    fn add(&mut self, slots: &[Slot]) {
        self.n += 1;
        self.events += usize::from(slots.iter().any(|s| s.truth.first.is_some()));
        self.bottom += usize::from(slots.iter().any(|s| s.truth.first == Some(BOT)));
        self.bottom_any += usize::from(slots.iter().any(|s| s.truth.any[BOT]));
        self.repeat034.add(slots, |s| s.old);
        self.phase034.add(slots, |s| s.phase);
        self.clock035.add(slots, |s| s.pick.lane);
        self.focus035
            .add(slots, |s| s.pick.lane.filter(|_| s.pick.focus));
    }
}
#[derive(Default, Serialize)]
struct Period {
    candidates: Comparison,
    games: Comparison,
    peak: Comparison,
    chance: Binary,
    episodes: usize,
    multiple: usize,
    missing_lane: usize,
    full_schedule_games: usize,
}
impl Period {
    fn add(&mut self, slots: &[Slot]) {
        self.games.add(slots);
        // Diagnostic only. Score one minute chosen without consulting
        // the outcome, using the earliest minute in case of equal odds.
        if let Some(peak) = slots
            .iter()
            .rev()
            .filter(|s| s.pick.chance.is_some())
            .max_by(|a, b| a.pick.chance.unwrap().total_cmp(&b.pick.chance.unwrap()))
        {
            self.peak.add(std::slice::from_ref(peak));
        }
        self.full_schedule_games += usize::from(slots.iter().all(|s| s.pick.lane.is_some()));
        for slot in slots {
            self.candidates.add(std::slice::from_ref(slot));
            self.chance
                .add(slot.pick.chance, slot.truth.first.is_some(), 0.20);
            self.episodes += slot.truth.episodes;
            self.multiple += usize::from(slot.truth.episodes > 1);
            self.missing_lane += usize::from(slot.pick.lane.is_none());
        }
    }
}

#[derive(Default, Serialize)]
struct Cohort {
    n: usize,
    history_under_five: usize,
    actual034: Calls,
    early: Period,
    late: Period,
    late_ambiguous: usize,
    late_merged: usize,
    early_shared_solo_unknown: [usize; 3],
    early_support_mismatch: usize,
    intent: Binary,
    by_minute: BTreeMap<i64, Comparison>,
}
impl Cohort {
    fn add(&mut self, p: &Frozen, truth: Actual, y: &Labels, observed_support: Option<bool>) {
        self.n += 1;
        self.history_under_five += usize::from(p.complete < 5);
        self.late_ambiguous += y.late_ambiguous;
        self.late_merged += y.late_merged;
        let old = p.original.map(|x| x.0);
        if let Some((lane, t)) = p.original {
            let mut slot = Slot {
                old,
                ..Default::default()
            };
            if let Some((actual, sec)) = truth
                && (t..t + 180).contains(&sec)
            {
                slot.truth.push(actual);
            }
            self.actual034.add(&[slot], |_| Some(lane));
        }
        let slots: [_; MINUTES] = std::array::from_fn(|i| Slot {
            old,
            phase: p.phase[i],
            pick: p.clock[i],
            truth: y.minutes[i],
        });
        self.early.add(&slots[..FIRST]);
        self.late.add(&slots[FIRST..]);
        for (i, s) in slots.iter().enumerate() {
            self.by_minute
                .entry(start(i))
                .or_default()
                .add(std::slice::from_ref(s));
        }
        // [1:30,4:00) first lane participation involving another teammate.
        // No first participation by then is a negative. Unclear assists on an
        // early event are excluded from BOTH methods' Brier and accuracy.
        if truth.is_some_and(|(_, sec)| sec < 240) {
            let k = match y.shared {
                Some(true) => 0,
                Some(false) => 1,
                None => 2,
            };
            self.early_shared_solo_unknown[k] += 1;
            self.early_support_mismatch += usize::from(y.shared != observed_support);
            if let Some(shared) = y.shared {
                self.intent.add(p.intent, shared, 0.40);
            }
        } else {
            self.intent.add(p.intent, false, 0.40);
        }
    }
}

#[test]
fn collapse_chain_across_minutes_but_count_exact_thirty_as_new() {
    let frames = [299000, 300000, 329999, 359999, 390000, 421000, 840000].map(|ms| {
        json!({"events":[{"type":"CHAMPION_KILL","timestamp":ms,"killerId":2,
            "assistingParticipantIds":[1],"position":{"x":11000,"y":1400}}]})
    });
    let v = json!({"pid":2,"frames":frames});
    let y = labels(&v, target(&v, None).unwrap());
    assert_eq!(y.shared, Some(true));
    assert_eq!(y.late_merged, 2);
    assert_eq!(
        y.minutes.map(|r| r.episodes),
        [0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn compare_all_candidates_and_games_without_using_future_events_to_stop() {
    let mut p = Frozen::lock(&Scout::default());
    p.original = Some((0, 180));
    p.intent = Some(0.8);
    p.clock[0] = Estimate {
        lane: Some(0),
        focus: false,
        chance: Some(0.5),
    };
    p.clock[2] = Estimate {
        lane: Some(2),
        focus: true,
        chance: Some(0.2),
    };
    let mut y = Labels::default();
    y.minutes[0].push(0);
    let mut c = Cohort::default();
    c.add(&p, Some((0, 120)), &y, None);
    assert_eq!((c.actual034.calls, c.actual034.hit), (1, 0));
    assert_eq!((c.early.games.n, c.early.games.clock035.hit), (1, 1));
    assert_eq!(c.early.candidates.n, 3);
    assert_eq!(c.early.candidates.clock035.calls, 2);
    assert_eq!(c.early.candidates.focus035.calls, 1);
    assert_eq!(c.early.candidates.focus035.on_time, 0);
    assert_eq!(c.early.chance.calls, 2);
    assert_eq!(c.early.peak.n, 1);
    assert_eq!(c.early.peak.clock035.hit, 1);
    assert_eq!(c.late.peak.n, 0);
    assert!((c.early.chance.brier.unwrap() - 0.145).abs() < 1e-10);
    assert_eq!(c.intent.n, 0);
    assert_eq!(c.early_shared_solo_unknown, [0, 0, 1]);
}

struct Sample<T> {
    player: usize,
    game: i64,
    plan: Frozen,
    prediction: T,
    truth: Actual,
    y: Labels,
    support: Option<bool>,
}
struct Dataset<T> {
    rows: Vec<Sample<T>>,
    before_dedup: usize,
    excluded: [usize; 3],
}

// Share the exact same walk and eligibility rules between versions. The
// prediction closure is run before the target timeline is parsed for labels.
fn walk<T>(raw: &V, predict: impl Fn(&Frozen, &V) -> T) -> [Dataset<T>; 2] {
    let mut sets = std::array::from_fn(|_| Dataset {
        rows: Vec::new(),
        before_dedup: 0,
        excluded: [0; 3],
    });
    // Same walk, warm-up, and deduplication order as forecast.rs.
    for (player, group) in arr(raw).iter().enumerate() {
        let mut history = vec![];
        let mut previous = num(&group["total"]);
        let mut seen = HashSet::new();
        let mut warm = 0;
        for v in arr(&group["games"]).iter().rev() {
            let mut g = record(v);
            let rank = g.created;
            let set = &mut sets[usize::from(rank >= 50)];
            assert!(g.id > 0 && seen.insert(g.id) && (0..previous).contains(&rank));
            previous = rank;
            let plan = (warm >= 5).then(|| {
                let (_, scout) = predictions(&history, rank, g.hero, g.team);
                let p = Frozen::lock(&scout);
                let prediction = predict(&p, v);
                (p, prediction)
            });
            g.analysis = analyze_time(&g, v);
            if let Some(j) = g.analysis.as_ref().filter(|j| j.covers(14)) {
                warm += 1;
                match (target(v, None), plan) {
                    (None, _) => set.excluded[1] += 1,
                    (_, None) => set.excluded[2] += 1,
                    (Some(truth), Some((plan, prediction))) => {
                        let y = labels(v, truth);
                        let support = j
                            .takedowns
                            .first()
                            .filter(|&&(t, l, ..)| Some((l, t)) == truth)
                            .and(j.first_support);
                        set.rows.push(Sample {
                            player,
                            game: g.id,
                            plan,
                            prediction,
                            truth,
                            y,
                            support,
                        });
                    }
                }
            } else {
                set.excluded[0] += 1;
            }
            history.insert(0, g);
        }
    }
    let mut unique = HashSet::new();
    for set in &mut sets {
        set.before_dedup = set.rows.len();
        set.rows.retain(|s| unique.insert(s.game));
    }
    sets
}

#[test]
#[ignore = "Requires local anonymized 200-match histories"]
fn evaluate() {
    let path = std::path::Path::new(".build/jungle-200");
    let raw: V = serde_json::from_slice(&std::fs::read(path.join("sample.json")).unwrap()).unwrap();
    let sets = walk(&raw, |_, _| ());
    let mut report = json!({
        "method": {
            "minutes": "start seconds, left-closed right-open, all choices fixed pre-match",
            "early": "[120,300), first lane participation since 90s, no stopping",
            "late": "[300,840), first new episode in each minute; join adjacent clear lane participations <30s apart across minutes, ignore ambiguous events; any_hit also accepts other new episodes in that minute",
            "actual034": "original plan.pick(180) on its chosen time, repeat034 holds its lane, phase034 applies the original time-dependent direction at each minute",
            "events": "windows (or matches) with target; on_time restricts to windows with a lane call",
            "intent": "first lane participation [90,240) shared by another teammate, missing assistance evidence omitted",
            "peak": "diagnostic only, earliest minute of highest estimated probability in each period",
            "probabilities": "binary cutoff >=0.5; paired baselines intent=0.4, minute chance=0.2"
        }
    });
    for (name, set) in ["latest", "earlier"].into_iter().zip(sets) {
        let mut all = Cohort::default();
        let mut players: Vec<_> = arr(&raw).iter().map(|_| Cohort::default()).collect();
        for r in set.rows {
            all.add(&r.plan, r.truth, &r.y, r.support);
            players[r.player].add(&r.plan, r.truth, &r.y, r.support);
        }
        assert_eq!(all.n, players.iter().map(|p| p.n).sum::<usize>());
        assert_eq!(all.early.candidates.n, 3 * all.n);
        assert_eq!(all.late.candidates.n, 9 * all.n);
        assert_eq!(
            all.early.candidates.clock035.hit,
            all.early.games.clock035.hit
        );
        assert_eq!(all.n, all.intent.n + all.early_shared_solo_unknown[2]);
        if name == "latest" {
            assert!(all.n > 0);
        }
        println!(
            "{name}: {} games, 034 actual {}, 2–5 bot/phase034/clock {}/{}/{}, 5–14 bot/phase034/clock {}/{}/{}",
            all.n,
            all.actual034.hit,
            all.early.games.bottom,
            all.early.games.phase034.hit,
            all.early.games.clock035.hit,
            all.late.candidates.bottom,
            all.late.candidates.phase034.hit,
            all.late.candidates.clock035.hit
        );
        report[name] = json!({"before_dedup":set.before_dedup,"excluded_short_ambiguous_warmup":set.excluded,"all":all,"per_player":players});
    }
    std::fs::write(
        path.join("clock035.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
}
