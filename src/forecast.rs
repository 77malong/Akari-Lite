//! Pre-match estimates only. No positions, timers, or events from the current game.
use super::{LANES, ratio};
#[cfg(test)]
use crate::Row;
use crate::{
    analysis::{Jungle, duration, percent},
    jungle::{Area, area, clear::Pace},
};

const MIN: usize = 5;
#[path = "timing.rs"]
mod timing;
#[cfg(test)]
const START: i64 = 105;
#[cfg(test)]
const TIMES: [i64; 7] = [START, 165, 225, 285, 345, 465, 585];

#[cfg(test)]
#[path = "../tests/jungle/plan.rs"]
mod tests;

// The clock scenario and the single pregame guess share the same scoring.
// A game without a first participation is kept in n, never converted to a kill.
struct Event {
    sec: i64,
    lane: usize,
    weight: usize,
    shared: Option<bool>,
}
#[derive(Default)]
pub struct Plan {
    profile: timing::Profile,
    pace: Pace,
    n: usize,
    events: Vec<Event>,
    half: [usize; 2],
    team: i64,
    moved: usize,
    traced: usize,
    early_visit: usize,
    seen: usize,
    early: usize,
    shared: usize,
    known: usize,
    sequence: [usize; 3],
}
fn half(j: &Jungle, at: usize) -> Option<usize> {
    let &(x, y, _) = j.points.iter().find(|p| p.2 == at)?;
    ((5100..=24600).contains(&(x + y)) && (x - y).abs() > 2000).then_some(usize::from(x > y))
}
fn span(t: i64, width: i64) -> String {
    format!("{}–{}", duration(t), duration(t + width))
}

impl Plan {
    pub(super) fn record(&mut self, j: &Jungle, hero: bool, past: i64, team: i64) {
        self.pace.record(j, hero);
        if !j.covers(14) {
            return;
        }
        self.n += 1;
        self.team = team;
        // Mirror early sides, not the mid lane. Later visits use absolute map lanes.
        let known = matches!(team, 100 | 200) && matches!(past, 100 | 200);
        let mirror = known && team != past;
        if let Some(from) = half(j, 2) {
            if known {
                self.half[from ^ usize::from(mirror)] += 1;
            }
            if let Some(to) = half(j, 3) {
                self.traced += 1;
                self.moved += usize::from(from != to);
            }
        }

        let first = j.takedowns.iter().min_by_key(|e| e.0);
        self.profile.record(j, hero, mirror, known);
        // Count one game, not the number of frames in a lane. Do not turn
        // unsupported visits into labels for failed ganks or active engagement.
        let mut seen = 0;
        let mut visited = false;
        for &(x, y, m) in &j.points {
            if (2..=4).contains(&m) {
                seen += 1;
                if let Area::Lane(i) = area(x, y) {
                    visited |= !j
                        .takedowns
                        .iter()
                        .any(|&(sec, lane, ..)| lane == i && (sec - m as i64 * 60).abs() <= 30);
                }
            }
        }
        if seen == 3 {
            self.seen += 1;
            self.early_visit += usize::from(visited);
        }
        let Some(&(sec, lane, ..)) = first else {
            return;
        };
        if sec < 240 {
            self.early += 1;
            if let Some(together) = j.first_support {
                self.known += 1;
                self.shared += usize::from(together);
            }
        }
        // The nominal crossing is bracketed by two minute frames. Do not
        // force a temporal order if the fight occurred in that same minute.
        if let Some((a, b)) = j.clear {
            self.sequence[if sec < a {
                0
            } else if sec > b {
                2
            } else {
                1
            }] += 1;
        }
        self.events.push(Event {
            sec,
            lane: if sec < 240 && mirror { 2 - lane } else { lane },
            weight: (1 + usize::from(hero)) * (1 + usize::from(known && !mirror)),
            shared: j.first_support,
        });
    }
    pub fn clear(&self) -> Option<(i64, i64)> {
        self.pace.forecast()
    }
    pub fn phase(&self, sec: i64) -> Option<usize> {
        if self.n < MIN || !(90..=840).contains(&sec) {
            return None;
        }
        if sec >= 240 {
            return Some(2);
        }
        let [a, b] = self.half;
        if a + b < 3 {
            return None;
        }
        let below = b > a || (a == b && self.team == 100);
        Some(2 * usize::from(below ^ (sec >= 180)))
    }

    #[cfg(test)]
    fn remaining(&self, now: i64) -> usize {
        self.n - self.events.iter().filter(|e| e.sec < now).count()
    }
    // The next five whole-minute starts are candidate three-minute windows.
    // Start with a conservative bot prior for the nearest window (ten score
    // units, never ten games) only when supported by past observations.
    // Other windows and lanes can win on evidence. No actual clock is read.
    #[cfg(test)]
    pub fn later(&self, now: i64) -> Option<(usize, i64)> {
        if !(START..=645).contains(&now) || self.remaining(now) < MIN {
            return None;
        }
        self.best_from((now + 15 + 59) / 60 * 60)
    }
    fn best_from(&self, first: i64) -> Option<(usize, i64)> {
        if self.n < MIN
            || self
                .events
                .iter()
                .filter(|e| e.sec >= first)
                .take(3)
                .count()
                < 3
        {
            return None;
        }
        let mut best = None;
        let mut top = 0;
        for k in 0..5 {
            let t = first + k * 60;
            if t + 180 > 840 {
                break;
            }
            let mut votes = [0; 3];
            for e in &self.events {
                if (t..t + 180).contains(&e.sec) {
                    votes[e.lane] += e.weight
                }
            }
            for lane in [2, 0, 1] {
                if votes[lane] == 0 {
                    continue;
                }
                let w = votes[lane] + if t == first && lane == 2 { 10 } else { 0 };
                if w > top {
                    top = w;
                    best = Some((lane, t));
                }
            }
        }
        best
    }
    pub fn pick(&self, width: i64) -> Option<(usize, i64)> {
        match width {
            60 => Some((self.phase(120)?, 120)),
            180 => self.best_from(120),
            _ => None,
        }
    }
    #[cfg(test)]
    pub fn single(&self) -> Option<usize> {
        self.pick(180).map(|p| p.0)
    }
    fn count(&self, t: i64, w: i64, lane: Option<usize>) -> usize {
        self.events
            .iter()
            .filter(|e| (t..t + w).contains(&e.sec) && lane.is_none_or(|l| l == e.lane))
            .count()
    }
    fn pace_text(&self) -> String {
        self.clear().map_or_else(
            || "24 野刀 · 数据分散或不足".into(),
            |(a, b)| {
                format!(
                    "24 野刀约 {}  ·  {} {}",
                    span(a, b - a),
                    if self.pace.by_hero() {
                        "同英雄"
                    } else {
                        "样本"
                    },
                    ratio(self.pace.support(), self.pace.n)
                )
            },
        )
    }
    pub(super) fn short(&self) -> Option<(String, String)> {
        let (lane, t) = self.pick(180)?;
        let n = self.count(t, 180, Some(lane));
        Some((
            format!("首参杀参考 · {}", LANES[lane]),
            format!("{}  {}/{} 场", span(t, 180), n, self.n),
        ))
    }
    pub(super) fn phases(&self) -> String {
        if let (Some(i), Some(k)) = (self.timed(120), self.timed(180)) {
            format!(
                "2:00–3:00 {}  ·  3:00–4:00 {}  ·  4:00–5:00 下路基准",
                LANES[i], LANES[k]
            )
        } else if !matches!(self.team, 100 | 200) {
            "选择蓝方或红方查看分时方向".into()
        } else {
            "分时方向样本不足".into()
        }
    }
    pub(super) fn headline(&self) -> String {
        let when = self
            .clear()
            .map(|(a, b)| span(a, b - a))
            .unwrap_or_else(|| "样本不足".into());
        let where_when = self
            .pick(180)
            .map(|(l, t)| {
                format!(
                    "{} {}  {}/{} 场",
                    span(t, 180),
                    LANES[l],
                    self.count(t, 180, Some(l)),
                    self.n
                )
            })
            .unwrap_or_else(|| "暂不估时".into());
        format!("24 野刀  {when}     /     首参杀  {where_when}")
    }
    #[cfg(test)]
    pub fn steps(&self) -> Vec<Row> {
        TIMES
            .into_iter()
            .map(|now| {
                let n = self.remaining(now);
                let t = now + 15;
                let near = self.count(t, 60, None);
                let next = if let Some((lane, start)) = self.later(now) {
                    let k = self.count(start, 180, Some(lane));
                    let shared = self
                        .events
                        .iter()
                        .filter(|e| {
                            e.shared == Some(true)
                                && e.lane == lane
                                && (start..start + 180).contains(&e.sec)
                        })
                        .count();
                    format!(
                        "{}  {}  ·  同段同路 {k}/{n} 场  ·  其中确认协同 {shared} 场",
                        span(start, 180),
                        LANES[lane]
                    )
                } else {
                    "可比记录不足，暂不估时".into()
                };
                let focus = if let Some(l) = self.phase(t).filter(|_| t < 240 && n >= MIN) {
                    format!("，其中{} {} 场", LANES[l], self.count(t, 60, Some(l)))
                } else {
                    String::new()
                };
                Row {
                    title: duration(now).into(),
                    sub: next.into(),
                    mid: if n == 0 {
                        "历史中没有符合条件的对局".to_string()
                    } else {
                        let basis = if matches!(self.team, 100 | 200) {
                            "前 4 分钟按阵营换算"
                        } else {
                            "按原分路统计"
                        };
                        format!("{}  有首参杀 {near}/{n} 场{focus}  ·  {basis}", span(t, 60))
                    }
                    .into(),
                    ..Default::default()
                }
            })
            .collect()
    }
    pub(super) fn details(&self, mut add: impl FnMut(&str, String, String)) {
        let [before, during, after] = self.sequence;
        add(
            "刷野进度",
            self.pace_text(),
            "按分钟估计首次达到 24 野刀的时段。河蟹、反野也可能计入，无法确认六组全清。".into(),
        );
        add(
            "抓人节奏",
            format!("首参杀在 24 刀前 {before} 场  ·  同分钟 {during} 场  ·  之后 {after} 场"),
            format!(
                "仅比较两项都有记录的 {} 场。同一分钟无法判断先后。",
                before + during + after
            ),
        );
        let chance = self
            .intent()
            .map(percent)
            .unwrap_or_else(|| "样本不足".into());
        add(
            "早期协同",
            format!(
                "4 分前协同首参杀估计  {chance}  ·  有队友参与 {}/{} 场",
                self.shared, self.known
            ),
            "估计包含未参杀的对局。右侧仅计有首参杀且协同信息完整的样本，无法区分主动抓人和支援。"
                .into(),
        );
        add(
            "到线线索",
            format!(
                "4 分前首参杀 {}  ·  到线但无同路参杀 {}",
                ratio(self.early, self.n),
                ratio(self.early_visit, self.seen)
            ),
            "检查第 2、3、4 分钟的位置和前后 30 秒的参杀。只路过、逼退和未成功的抓人难以区分。"
                .into(),
        );
        add(
            "分时方向",
            self.phases(),
            format!(
                "第 2、3 分钟换半区 {}。先看历史半区，3 分钟方向不明时才按换边估计。",
                ratio(self.moved, self.traced)
            ),
        );
    }
}
