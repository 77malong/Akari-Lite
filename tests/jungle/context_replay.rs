//! Walk-forward replay of a conditional forecast. All timeline fields used
//! for prediction are whitelisted here; geometry is exclusive to adjudication.
use super::*;
use crate::context::{Input, Signals, estimate};

const DELAY: i64 = 2;
const LEAD: i64 = 15;

// Event announcements have their own timestamps, distinct from the next
// minute frame in which they happen to be stored. Cut in milliseconds BEFORE
// rounding to seconds. KDA is reconstructed from those announcements only.
fn announced(v: &V, now: i64) -> Signals {
    let pid = num(&v["pid"]);
    assert!((1..=10).contains(&pid));
    let cutoff = 1000 * (now - DELAY);
    let mut s = Signals::default();
    let (mut kills, mut deaths, mut assists) = (0, 0, 0);
    let mut stream: Vec<_> = arr(&v["frames"])
        .iter()
        .flat_map(|f| arr(&f["events"]))
        .filter(|e| (1..=cutoff).contains(&num(&e["timestamp"])))
        .collect();
    stream.sort_by_key(|e| num(&e["timestamp"]));
    for e in stream {
        let sec = Some(num(&e["timestamp"]) / 1000);
        if e["type"] == "CHAMPION_KILL" {
            let killer = num(&e["killerId"]);
            s.fight = sec;
            s.last_team = match killer {
                1..=5 => Some(100),
                6..=10 => Some(200),
                _ => None,
            };
            if e["victimId"] == pid {
                s.death = sec;
                deaths += 1;
            }
            if killer == pid {
                s.ka = sec;
                kills += 1;
            } else if arr(&e["assistingParticipantIds"]).iter().any(|p| *p == pid) {
                s.ka = sec;
                assists += 1;
            }
        } else if e["type"] == "ELITE_MONSTER_KILL" {
            match text(&e["monsterType"]) {
                "DRAGON" => {
                    s.objective = sec;
                    s.dragon = sec;
                }
                "RIFTHERALD" | "BARON_NASHOR" => s.objective = sec,
                _ => {}
            }
        }
    }
    s.kills = Some(kills);
    s.deaths = Some(deaths);
    s.assists = Some(assists);
    s
}

// Sensitivity check only, never the primary score. Post-game snapshots
// don't tell us whether a participant's CS or level was visible on-screen.
// Never read position, inventory, skill levels, XP or separate farm totals
// as model inputs. Leave unknown respawn state and equipment unset.
fn frame_proxy(v: &V, now: i64, mut s: Signals) -> Signals {
    let cutoff = 1000 * (now - DELAY);
    let key = num(&v["pid"]).to_string();
    let mut prev = 0;
    for f in arr(&v["frames"]) {
        let ms = num(&f["timestamp"]);
        if !(1..=cutoff).contains(&ms) || ms <= prev {
            continue;
        }
        let row = &f["participantFrames"][&key];
        let Some((lane, jungle)) = row["minionsKilled"]
            .as_i64()
            .zip(row["jungleMinionsKilled"].as_i64())
        else {
            continue;
        };
        let Some(level) = row["level"].as_i64().filter(|x| (1..=18).contains(x)) else {
            continue;
        };
        if lane < 0 || jungle < 0 {
            continue;
        }
        let total = lane + jungle;
        if let Some(old) = s.cs {
            if total > old {
                s.cs_change = Some(ms / 1000)
            } else if total < old {
                s.cs_change = None
            }
        }
        s.cs = Some(total);
        s.level = Some(level);
        s.observe_progress(ms / 1000);
        prev = ms;
    }
    s
}

#[derive(Clone, Copy, Default)]
struct Pick {
    lane: Option<usize>,
    chance: Option<f64>,
    intent: Option<f64>,
}
type Schedule = [Pick; MINUTES];
#[derive(Default)]
struct Forecasts {
    prior: Schedule,
    live: Schedule,
    proxy: Schedule,
}
fn forecast(p: &Frozen, v: &V) -> Forecasts {
    let team = num(&v["team"]);
    let mut q = Forecasts::default();
    for (i, base) in p.clock.iter().enumerate() {
        let start = start(i);
        let now = start - LEAD;
        let old = Pick {
            lane: base.lane,
            chance: base.chance,
            intent: p.intent,
        };
        q.prior[i] = old;
        let adjust = |sig| {
            let Some(probability) = base.chance else {
                return old;
            };
            let y = estimate(
                Input {
                    now,
                    start,
                    team,
                    lane: base.lane,
                    alternative: p.alternatives[i],
                    probability,
                    intent: p.intent,
                },
                sig,
            );
            assert!(y.lane.is_none_or(|l| l < 3));
            Pick {
                lane: y.lane,
                chance: Some(y.probability),
                intent: y.intent,
            }
        };
        let sig = announced(v, now);
        q.live[i] = adjust(sig);
        q.proxy[i] = adjust(frame_proxy(v, now, sig));
    }
    q
}

#[derive(Default, Serialize)]
struct Calibration {
    calls: usize,
    positive: usize,
    sum_probability: f64,
}
#[derive(Default, Serialize)]
struct Quality {
    #[serde(flatten)]
    metric: Binary,
    // Ties count half. Never pool different prediction times for intent.
    #[serde(skip)]
    observations: Vec<(f64, bool)>,
    auc: Option<f64>,
    false_positive: usize,
    false_negative: usize,
    bins: [Calibration; 5],
}
impl Quality {
    fn add(&mut self, chance: Option<f64>, yes: bool, reference: f64) {
        self.metric.add(chance, yes, reference);
        if let Some(p) = chance {
            self.observations.push((p, yes));
            self.false_positive += usize::from(p >= 0.5 && !yes);
            self.false_negative += usize::from(p < 0.5 && yes);
            let bin = &mut self.bins[((p * 5.) as usize).min(4)];
            bin.calls += 1;
            bin.positive += usize::from(yes);
            bin.sum_probability += p;
        }
    }
    fn finish(&mut self) {
        self.observations
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let (mut pos, mut neg, mut wins2) = (0usize, 0usize, 0usize);
        for group in self.observations.chunk_by(|a, b| a.0 == b.0) {
            let p = group.iter().filter(|x| x.1).count();
            let n = group.len() - p;
            wins2 += p * (2 * neg + n);
            pos += p;
            neg += n;
        }
        if pos * neg > 0 {
            self.auc = Some(wins2 as f64 / (2 * pos * neg) as f64);
        }
    }
}

#[test]
fn auc_respects_ties_missing_calls_and_single_class() {
    let mut q = Quality::default();
    q.add(Some(0.2), false, 0.4);
    q.add(None, true, 0.4);
    q.finish();
    assert!(q.auc.is_none());
    q.add(Some(0.2), true, 0.4);
    q.add(Some(0.8), true, 0.4);
    q.finish();
    assert_eq!(q.auc, Some(0.75));
}

// Counts include silent minutes and abstentions. Reuse the original paired
// lane scorer; "old_same_windows" is 0.3.5 in this report.
#[derive(Default, Serialize)]
struct Score {
    n: usize,
    events: usize,
    bottom: usize,
    #[serde(flatten)]
    model: Calls,
}
impl Score {
    fn add(&mut self, slots: &[Slot]) {
        self.n += 1;
        self.events += usize::from(slots.iter().any(|s| s.truth.first.is_some()));
        self.bottom += usize::from(slots.iter().any(|s| s.truth.first == Some(BOT)));
        self.model.add(slots, |s| s.pick.lane);
    }
}

// Prevent a future-data leak: the maximum over a full sequence of dynamically
// updated odds would consult later scoreboards before choosing an earlier slot.
// Commit once when this slot reaches every REMAINING pre-game estimate.
// This reduces to the earliest maximum for an unchanging 0.3.5 schedule.
fn commitment(picks: &[Pick], prior: &[Pick]) -> Option<usize> {
    picks.iter().enumerate().position(|(i, p)| {
        p.chance.is_some_and(|prob| {
            prior[i + 1..]
                .iter()
                .filter_map(|x| x.chance)
                .all(|future| prob >= future)
        })
    })
}

#[derive(Default, Serialize)]
struct Stage {
    games: Score,
    minutes: Score,
    peak: Score,
    chance: Quality,
    changed_lanes: usize,
    changed_probabilities: usize,
    gained: usize,
    lost: usize,
}
impl Stage {
    fn add(&mut self, slots: &[Slot], picks: &[Pick], prior: &[Pick]) {
        self.games.add(slots);
        if let Some(i) = commitment(picks, prior) {
            self.peak.add(std::slice::from_ref(&slots[i]));
        }
        for (slot, old) in slots.iter().zip(prior) {
            self.minutes.add(std::slice::from_ref(slot));
            let y = slot.truth.first;
            self.chance.add(slot.pick.chance, y.is_some(), 0.20);
            self.changed_probabilities += usize::from(old.chance != slot.pick.chance);
            if slot.pick.lane != slot.old {
                self.changed_lanes += 1;
                self.gained += usize::from(y.is_some() && y == slot.pick.lane);
                self.lost += usize::from(y.is_some() && y == slot.old);
            }
        }
    }
}

#[derive(Default, Serialize)]
struct Intent {
    already_observed: usize,
    unknown: usize,
    #[serde(flatten)]
    quality: Quality,
}
impl Intent {
    fn add(&mut self, now: i64, prob: Option<f64>, truth: Actual, support: Option<bool>) {
        // This filter is used for adjudication only. A previous neutral-zone
        // kill or assist does NOT exclude a game from this question.
        match truth {
            Some((_, t)) if t <= now => self.already_observed += 1,
            Some((_, t)) if t < 240 => match support {
                Some(yes) => self.quality.add(prob, yes, 0.40),
                None => self.unknown += 1,
            },
            _ => self.quality.add(prob, false, 0.40),
        }
    }
}

#[derive(Default, Serialize)]
struct Stats {
    early: Stage,
    late: Stage,
    by_minute: BTreeMap<i64, Score>,
    intent: BTreeMap<i64, Intent>,
}
impl Stats {
    fn add(&mut self, picks: &Schedule, prior: &Schedule, y: &Labels, truth: Actual) {
        let slots: [Slot; MINUTES] = std::array::from_fn(|i| Slot {
            old: prior[i].lane,
            pick: Estimate {
                lane: picks[i].lane,
                chance: picks[i].chance,
                focus: false,
            },
            truth: y.minutes[i],
            ..Default::default()
        });
        self.early
            .add(&slots[..FIRST], &picks[..FIRST], &prior[..FIRST]);
        self.late
            .add(&slots[FIRST..], &picks[FIRST..], &prior[FIRST..]);
        for (i, slot) in slots.iter().enumerate() {
            let t = start(i);
            self.by_minute
                .entry(t)
                .or_default()
                .add(std::slice::from_ref(slot));
            let now = t - LEAD;
            if now < 240 {
                self.intent
                    .entry(now)
                    .or_default()
                    .add(now, picks[i].intent, truth, y.shared);
            }
        }
    }
}
#[derive(Default, Serialize)]
struct Report {
    n: usize,
    clock035: Stats,
    context036: Stats,
    frame_proxy036: Stats,
}
impl Report {
    fn finish(&mut self) {
        for model in [
            &mut self.clock035,
            &mut self.context036,
            &mut self.frame_proxy036,
        ] {
            model.early.chance.finish();
            model.late.chance.finish();
            for i in model.intent.values_mut() {
                i.quality.finish();
            }
        }
    }
    fn add(&mut self, s: &Sample<Forecasts>) {
        let q = &s.prediction;
        self.n += 1;
        self.clock035.add(&q.prior, &q.prior, &s.y, s.truth);
        self.context036.add(&q.live, &q.prior, &s.y, s.truth);
        self.frame_proxy036.add(&q.proxy, &q.prior, &s.y, s.truth);
    }
    fn verify(&self) {
        for model in [&self.clock035, &self.context036, &self.frame_proxy036] {
            for (stage, base, len) in [
                (&model.early, &self.clock035.early, FIRST),
                (&model.late, &self.clock035.late, MINUTES - FIRST),
            ] {
                assert_eq!(stage.minutes.n, self.n * len);
                assert_eq!(stage.games.n, self.n);
                assert_eq!(stage.minutes.events, base.minutes.events);
                assert_eq!(stage.minutes.bottom, base.minutes.bottom);
                assert_eq!(
                    stage.minutes.model.hit + stage.lost,
                    base.minutes.model.hit + stage.gained
                );
            }
            assert_eq!(model.early.games.model.hit, model.early.minutes.model.hit);
            for intent in model.intent.values() {
                assert_eq!(
                    self.n,
                    intent.already_observed + intent.unknown + intent.quality.metric.n
                );
            }
        }
    }
}

#[test]
#[ignore = "Requires local anonymized 200-match histories"]
fn evaluate() {
    let path = std::path::Path::new(".build/jungle-200");
    let raw: V = serde_json::from_slice(&std::fs::read(path.join("sample.json")).unwrap()).unwrap();
    let sets = walk(&raw, forecast);
    let mut report = json!({"method":{
        "context036":"0.3.5 candidates, 15s lead, champion and epic announcements at least 2s old, including reconstructed KDA. No hidden positions, vision status, CS, levels, respawn state or inventories.",
        "frame_proxy036":"Sensitivity only. Adds total CS, observed CS change time and level from older post-game minute frames. No enemy visibility or scoreboard refresh timestamps.",
        "targets":"Same labels and walk as clock035. Early [120,300) first lane participation since 90s. Late [300,840) first new episode each minute, merge consecutive clear participations less than 30s apart.",
        "intent":"At each second indicated: first lane participation by 4:00 shared by a teammate. Exclude already observed first lane events and unknown assists on early events. Keep previous non-lane activity.",
        "n":"All candidate minutes, or games for games/peak. An abstention is not a hit. Events counts targets, hit requires correct minute and lane. bottom uses same windows. old_same_windows uses 0.3.5 on issued calls.",
        "peak":"One irreversible choice per stage. Take the first minute whose updated probability reaches all remaining pre-match probabilities, otherwise the last. No future scoreboards in that choice.",
        "probabilities":"Brier, threshold >=0.5 and calibration bins [0,.2), ... [.8,1]. Constant reference 0.4 for intent, 0.2 for time."
    }});
    for (name, set) in ["latest", "earlier"].into_iter().zip(sets) {
        let mut all = Report::default();
        let mut players: Vec<_> = arr(&raw).iter().map(|_| Report::default()).collect();
        for row in set.rows {
            all.add(&row);
            players[row.player].add(&row);
        }
        all.finish();
        players.iter_mut().for_each(Report::finish);
        all.verify();
        players.iter().for_each(Report::verify);
        assert_eq!(all.n, players.iter().map(|p| p.n).sum::<usize>());
        if name == "latest" {
            assert!(all.n > 0)
        }
        for (label, r) in [
            ("early", &all.context036.early),
            ("late", &all.context036.late),
        ] {
            let old = if label == "early" {
                &all.clock035.early
            } else {
                &all.clock035.late
            };
            println!(
                "{name} {label}: {} games, {} minutes ({} events), bot/035/036 hits {}/{}/{}, Brier {:?} -> {:?}",
                all.n,
                r.minutes.n,
                r.minutes.events,
                r.minutes.bottom,
                old.minutes.model.hit,
                r.minutes.model.hit,
                old.chance.metric.brier,
                r.chance.metric.brier
            );
        }
        report[name] = json!({"before_dedup":set.before_dedup,"excluded_short_ambiguous_warmup":set.excluded,"all":all,"per_player":players});
    }
    std::fs::write(
        path.join("context036.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
}

#[test]
fn only_eligible_announcement_fields_and_timestamps() {
    let mut v = json!({"pid":2,"frames":[
        {"timestamp":60000,"participantFrames":{"2":{"level":1,"minionsKilled":0,"jungleMinionsKilled":0}}},
        {"timestamp":120050,"participantFrames":{"2":{"level":3,"minionsKilled":2,"jungleMinionsKilled":12}}},
        {"timestamp":180050,"participantFrames":{"2":{"level":4,"minionsKilled":8,"jungleMinionsKilled":22}},"events":[
            {"type":"CHAMPION_KILL","timestamp":163001,"killerId":2,"victimId":7},
            {"type":"CHAMPION_KILL","timestamp":163000,"killerId":7,"victimId":2,"position":{"x":99}},
            {"type":"CHAMPION_KILL","timestamp":130100,"killerId":3,"victimId":9,"assistingParticipantIds":[2]},
            {"type":"ELITE_MONSTER_KILL","timestamp":152300,"monsterType":"DRAGON"},
            {"type":"ELITE_MONSTER_KILL","timestamp":157100,"monsterType":"HORDE"}
        ]}
    ]});
    let s = announced(&v, 165);
    assert_eq!(
        s,
        Signals {
            kills: Some(0),
            deaths: Some(1),
            assists: Some(1),
            fight: Some(163),
            last_team: Some(200),
            death: Some(163),
            ka: Some(130),
            objective: Some(152),
            dragon: Some(152),
            ..Default::default()
        }
    );
    let proxy = frame_proxy(&v, 165, s);
    assert_eq!(
        proxy,
        Signals {
            cs: Some(14),
            level: Some(3),
            early_progress: true,
            cs_change: Some(120),
            ..s
        }
    );
    v["frames"][2]["events"][1]["position"] = json!({"x":12000,"y":1300});
    v["frames"][2]["events"][0]["killerId"] = json!(9);
    assert_eq!(s, announced(&v, 165));
    assert_eq!(proxy, frame_proxy(&v, 165, s));
}

#[test]
fn irreversible_choice_and_intent_exclusions() {
    let make = |p| Pick {
        chance: Some(p),
        ..Default::default()
    };
    let base = [make(0.1), make(0.2), make(0.2)];
    assert_eq!(commitment(&base, &base), Some(1));
    assert_eq!(
        commitment(&[make(0.3), make(0.8), make(1.0)], &base),
        Some(0)
    );
    assert_eq!(
        commitment(&[make(0.1), make(0.1), make(0.1)], &base),
        Some(2)
    );
    let mut q = Intent::default();
    for (time, support) in [
        (105, Some(true)),
        (106, None),
        (239, Some(true)),
        (240, Some(false)),
    ] {
        q.add(105, Some(0.65), Some((1, time)), support);
    }
    assert_eq!(
        (
            q.already_observed,
            q.unknown,
            q.quality.metric.n,
            q.quality.false_positive
        ),
        (1, 1, 2, 1)
    );
}
