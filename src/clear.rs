//! First crossing of 24 jungle CS. Frames cannot identify all six camps or
//! the second a camp died, and river monsters or stolen camps can contribute.
use crate::analysis::Jungle;

// Times are nominal boundaries of consecutive minute samples. Missing counts
// before the crossing, counter resets and a first frame already >=24 make the
// observation unusable. Missing data after a known crossing is harmless.
pub(super) fn observe(j: &mut Jungle, farm: [Option<i64>; 14]) {
    let mut previous = 0;
    for (index, count) in farm.into_iter().enumerate() {
        let Some(count) = count.filter(|&c| c >= previous) else {
            return;
        };
        if count >= 24 {
            if index > 0 {
                let start = index as i64 * 60;
                j.clear = Some((start, start + 60));
            }
            return;
        }
        previous = count;
    }
    j.clear_late = true;
}

pub(crate) fn valid(j: &Jungle) -> bool {
    match j.clear {
        Some((a, b)) => {
            !j.clear_late
                && (120..=840).contains(&b)
                && b % 60 == 0
                && a == b - 60
                && j.covers((b / 60) as usize)
        }
        None => !j.clear_late || j.covers(14),
    }
}

const MIN: usize = 5;
#[derive(Default)]
pub struct Pace {
    // Index 0 is right-censored at minute 14. The remaining indices are the
    // first minute at which the 24-CS threshold was met.
    all: [usize; 15],
    hero: [usize; 15],
    total: usize,
    matched: usize,
    pub n: usize,
}
impl Pace {
    pub fn record(&mut self, j: &Jungle, same_hero: bool) {
        let i = match j.clear {
            Some((_, b)) => (b / 60) as usize,
            None if j.clear_late => 0,
            None => return,
        };
        self.all[i] += 1;
        self.total += 1;
        if same_hero {
            self.hero[i] += 1;
            self.matched += 1;
        }
        self.n = if self.by_hero() {
            self.matched
        } else {
            self.total
        };
    }
    pub fn by_hero(&self) -> bool {
        self.matched >= MIN
    }
    fn peak(&self) -> Option<(usize, usize)> {
        if self.n < MIN {
            return None;
        }
        let bins = if self.by_hero() {
            &self.hero
        } else {
            &self.all
        };
        // Break ties in favour of the simple 3–4 min baseline, then earlier.
        let mut best = 4;
        for i in 2..=14 {
            if bins[i] > bins[best] {
                best = i;
            }
        }
        (bins[best] >= 2 && bins[best] > bins[0]).then_some((best, bins[best]))
    }
    pub fn forecast(&self) -> Option<(i64, i64)> {
        let end = self.peak()?.0 as i64 * 60;
        Some((end - 60, end))
    }
    pub fn support(&self) -> usize {
        self.peak().map_or(0, |(_, n)| n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Game, analyze_time};
    use serde_json::json;

    fn from_counts(counts: &[i64]) -> Jungle {
        let mut farm = [None; 14];
        for (sample, &n) in farm.iter_mut().zip(counts) {
            *sample = (n >= 0).then_some(n);
        }
        let mut j = Jungle {
            observed: counts.len(),
            ..Default::default()
        };
        observe(&mut j, farm);
        j
    }

    #[test]
    fn timed_cs_requires_consecutive_counts_and_keeps_censored_games() {
        let hit = from_counts(&[0, 8, 20, 28]);
        assert_eq!(hit.clear, Some((180, 240)));
        assert!(valid(&hit));
        for row in [
            [0, 8, -1, 24],
            [0, 8, 7, 24],
            [24, 24, 24, 24],
            [0, 8, 12, 20],
        ] {
            let j = from_counts(&row);
            assert_eq!((j.clear, j.clear_late), (None, false));
        }
        let slow = from_counts(&[20; 14]);
        assert!(slow.clear_late && slow.clear.is_none() && valid(&slow));
        let mut pace = Pace::default();
        for j in [&hit, &hit, &slow, &slow, &slow] {
            pace.record(j, false);
        }
        assert_eq!((pace.n, pace.forecast()), (5, None));
        for bad in [(181, 240), (840, 900), (0, i64::MAX), (240, 300)] {
            assert!(!valid(&Jungle {
                clear: Some(bad),
                ..hit.clone()
            }));
        }
    }

    #[test]
    fn hero_pace_switches_both_window_and_denominator() {
        let mut pace = Pace::default();
        let fast = from_counts(&[0, 8, 16, 24]);
        let slow = from_counts(&[0, 8, 12, 20, 24]);
        for _ in 0..4 {
            pace.record(&fast, false);
        }
        assert_eq!(pace.forecast(), None);
        for _ in 0..4 {
            pace.record(&slow, true);
        }
        pace.record(&Jungle::default(), true);
        assert_eq!((pace.n, pace.support(), pace.by_hero()), (8, 4, false));
        assert_eq!(pace.forecast(), Some((180, 240)));
        pace.record(&slow, true);
        assert_eq!((pace.n, pace.support(), pace.by_hero()), (5, 5, true));
        assert_eq!(pace.forecast(), Some((240, 300)));
    }

    #[test]
    fn first_lane_participation_respects_subsecond_order_and_unknown_assists() {
        let g = Game {
            valid: true,
            jungler: true,
            team: 100,
            pid: 2,
            ..Default::default()
        };
        let mut t = json!({"frames":[
            {"timestamp": 240076, "participantFrames":{"2":{"jungleMinionsKilled":24}}},
            {"timestamp": 180053, "participantFrames":{"2":{"jungleMinionsKilled":20}},
             "events":[
                {"type":"CHAMPION_KILL","timestamp":130900,"position":{"x":1400,"y":11000},"killerId":2,"assistingParticipantIds":[]},
                {"type":"CHAMPION_KILL","timestamp":130100,"position":{"x":11000,"y":1400},"killerId":1,"assistingParticipantIds":[2]}]},
            {"timestamp": 120030, "participantFrames":{"2":{"jungleMinionsKilled":8}}},
            {"timestamp": 60013, "participantFrames":{"2":{"jungleMinionsKilled":0}}}
        ]});
        let j = analyze_time(&g, &t).unwrap();
        assert_eq!(j.clear, Some((180, 240)));
        assert_eq!(j.takedowns[0], (130, 2, 11000, 1400));
        assert_eq!(j.first_support, Some(true));
        t["frames"][1]["events"][1]["killerId"] = json!(2);
        for (ids, expected) in [
            (json!([3]), Some(true)),
            (json!([]), Some(false)),
            (json!(null), None),
            (json!([99]), None),
        ] {
            t["frames"][1]["events"][1]["assistingParticipantIds"] = ids;
            assert_eq!(analyze_time(&g, &t).unwrap().first_support, expected);
        }
    }
}
