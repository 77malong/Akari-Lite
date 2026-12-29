//! Historical jungle behavior. Count matches (never kills) for lane preferences.
use crate::{Dot, Row, analysis::*};
pub const LANES: [&str; 3] = ["上路", "中路", "下路"];
#[derive(Default)]
pub struct Scout {
    pub n: usize,
    pub hits: [usize; 3],
    pub openings: [usize; 3],
    pub first: Vec<i64>,
    pub times: [Vec<i64>; 3],
    pub objectives: [Vec<i64>; 2],
    pub paths: [usize; 3],
    pub paths_n: usize,
    pub early: [usize; 2],
    pub measured: [usize; 2],
    pub repeat: [usize; 3],
    pub lanes: [usize; 3],
    pub seen: usize,
}
fn range(t: &[i64]) -> Option<(i64, i64)> {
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
pub(crate) fn window(v: &[i64]) -> String {
    range(v)
        .map(|(a, b)| format!("{}–{}", duration(a), duration(b)))
        .unwrap_or_else(|| "不足 3 场".into())
}
fn leader(n: [usize; 3]) -> Option<usize> {
    let max = *n.iter().max()?;
    if max < 3 || n.iter().filter(|&&k| k == max).count() != 1 {
        return None;
    }
    n.iter().position(|&k| k == max)
}
fn ratio(k: usize, n: usize) -> String {
    if n == 0 {
        "暂无".into()
    } else {
        format!("{k}/{n} 场")
    }
}
fn span(period: i32) -> (i64, i64) {
    match period {
        1 => (90, 240),
        2 => (241, 480),
        3 => (481, 840),
        _ => (90, 840),
    }
}
fn region(x: i64, y: i64) -> usize {
    if (y - x).abs() <= 3500 {
        1
    } else if y > x {
        0
    } else {
        2
    }
}
impl Scout {
    pub fn read<'a>(games: impl Iterator<Item = &'a Jungle>, period: i32) -> Self {
        let mut s = Self::default();
        let (lo, hi) = span(period);
        for g in games {
            if g.observed < 3 && g.takedowns.is_empty() {
                continue;
            }
            s.n += 1;
            let mut visits = [None; 3];
            let mut three = None;
            for &(x, y, m) in &g.points {
                if m == 3 {
                    three = Some(region(x, y))
                }
                let t = 60 * m as i64;
                if m > 0 && (if period <= 1 { 0 } else { lo }..=hi).contains(&t) {
                    s.lanes[region(x, y)] += 1;
                    s.seen += 1;
                }
            }
            if let Some(i) = three {
                s.paths[i] += 1;
                s.paths_n += 1;
            }
            for i in 0..2 {
                if g.observed >= 3 + i {
                    s.measured[i] += 1;
                    s.early[i] += usize::from(g.early[i] > 0);
                }
                if g.time_n[i] > 0 && g.times[i] > 0. {
                    s.objectives[i].push(g.times[i].round() as i64)
                }
            }
            if let Some(&(t, lane, _, _)) = g.takedowns.iter().min_by_key(|e| e.0) {
                s.first.push(t);
                s.openings[lane] += 1;
            }
            for &(t, i, _, _) in &g.takedowns {
                if !(lo..=hi).contains(&t) {
                    continue;
                }
                let (first, last) = visits[i].get_or_insert((t, t));
                *first = (*first).min(t);
                *last = (*last).max(t);
            }
            for (i, v) in visits.into_iter().enumerate() {
                if let Some((a, b)) = v {
                    s.hits[i] += 1;
                    s.times[i].push(a);
                    s.repeat[i] += usize::from(b - a >= 60)
                }
            }
        }
        s
    }
    pub fn short(&self) -> (String, String) {
        let Some((a, b)) = range(&self.first) else {
            return (
                format!("打野分析  ·  {} 场", self.n),
                format!("参杀 {} 场 · 暂不估时", self.first.len()),
            );
        };
        let first = leader(self.openings)
            .map(|i| {
                format!(
                    "首参杀偏{}  {}/{}",
                    LANES[i],
                    self.openings[i],
                    self.first.len()
                )
            })
            .unwrap_or_else(|| format!("参杀分散  ·  {} 场", self.first.len()));
        (
            first,
            format!(
                "{}–{}   {} 做眼",
                duration(a),
                duration(b),
                duration(a - 30)
            ),
        )
    }
    pub fn brief(&self, j: &Jungle, enemy: bool, role: i32) -> String {
        let mut lines = vec![format!(
            "{}打野  ·  近 {} 场有效时间线",
            if enemy { "对方" } else { "我方" },
            self.n
        )];
        if let Some((a, b)) = range(&self.first) {
            lines.push(format!(
                "首次线上参杀  {}–{}  ·  {} 场",
                duration(a),
                duration(b),
                self.first.len()
            ));
            lines.push(format!(
                "首次参杀在上路 {} 场    中路 {} 场    下路 {} 场",
                self.openings[0], self.openings[1], self.openings[2]
            ));
            let lane = match role {
                1 => Some(0),
                3 => Some(1),
                4 | 5 => Some(2),
                _ => None,
            };
            let target = lane.or_else(|| leader(self.openings));
            if let Some(i) = target {
                let where_at = ["上河道与三角草", "河道两侧草丛", "下河道与三角草"][i];
                let plan = if !enemy {
                    "留控制，兵线别推得太深"
                } else if role == 2 {
                    "观察线权，准备反蹲"
                } else {
                    "补眼后靠有视野的一侧补刀"
                };
                let warn = range(&self.times[i]).map_or(a, |(lo, _)| lo);
                lines.push(format!(
                    "{}有参杀 {}。{} 前留意{}，{}。",
                    LANES[i],
                    ratio(self.hits[i], self.n),
                    duration(warn.min(a) - 30),
                    where_at,
                    plan
                ));
            } else {
                lines.push("首抓较分散。观察压线最深的一路，优先照看无闪现的队友。".into())
            }
        } else {
            lines.push(format!(
                "线上首次参杀仅 {} 场，暂不估时。",
                self.first.len()
            ))
        }
        for (i, title) in ["小龙", "巢虫"].into_iter().enumerate() {
            if let Some((lo, hi)) = range(&self.objectives[i]) {
                lines.push(format!(
                    "{}  {}–{}  ·  {} 场，{} 前看河道",
                    title,
                    duration(lo),
                    duration(hi),
                    self.objectives[i].len(),
                    duration((lo - 40).max(0))
                ))
            }
        }
        if j.total > 0 {
            lines.push(format!(
                "首龙 {}/{} 场  ·  点击小地图查看分路和开野",
                j.first, j.total
            ))
        }
        lines.join("\n")
    }
    pub fn tips(&self, j: &Jungle) -> Vec<Row> {
        let mut rows = vec![];
        let mut add = |title: &str, sub: String, mid: String| {
            rows.push(Row {
                title: title.into(),
                sub: sub.into(),
                mid: mid.into(),
                ..Default::default()
            })
        };
        if self.n == 0 {
            return rows;
        }
        if let Some((start, end)) = range(&self.first) {
            let (target, advice) = if let Some(i) = leader(self.openings) {
                (
                    format!("{}先防", LANES[i]),
                    format!(
                        "{}场先在{}参杀。{} 前补{}视野，没看到对方时别压过河。",
                        self.openings[i],
                        LANES[i],
                        duration(start - 30),
                        ["上河道", "两侧河道", "下河道"][i]
                    ),
                )
            } else {
                (
                    "分路分散".to_string(),
                    format!(
                        "{} 前补河道视野。先看哪条线压得深，再决定支援方向。",
                        duration(start - 30)
                    ),
                )
            };
            add(
                "首次参杀",
                format!(
                    "{}–{}  ·  {}  ·  {}",
                    duration(start),
                    duration(end),
                    target,
                    ratio(self.first.len(), self.n)
                ),
                advice,
            )
        } else {
            add(
                "首次参杀",
                format!("有记录 {}  ·  暂不估时", ratio(self.first.len(), self.n)),
                "线上参杀不足 3 场。先看双方推线情况，再决定河道眼位。".into(),
            )
        }
        let early = self.measured[0] >= 3 && self.early[0] * 3 >= self.measured[0];
        add(
            "前期接触",
            format!(
                "3 分钟前 {}  ·  3–4 分钟 {}",
                ratio(self.early[0], self.measured[0]),
                ratio(self.early[1], self.measured[1])
            ),
            if early {
                "早期交手较多。第三波线前留位移，先确认河道再换血。"
            } else {
                "3–4 分钟留意河道入口。伤害或参杀记录也可能来自野区交手。"
            }
            .into(),
        );
        if let Some(i) = leader(self.paths) {
            add(
                "刷野动向",
                format!(
                    "3 分钟在{}  ·  {}",
                    ["上半区", "中部", "下半区"][i],
                    ratio(self.paths[i], self.paths_n)
                ),
                [
                    "上路和中路先看上河道。下半区没视野时仍要防绕后。",
                    "中路两侧草先探一侧，靠有视野的一边补刀。",
                    "下路留意三角草和河道口，中路靠有视野的一侧。",
                ][i]
                    .into(),
            )
        }
        if let Some(i) = leader(self.repeat) {
            add(
                "重复施压",
                format!(
                    "{}两次参杀间隔至少 1 分钟  ·  {}",
                    LANES[i],
                    ratio(self.repeat[i], self.n)
                ),
                "交闪后别马上推回去，先补绕后眼。多次参杀不一定代表多次到访。".into(),
            )
        }
        for i in 0..2 {
            let t = &self.objectives[i];
            let first = if i == 0 && j.total > 0 {
                format!("  ·  首龙 {}/{} 场", j.first, j.total)
            } else {
                String::new()
            };
            let action = if let Some((a, _)) = range(t) {
                format!(
                    "{} 前看{}线权，提前排河道眼，别单人进黑区。",
                    duration((a - 40).max(0)),
                    if i == 0 { "中下" } else { "中上" }
                )
            } else {
                "样本不足 3 场，先根据线权和对方露头位置判断。".to_string()
            };
            add(
                ["小龙", "巢虫"][i],
                format!(
                    "{}  ·  本队拿到 {}{}",
                    window(t),
                    ratio(t.len(), self.n),
                    first
                ),
                action,
            );
        }
        rows
    }
    pub fn by_lane(&self) -> Vec<Row> {
        (0..3)
            .map(|i| Row {
                title: LANES[i].into(),
                sub: ratio(self.hits[i], self.n).into(),
                id: self.openings[i] as i32,
                mid: window(&self.times[i]).into(),
                end: if self.seen > 0 {
                    percent(self.lanes[i] as f64 / self.seen as f64)
                } else {
                    "—".into()
                }
                .into(),
                rate: (self.hits[i] * 100 / self.n.max(1)) as i32,
                on: leader(self.hits) == Some(i),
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
