//! Walk forward once per player. Pin every choice (including time buckets)
//! before decoding the target. Scoring uses the independent comparison.rs labels.
use super::*;
use serde::Serialize;

const BOTTOM: usize = 2;
const FIXED: i64 = 120;
const WIDTHS: [i64; 2] = [60, 180];
const LATER: [i64; 6] = [165, 225, 285, 345, 465, 585];

struct Choices {
    old: Alert,
    one: Option<usize>,
    phases: [Option<usize>; 3],
    picks: [Option<(usize, i64)>; 2],
    later: [Option<(usize, i64)>; LATER.len()],
    clear: Option<(i64, i64)>,
}
impl Choices {
    fn lock(s: &Scout) -> Self {
        Self {
            old: s.forecast(),
            one: s.plan.single(),
            phases: [120, 180, 240].map(|t| s.plan.phase(t)),
            picks: WIDTHS.map(|w| s.plan.pick(w)),
            later: LATER.map(|t| s.plan.later(t)),
            clear: s.plan.clear(),
        }
    }
}

#[derive(Default, Serialize)]
struct Direction {
    n: usize,
    old_calls: usize,
    old: usize,
    old_filled: usize,
    bottom: usize,
    one_calls: usize,
    one: usize,
    phase_calls: usize,
    phase: usize,
}
impl Direction {
    fn add(&mut self, p: &Choices, phase: Option<usize>, lane: usize) {
        self.n += 1;
        let old = p.old.map(|x| x.0);
        self.old_calls += usize::from(old.is_some());
        self.old += usize::from(old == Some(lane));
        self.old_filled += usize::from(old.unwrap_or(BOTTOM) == lane);
        self.bottom += usize::from(lane == BOTTOM);
        self.one_calls += usize::from(p.one.is_some());
        self.one += usize::from(p.one == Some(lane));
        self.phase_calls += usize::from(phase.is_some());
        self.phase += usize::from(phase == Some(lane));
    }
}

#[derive(Default, Serialize)]
struct Timed {
    old: usize,
    old_filled: usize,
    old_closed: usize,
    bottom_120: usize,
    calls: usize,
    hit: usize,
    bottom_same_time: usize,
    any_lane_in_window: usize,
    common_calls: usize,
    common_old: usize,
    common_bottom_120: usize,
    common_hit: usize,
}
impl Timed {
    fn add(&mut self, p: &Choices, k: usize, truth: Actual) {
        let w = WIDTHS[k];
        let pick = p.picks[k];
        let common = p.old.is_some() && pick.is_some();
        self.calls += usize::from(pick.is_some());
        self.common_calls += usize::from(common);
        let Some((lane, t)) = truth else { return };
        let bottom = lane == BOTTOM && (FIXED..FIXED + w).contains(&t);
        self.bottom_120 += usize::from(bottom);
        self.common_bottom_120 += usize::from(common && bottom);
        // Keep the half second in old's interval midpoint. Report the old
        // inclusive endpoint separately for reproducibility.
        if let Some((l, lo, hi)) = p.old {
            let offset = 2 * t - lo - hi;
            let hit = lane == l && (-w..w).contains(&offset);
            self.old += usize::from(hit);
            self.old_filled += usize::from(hit);
            self.old_closed += usize::from(lane == l && offset.abs() <= w);
            self.common_old += usize::from(common && hit);
        } else {
            self.old_filled += usize::from(bottom);
        }
        if let Some((l, start)) = pick {
            let within = (start..start + w).contains(&t);
            self.any_lane_in_window += usize::from(within);
            let hit = within && lane == l;
            self.hit += usize::from(hit);
            self.common_hit += usize::from(common && hit);
            self.bottom_same_time += usize::from(within && lane == BOTTOM);
        }
    }
}

// Separate conditional questions. The same game can be eligible at multiple
// cutoffs, so counting these as independent matches would inflate the sample.
#[derive(Default, Serialize)]
struct Later {
    eligible: usize,
    calls: usize,
    hit: usize,
    bottom_same_time: usize,
    bottom_nearest: usize,
}
impl Later {
    fn add(&mut self, now: i64, pick: Option<(usize, i64)>, truth: Actual) {
        // Timestamps are floored to seconds. At the instant of the cutoff,
        // the rest of that second is still in the future.
        if truth.is_some_and(|(_, t)| t < now) {
            return;
        }
        self.eligible += 1;
        if let Some((lane, start)) = pick {
            assert!(start >= now + 15 && start + 180 <= 840);
            self.calls += 1;
            self.bottom_nearest += usize::from(
                truth.is_some_and(|(l, t)| l == BOTTOM && (now + 15..now + 195).contains(&t)),
            );
            if let Some((actual, t)) = truth
                && (start..start + 180).contains(&t)
            {
                self.hit += usize::from(actual == lane);
                self.bottom_same_time += usize::from(actual == BOTTOM);
            }
        }
    }
}

#[derive(Default, Serialize)]
struct Milestone {
    missing: usize,
    after_14: usize,
    observed: usize,
    calls: usize,
    fixed: usize,
    fixed_on_calls: usize,
    exact: usize,
    joint180_calls: usize,
    joint180_hits: usize,
    joint180_fixed: usize,
    takedown_before: usize,
    takedown_after: usize,
    same_minute_or_unknown: usize,
    no_takedown: usize,
}
impl Milestone {
    fn add(&mut self, p: &Choices, j: &Jungle, truth: Actual) {
        match (truth, j.clear) {
            (None, _) => self.no_takedown += 1,
            (Some((_, t)), Some((a, _))) if t < a => self.takedown_before += 1,
            (Some((_, t)), Some((_, b))) if t > b => self.takedown_after += 1,
            _ => self.same_minute_or_unknown += 1,
        }
        if j.clear.is_none() && !j.clear_late {
            self.missing += 1;
            return;
        }
        self.after_14 += usize::from(j.clear_late);
        self.observed += usize::from(j.clear.is_some());
        let fixed = j.clear == Some((180, 240));
        self.fixed += usize::from(fixed);
        // Require both successes on the same match. This tests the combined
        // forecast; it does not assume the first takedown occurred after 24 CS.
        self.joint180_fixed += usize::from(
            fixed && truth.is_some_and(|(l, t)| l == BOTTOM && (FIXED..FIXED + 180).contains(&t)),
        );
        if let Some(span) = p.clear {
            self.calls += 1;
            self.fixed_on_calls += usize::from(fixed);
            self.exact += usize::from(Some(span) == j.clear);
            if let Some((lane, start)) = p.picks[1] {
                self.joint180_calls += 1;
                self.joint180_hits += usize::from(
                    Some(span) == j.clear
                        && truth
                            .is_some_and(|(l, t)| l == lane && (start..start + 180).contains(&t)),
                );
            }
        }
    }
}

#[derive(Default, Serialize)]
struct Cohort {
    truth_t_m_b_quiet: [usize; 4],
    direction: Direction,
    on_old_calls: Direction,
    periods_90_180_240_quiet: [Direction; 4],
    seconds60: Timed,
    seconds180: Timed,
    later: BTreeMap<i64, Later>,
    clear24: Milestone,
    // Check a narrower, observable proxy for intent. Missing evidence is not a solo kill.
    shared_solo_unknown: [usize; 3],
    early_shared_solo_unknown: [usize; 3],
    shared_seconds180: Timed,
    shared_seconds60: Timed,
    // [unambiguous, issued, predicted correctly, team default on issued]
    half_at_two: [usize; 4],
}
impl Cohort {
    fn count(&mut self, p: &Choices, truth: Actual, j: &Jungle, team: i64) {
        let lane = truth.map_or(3, |x| x.0);
        self.truth_t_m_b_quiet[lane] += 1;
        let k = match truth {
            Some((_, t)) if t < 180 => 0,
            Some((_, t)) if t < 240 => 1,
            Some(_) => 2,
            None => 3,
        };
        // No event still counts as a missed call on a full pregame schedule.
        let phase = if k == 3 {
            p.phases[0].filter(|_| p.phases.iter().all(Option::is_some))
        } else {
            p.phases[k]
        };
        self.direction.add(p, phase, lane);
        self.periods_90_180_240_quiet[k].add(p, phase, lane);
        if p.old.is_some() {
            self.on_old_calls.add(p, phase, lane);
        }
        self.seconds60.add(p, 0, truth);
        self.seconds180.add(p, 1, truth);
        if let Some((l, sec)) = truth {
            let evidence = j
                .takedowns
                .first()
                .filter(|e| e.0 == sec && e.1 == l)
                .and(j.first_support);
            let index = match evidence {
                Some(true) => 0,
                Some(false) => 1,
                None => 2,
            };
            self.shared_solo_unknown[index] += 1;
            if sec < 240 {
                self.early_shared_solo_unknown[index] += 1
            }
            if evidence == Some(true) {
                self.shared_seconds180.add(p, 1, truth);
                self.shared_seconds60.add(p, 0, truth);
            }
        }
        for (now, pick) in LATER.into_iter().zip(p.later) {
            self.later.entry(now).or_default().add(now, pick, truth);
        }
        self.clear24.add(p, j, truth);
        if let Some(&(x, y, _)) = j.points.iter().find(|q| q.2 == 2)
            && (5100..=24600).contains(&(x + y))
            && (x - y).abs() > 2000
        {
            self.half_at_two[0] += 1;
            if let Some(side) = p.phases[0] {
                self.half_at_two[1] += 1;
                self.half_at_two[2] += usize::from(side == 2 * usize::from(x > y));
                self.half_at_two[3] += usize::from((team == 100) == (x > y));
            }
        }
    }
}

#[test]
fn time_scores_keep_silent_games_and_respect_window_edges() {
    let mut choice = Choices::lock(&Scout::default());
    choice.old = Some((2, 120, 300));
    choice.picks[1] = Some((2, 120));
    let mut scores = Timed::default();
    for truth in [None, Some((2, 120)), Some((2, 300)), Some((0, 200))] {
        scores.add(&choice, 1, truth);
    }
    assert_eq!((scores.calls, scores.any_lane_in_window), (4, 2));
    assert_eq!((scores.hit, scores.old, scores.old_closed), (1, 1, 2));
    let mut later = Later::default();
    for t in [164, 165, 179, 180, 359, 360] {
        later.add(165, Some((0, 180)), Some((0, t)));
    }
    assert_eq!((later.eligible, later.calls, later.hit), (5, 5, 2));
}

#[test]
#[ignore = "Needs local anonymized 200-match window snapshot"]
fn evaluate() {
    let path = std::path::Path::new(".build/jungle-200");
    let raw: V = serde_json::from_slice(&std::fs::read(path.join("sample.json")).unwrap()).unwrap();
    let mut sets: [Vec<_>; 2] = Default::default();
    for (id, player) in arr(&raw).iter().enumerate() {
        let mut history = vec![];
        let mut warm = 0;
        let mut previous = num(&player["total"]);
        let mut seen = HashSet::new();
        for v in arr(&player["games"]).iter().rev() {
            let mut g = record(v);
            let rank = g.created;
            assert!(g.id > 0 && seen.insert(g.id) && (0..previous).contains(&rank));
            previous = rank;
            let plan = (warm >= 5).then(|| {
                let (_, scout) = predictions(&history, rank, g.hero, g.team);
                Choices::lock(&scout)
            });
            g.analysis = analyze_time(&g, v);
            if let Some(j) = g.analysis.as_ref().filter(|j| j.covers(14)) {
                warm += 1;
                if let Some(p) = plan
                    && let Some(truth) = target(v, None)
                {
                    sets[usize::from(rank >= 50)].push((id, g.id, p, truth, j.clone(), g.team));
                }
            }
            history.insert(0, g);
        }
    }
    let mut unique = HashSet::new();
    let mut report = json!({});
    for (name, set) in ["latest", "earlier"].into_iter().zip(sets) {
        let mut all = Cohort::default();
        let mut players: Vec<Cohort> = (0..arr(&raw).len()).map(|_| Cohort::default()).collect();
        let candidates = set.len();
        for (id, game, plan, truth, j, team) in set {
            // If both junglers are in the sample, prioritise recent records
            // first, then the original order of anonymised player groups.
            if !unique.insert(game) {
                continue;
            }
            all.count(&plan, truth, &j, team);
            players[id].count(&plan, truth, &j, team);
        }
        assert_eq!(
            all.direction.n,
            players.iter().map(|p| p.direction.n).sum::<usize>()
        );
        if name == "latest" {
            assert!(all.direction.n > 0);
        }
        println!("{name} {}", serde_json::to_string(&all).unwrap());
        report[name] = json!({"before_dedup":candidates, "all":all, "per_player":players});
    }
    std::fs::write(
        path.join("forecast.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
}
