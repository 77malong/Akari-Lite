//! Aggregate only comparable completed games. Raw counts and weighted ranking
//! are kept apart so that a single matching game can never become three samples.
use crate::{
    Dot, Row,
    analysis::*,
    jungle::{Area, area},
};
#[path = "forecast.rs"]
mod forecast;
pub const LANES: [&str; 3] = ["上路", "中路", "下路"];
const ROUTES: [&str; 4] = ["上转下", "下转上", "上半区活动", "下半区活动"];
#[derive(Default)]
pub struct Scout {
    pub plan: forecast::Plan,
    pub n: usize,
    pub hits: [usize; 3],
    pub openings: [usize; 3],
    pub first: Vec<i64>,
    pub times: [Vec<i64>; 3],
    pub objectives: [Vec<i64>; 4],
    pub repeat: [usize; 3],
    pub lanes: [usize; 3],
    pub seen: usize,
    pub early_first: [usize; 3],
    pub complete: usize,
    pub in_period: usize,
    pub same_hero: usize,
    pub matched: usize,
    pub same_side: usize,
    invaded: usize,
    opening_times: [Vec<i64>; 3],
    weights: [usize; 3],
    start: [usize; 2],
    start_count: [usize; 2],
    routes: [usize; 4],
    route_count: [usize; 4],
    minute3: [usize; 2],
    at_three: [usize; 2],
}
pub fn range(t: &[i64]) -> Option<(i64, i64)> {
    if t.len() < 3 {
        return None;
    }
    let mut times = t.to_vec();
    times.sort_unstable();
    Some((
        times[(times.len() - 1) / 4],
        times[(3 * (times.len() - 1)).div_ceil(4)],
    ))
}
fn span(period: i32) -> (i64, i64) {
    match period {
        1 => (90, 240),
        2 => (241, 480),
        3 => (481, 840),
        _ => (90, 840),
    }
}
pub(crate) fn window(v: &[i64]) -> String {
    range(v)
        .map(|(a, b)| format!("{}–{}", duration(a), duration(b)))
        .unwrap_or_else(|| "不足 3 场".into())
}
fn ratio(k: usize, n: usize) -> String {
    if n == 0 {
        "暂无".into()
    } else {
        format!("{k}/{n} 场")
    }
}
fn winner<const N: usize>(score: [usize; N], n: [usize; N]) -> Option<usize> {
    let best = (0..N).max_by_key(|&i| score[i])?;
    (n[best] >= 3 && (0..N).all(|i| i == best || score[i] * 100 < score[best] * 92)).then_some(best)
}
fn patch(v: &str) -> (&str, &str) {
    let mut parts = v.split('.');
    (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    )
}
impl Scout {
    #[cfg(test)]
    pub fn read<'a>(games: impl Iterator<Item = &'a Jungle>, period: i32) -> Self {
        let mut s = Self::default();
        for j in games {
            s.record(j, period, 1)
        }
        s
    }
    pub fn context<'a>(
        games: impl Iterator<Item = &'a Game>,
        period: i32,
        hero: i64,
        side: i64,
    ) -> Self {
        let mut s = Self::default();
        // Newest first. Only the latest *history* patch is known at prediction time.
        let mut latest = None;
        for (rank, g) in games.take(crate::depth::LIMIT).enumerate() {
            let Some(j) = g.analysis.as_ref().filter(|j| j.covers(4)) else {
                continue;
            };
            let h = hero > 0 && g.hero == hero;
            s.plan.record(j, h, g.team, side);
            let b = side > 0 && g.team == side;
            s.same_hero += usize::from(h);
            s.same_side += usize::from(b);
            s.matched += usize::from(h && b);
            let ver = patch(&g.version);
            let newest = *latest.get_or_insert(ver);
            let recent = if newest == ver {
                4
            } else if newest.0 == ver.0 {
                3
            } else {
                2
            };
            // Same weights as 0.3.2 for the original 50 rows. Then decay
            // continuously instead of subtracting a rank of 100+ from 100.
            let rank = rank.max(g.history_rank);
            let age = if rank < 50 { 100 - rank } else { 2500 / rank };
            let weight =
                recent * age * (4 + 2 * usize::from(h) + usize::from(b) + 2 * usize::from(h && b));
            s.record(j, period, weight);
        }
        s
    }
    fn record(&mut self, g: &Jungle, period: i32, w: usize) {
        if !g.covers(4) {
            return;
        }
        self.n += 1;
        self.invaded += usize::from(g.invade != [0, 0]);
        let (lo, hi) = span(period);
        if let Some(i) = g.opening {
            self.start[i] += w;
            self.start_count[i] += 1
        }
        for i in 0..4 {
            if g.routes[i] > 0 {
                self.routes[i] += w;
                self.route_count[i] += 1
            }
            if g.time_n[i] > 0 && g.times[i] > 0. {
                self.objectives[i].push(g.times[i].round() as i64)
            }
        }
        let first = g.takedowns.iter().min_by_key(|e| e.0);
        if let Some(&(sec, i, ..)) = first
            && sec <= 240
        {
            self.early_first[i] += 1
        }
        if g.covers(14) {
            self.complete += 1;
            if let Some(&(t, i, ..)) = first {
                self.first.push(t);
                self.openings[i] += 1;
                self.weights[i] += w;
                self.opening_times[i].push(t);
            }
        }
        for &(x, y, m) in &g.points {
            if m == 3 && !matches!(area(x, y), Area::Base | Area::Other | Area::Lane(1)) {
                let i = usize::from(x > y);
                self.minute3[i] += w;
                self.at_three[i] += 1
            }
        }
        if !g.covers((hi / 60) as usize) {
            return;
        }
        self.in_period += 1;
        for &(x, y, m) in &g.points {
            if m == 0 || !(if period <= 1 { 0 } else { lo }..=hi).contains(&(m as i64 * 60)) {
                continue;
            }
            match area(x, y) {
                Area::Base | Area::Other => continue,
                Area::Lane(i) => self.lanes[i] += 1,
                _ => {}
            }
            self.seen += 1;
        }
        for i in 0..3 {
            let mut ts = g
                .takedowns
                .iter()
                .filter(|&&(t, l, ..)| l == i && (lo..=hi).contains(&t))
                .map(|e| e.0);
            let Some(a) = ts.clone().min() else { continue };
            self.hits[i] += 1;
            self.times[i].push(a);
            // A second kill alone could be a double kill or a long fight.
            if ts.any(|b| {
                b - a >= 60
                    && g.points.iter().any(|&(x, y, m)| {
                        let t = m as i64 * 60;
                        m > 0
                            && a < t
                            && t < b
                            && !matches!(area(x, y), Area::Other)
                            && area(x, y) != Area::Lane(i)
                    })
            }) {
                self.repeat[i] += 1
            }
        }
    }
    pub fn lead(&self) -> Option<usize> {
        winner(self.weights, self.openings)
    }
    pub fn opening(&self) -> Option<usize> {
        winner(self.start, self.start_count)
    }
    pub fn third_minute(&self) -> Option<usize> {
        winner(self.minute3, self.at_three)
    }
    pub fn route(&self) -> Option<usize> {
        winner(self.routes, self.route_count)
    }
    pub fn forecast(&self) -> Option<(usize, i64, i64)> {
        let i = self.lead()?;
        let (a, b) = range(&self.opening_times[i])?;
        Some((i, a, b))
    }
    pub fn route_text(&self) -> String {
        let start = self
            .opening()
            .map(|i| ["上半区起步", "下半区起步"][i])
            .unwrap_or("起点分散");
        let n = self.route_count.iter().sum();
        if let Some(i) = self.route() {
            format!("{start} · {} {}", ROUTES[i], ratio(self.route_count[i], n))
        } else {
            format!("{start} · 路线分散，{} 场可辨", n)
        }
    }
    pub fn short(&self) -> (String, String) {
        if let Some(outlook) = self.plan.short() {
            return outlook;
        }
        // The old quartiles describe observed timings only. Never present
        // them as the new, fixed-width timed guess.
        if let Some((i, a, b)) = self.forecast() {
            return (
                format!(
                    "历史{} {}/{}",
                    LANES[i], self.openings[i], self.complete
                ),
                format!("{}–{} · 历史区间", duration(a), duration(b)),
            );
        }
        let lead = if self.first.len() < 3 {
            "样本不足"
        } else {
            "分路分散"
        };
        (
            format!("首参杀 · {lead}"),
            format!("{} 场有记录 · 暂不估时", self.first.len()),
        )
    }
    fn four(&self) -> String {
        let [a, b, c] = self.early_first;
        format!(
            "4 分前首参杀  上 {a}  中 {b}  下 {c}  未记录 {}",
            self.n - a - b - c
        )
    }
    fn split(&self) -> String {
        let [a, b, c] = self.openings;
        format!(
            "14 分前首参杀  上 {a}  中 {b}  下 {c}  未记录 {}",
            self.complete - self.first.len()
        )
    }
    pub fn brief(&self, j: &Jungle, enemy: bool, role: i32) -> String {
        let invade = ratio(self.invaded, j.trackable as usize);
        let mut lines = vec![
            format!(
                "{} · {} 场  同英雄 {}  同阵营 {}  两者相同 {}",
                if enemy { "对方" } else { "我方" },
                self.n,
                self.same_hero,
                self.same_side,
                self.matched
            ),
            format!("首轮 {}  ·  入侵迹象 {}", self.route_text(), invade),
            self.plan.headline(),
            self.plan.phases(),
            self.four(),
            self.split(),
        ];
        let mine = match role {
            1 => Some(0),
            3 => Some(1),
            4 | 5 => Some(2),
            _ => None,
        };
        if let Some(i) = mine {
            lines.push(format!(
                "{}首次参杀 {} · {}",
                LANES[i],
                ratio(self.hits[i], self.in_period),
                window(&self.times[i])
            ))
        } else {
            lines.push(format!(
                "4 分前野河交手 {} 场 · 同路再现 {} 次",
                j.contests,
                self.repeat.iter().sum::<usize>()
            ))
        }
        lines.push(format!(
            "本队首龙 {} · 首次拿龙 {}",
            ratio(j.first as usize, j.total as usize),
            window(&self.objectives[0])
        ));
        lines.join("\n")
    }
    pub fn tips(&self, j: &Jungle) -> Vec<Row> {
        if self.n == 0 {
            return vec![];
        }
        let mut rows = vec![];
        let mut add = |title: &str, sub: String, mid: String| {
            rows.push(Row {
                title: title.into(),
                sub: sub.into(),
                mid: mid.into(),
                ..Default::default()
            })
        };
        add(
            "首次参杀",
            self.plan.headline(),
            self.plan.phases(),
        );
        self.plan.details(&mut add);
        add("首参杀分布", self.four(), self.split());
        let third = self.third_minute().map_or("分散", |i| ["偏上", "偏下"][i]);
        add(
            "首轮路线",
            format!("{} · 3 分钟{third}", self.route_text()),
            format!(
                "上转下 {} 场 · 下转上 {} 场 · 同侧上 {} 场 · 同侧下 {} 场。结合前 4 分钟的位置和发育。",
                j.routes[0], j.routes[1], j.routes[2], j.routes[3]
            ),
        );
        add(
            "入侵迹象",
            format!(
                "对方上野区 {} 场 · 对方下野区 {} 场 · 有效 {} 场",
                j.invade[0], j.invade[1], j.trackable
            ),
            format!(
                "前 4 分钟有野区或河道参杀 {} 场。仅凭位置无法确定是否抢到野怪。",
                j.contests
            ),
        );
        let with_damage = if j.contact > 0 {
            format!("另有 {} 场记录到对英雄伤害，但没有参杀。", j.contact)
        } else {
            "未记录参杀时，无法确认是否有过抓人尝试。".into()
        };
        add(
            "早期交手",
            format!(
                "3 分前参杀 {} 场 · 3 至 4 分参杀 {} 场",
                j.early[0], j.early[1]
            ),
            with_damage,
        );
        for i in 0..3 {
            let t = &self.times[i];
            let note = if let Some((a, b)) = range(t) {
                if b - a > 240 {
                    "时段分散，结合兵线和实际视野判断。".into()
                } else {
                    format!(
                        "{} 以前留意{}，实际到线可能更早。",
                        duration(a),
                        ["上河道与三角草", "中路两侧河道", "下河道与三角草"][i]
                    )
                }
            } else {
                "该路样本较少，暂不给出时间。".into()
            };
            add(
                LANES[i],
                format!(
                    "有参杀 {} · 该路首次 {} · 离开后再参杀 {} 场",
                    ratio(self.hits[i], self.in_period),
                    window(t),
                    self.repeat[i]
                ),
                note,
            )
        }
        for (i, name) in ["小龙", "巢虫", "先锋", "大龙"].into_iter().enumerate() {
            let t = &self.objectives[i];
            let extra = if i == 0 {
                format!(" · 首龙 {}", ratio(j.first as usize, j.total as usize))
            } else {
                String::new()
            };
            add(
                name,
                format!(
                    "本队首次拿到 {} · {}{}",
                    window(t),
                    ratio(t.len(), self.n),
                    extra
                ),
                format!(
                    "其中 {} 场明确记录打野击杀或助攻。资源归队不代表打野在场。",
                    j.joined[i]
                ),
            )
        }
        rows
    }
    pub fn by_lane(&self) -> Vec<Row> {
        (0..3)
            .map(|i| Row {
                title: LANES[i].into(),
                sub: ratio(self.hits[i], self.in_period).into(),
                id: self.openings[i] as i32,
                mid: window(&self.times[i]).into(),
                end: if self.seen > 0 {
                    percent(self.lanes[i] as f64 / self.seen as f64)
                } else {
                    "—".into()
                }
                .into(),
                rate: (self.hits[i] * 100 / self.in_period.max(1)) as i32,
                on: winner(self.hits, self.hits) == Some(i),
                ..Default::default()
            })
            .collect()
    }
}
pub fn points(j: &Jungle, period: i32) -> Vec<Dot> {
    let (lo, hi) = span(period);
    let at = |x: i64, y: i64, kill| Dot {
        u: (x as f32 / 15000.).clamp(0., 1.),
        v: (1. - y as f32 / 15000.).clamp(0., 1.),
        kill,
    };
    j.points
        .iter()
        .filter(|(_, _, m)| {
            *m > 0 && (if period <= 1 { 0 } else { lo }..=hi).contains(&(*m as i64 * 60))
        })
        .map(|&(x, y, _)| at(x, y, false))
        .chain(
            j.takedowns
                .iter()
                .filter(|(t, ..)| (lo..=hi).contains(t))
                .map(|&(_, _, x, y)| at(x, y, true)),
        )
        .take(1200)
        .collect()
}
pub fn period_map<'a>(games: impl Iterator<Item = &'a Game>, period: i32) -> Vec<Dot> {
    let minute = (span(period).1 / 60) as usize;
    let mut out = Vec::new();
    for j in games
        .filter_map(|g| g.analysis.as_ref())
        .filter(|j| j.covers(minute))
    {
        out.extend(points(j, period));
    }
    out.truncate(1200);
    out
}
