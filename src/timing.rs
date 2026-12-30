//! The unadjusted 0.3.5 schedule is computed exclusively from completed games.
//! Each minute contributes at most one encounter per game, including quiet games.
use super::{LANES, MIN, Plan, span};
use crate::{
    Band,
    analysis::{Jungle, duration, percent},
};

#[derive(Default, Copy, Clone)]
struct Bin {
    lanes: [usize; 3],
    hero: [usize; 3],
}
impl Bin {
    fn total(&self) -> usize {
        self.lanes.iter().sum()
    }
}
#[derive(Default)]
pub(super) struct Profile {
    minutes: [Bin; 12],
    // Per game, newest first. For each late stage keep top-minus-bot
    // and mid-minus-bot only. A game with no evidence still occupies a row.
    margins: Vec<[[i8; 2]; 3]>,
    third: [usize; 2],
    hero_n: usize,
    hero_known: usize,
    hero_co: usize,
}
fn index(start: i64) -> Option<usize> {
    ((120..=780).contains(&start) && start % 60 == 0).then(|| (start / 60 - 2) as usize)
}
fn stage(i: usize) -> std::ops::Range<usize> {
    match i {
        3..=5 => 3..6,
        6..=7 => 6..8,
        8..=11 => 8..12,
        _ => i..i + 1,
    }
}

impl Profile {
    pub(super) fn record(&mut self, j: &Jungle, hero: bool, mirror: bool, known: bool) {
        if known && let Some(half) = super::half(j, 3) {
            self.third[half ^ usize::from(mirror)] += 1;
        }
        // analyze_time returns time-ordered evidence. Do not depend on array
        // order for the first participation in a restored or synthetic game.
        let first = j.takedowns.iter().min_by_key(|t| t.0);
        if hero {
            self.hero_n += 1;
            if first.is_none_or(|e| e.0 >= 240) || j.first_support.is_some() {
                self.hero_known += 1;
                self.hero_co +=
                    usize::from(first.is_some_and(|e| e.0 < 240) && j.first_support == Some(true));
            }
        }
        let mut previous = None;
        let mut used = [false; 12];
        let mut margins = [[0; 2]; 3];
        for &(sec, lane, ..) in &j.takedowns {
            let chain = previous.is_some_and(|s| sec - s < 30);
            previous = Some(sec);
            if !(120..840).contains(&sec) || lane >= 3 {
                continue;
            }
            let i = (sec / 60 - 2) as usize;
            if used[i] || chain || (sec < 300 && first.is_none_or(|v| v.0 != sec)) {
                continue;
            }
            used[i] = true;
            let lane = if sec < 240 && mirror { 2 - lane } else { lane };
            self.minutes[i].lanes[lane] += 1;
            self.minutes[i].hero[lane] += usize::from(hero);
            if i >= 3 {
                let group = usize::from(i >= 6) + usize::from(i >= 8);
                for (l, value) in margins[group].iter_mut().enumerate() {
                    *value += i8::from(l == lane) - i8::from(lane == 2);
                }
            }
        }
        self.margins.push(margins);
    }
    fn counts(&self, i: usize) -> [usize; 3] {
        let mut totals = [0; 3];
        for j in stage(i) {
            for (n, x) in totals.iter_mut().zip(self.minutes[j].lanes) {
                *n += x
            }
        }
        totals
    }
}

impl Plan {
    /// Proxy: first lane takedown before 4:00 with another participant.
    /// Unknown assist lists are not turned into negative examples.
    pub fn intent(&self) -> Option<f64> {
        let n = self.n - self.early + self.known;
        (n >= MIN).then(|| {
            (self.shared + self.profile.hero_co + 8) as f64
                / (n + self.profile.hero_known + 20) as f64
        })
    }
    pub fn timed(&self, start: i64) -> Option<usize> {
        let i = index(start)?;
        if self.n < MIN {
            return None;
        }
        if i == 1
            && let Some(lane) = self.third_side()
        {
            return Some(lane);
        }
        if i < 3 {
            return self.phase(start);
        }
        let [a, b, c] = self.profile.counts(i);
        // A burst confined to one part of the history isn't a stable habit.
        // Require a lead of four observations and a lead in both halves.
        let lane = usize::from(b > a);
        let lead = a.max(b).saturating_sub(c);
        if lead <= 3 {
            return Some(2);
        }
        let group = usize::from(i >= 6) + usize::from(i >= 8);
        let recent: i32 = self.profile.margins[..self.n.div_ceil(2)]
            .iter()
            .map(|row| i32::from(row[group][lane]))
            .sum();
        Some(if recent > 0 && recent < lead as i32 {
            lane
        } else {
            2
        })
    }
    fn third_side(&self) -> Option<usize> {
        let [a, b] = self.profile.third;
        (a + b >= 3 && a != b).then_some(2 * usize::from(b > a))
    }
    // Only the middle stage has a weak enough overall bot prior to allow
    // a second historical candidate. Never use the location of a live event.
    pub fn alternative(&self, start: i64) -> Option<usize> {
        if !(480..600).contains(&start) || self.timed(start) != Some(2) || self.focus(start) {
            return None;
        }
        let [top, mid, bot] = self.profile.counts(index(start)?);
        (top.max(mid) >= bot + 2).then_some(usize::from(mid > top))
    }
    pub fn chance(&self, start: i64) -> Option<f64> {
        let i = index(start)?;
        if self.n < MIN {
            return None;
        }
        if i < 3 {
            let bin = &self.profile.minutes[i];
            let prior = if i == 2 { 2 } else { 4 };
            Some(
                (bin.total() + bin.hero.iter().sum::<usize>() + prior) as f64
                    / (self.n + self.profile.hero_n + 20) as f64,
            )
        } else {
            let n = stage(i).len() * self.n;
            Some((self.profile.counts(i).iter().sum::<usize>() + 18) as f64 / (n + 100) as f64)
        }
    }
    // Diagnostic for weak evidence. A plain reference is still displayed.
    pub fn focus(&self, start: i64) -> bool {
        let Some(lane) = self.timed(start) else {
            return false;
        };
        let i = index(start).unwrap();
        if i < 3 {
            let bin = self.profile.minutes[i];
            bin.lanes[lane] >= 3
                && (bin.lanes[lane] + bin.hero[lane]) * 10 >= self.n + self.profile.hero_n
        } else {
            let counts = self.profile.counts(i);
            counts[lane] >= 5 && counts[lane] * 2 > counts.iter().sum::<usize>()
        }
    }

    pub fn bands(&self) -> Vec<Band> {
        if self.n == 0 {
            return vec![];
        }
        (0..12)
            .map(|i| {
                let start = 120 + 60 * i as i64;
                let name = if i < 3 { "首参杀" } else { "新交战" };
                let raw = self.profile.minutes[i];
                let [top, mid, bot] = raw.lanes;
                let lane = self.timed(start);
                let focus = self.focus(start);
                let estimate = self
                    .chance(start)
                    .map(percent)
                    .unwrap_or_else(|| "样本不足".into());
                let title = span(start, 60);
                let label = lane.map_or("未定", |l| LANES[l]);
                let basis = if i < 2 && !matches!(self.team, 100 | 200) {
                    "未选阵营"
                } else if lane.is_none() {
                    "方向不足"
                } else if !focus {
                    "弱参考"
                } else {
                    "历史偏向"
                };
                let summary = format!("{title}  ·  {label}");
                let desc = if self.n < MIN {
                    format!("完整历史不足 {MIN} 场")
                } else {
                    format!("{name} {estimate}  ·  {basis}")
                };
                let detail = format!(
                    "本分钟  上 {top}  中 {mid}  下 {bot}  未记录 {}    ·    {} 场",
                    self.n - raw.total(),
                    self.n
                );
                let note = if i < 3 {
                    let shared = self
                        .events
                        .iter()
                        .filter(|e| (start..start + 60).contains(&e.sec) && e.shared == Some(true))
                        .count();
                    let how = if i == 2 {
                        "下路基准"
                    } else if i == 0 {
                        "起步侧"
                    } else if self.third_side().is_some() {
                        "历史 3 分钟半区"
                    } else {
                        "换边参考"
                    };
                    format!(
                        "{}  ·  同分钟有队友协同 {shared} 场  ·  仅统计首次线上击杀或助攻",
                        if lane.is_some() { how } else { "无方向" }
                    )
                } else {
                    let range = stage(i);
                    format!(
                        "按 {}–{} 的历史估计  ·  连续参杀合并  ·  前后两半均支持才改猜其他路",
                        duration((range.start + 2) as i64 * 60),
                        duration((range.end + 2) as i64 * 60)
                    )
                };
                Band {
                    title: summary.into(),
                    sub: desc.into(),
                    mid: detail.into(),
                    end: note.into(),
                    hot: if self.n < MIN {
                        format!("完整历史不足 {MIN} 场")
                    } else {
                        format!("{name}约 {estimate}  ·  {basis} {label}")
                    }
                    .into(),
                    mark: title.into(),
                    start: start as i32,
                    lane: lane.map_or(-1, |k| k as i32),
                    alternative: self.alternative(start).map_or(-1, |k| k as i32),
                    probability: self.chance(start).unwrap_or(-1.) as f32,
                    intent: self.intent().unwrap_or(-1.) as f32,
                    strong: focus,
                    ..Default::default()
                }
            })
            .collect()
    }
}
