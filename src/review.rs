//! Presentation for history cards and the live match modal. Never fill missing measurements with demo values.
use crate::{
    Battle, Data, Row,
    analysis::Game,
    live::stable,
    query::{Line, Review},
    view::model,
};
use slint::Model;
pub const STATS: [&str; 22] = [
    "击杀",
    "死亡",
    "助攻",
    "英雄伤害",
    "承受伤害",
    "经济",
    "治疗",
    "补刀",
    "视野得分",
    "插眼",
    "等级",
    "最高多杀",
    "参团率",
    "物理伤害",
    "魔法伤害",
    "真实伤害",
    "对目标伤害",
    "对塔伤害",
    "排眼",
    "控制守卫",
    "野怪补刀",
    "控制时长（秒）",
];
fn metric(line: &Line, i: usize, team: i64) -> Option<i64> {
    let l = line;
    Some(match i {
        0 => l.k,
        1 => l.d,
        2 => l.a,
        3 => l.damage,
        4 => l.kit.taken,
        5 => l.gold,
        6 => l.kit.healing,
        7 => l.cs,
        8 => l.vision?.round() as i64,
        9 => l.kit.wards,
        10 => l.kit.level,
        11 => l.kit.multi,
        12 if team > 0 => 100 * (l.k + l.a) / team,
        13..=21 => l.extras[i - 13]?,
        _ => return None,
    })
}
pub fn series(review: &Review, lines: &[Line], id: i64, index: usize) -> Vec<(i64, i64)> {
    if index >= 5 {
        return vec![];
    }
    if id > 0 {
        return review
            .samples
            .iter()
            .filter(|(_, pid, _)| *pid == id)
            .filter_map(|(t, _, v)| Some((*t, v[index]?)))
            .collect();
    }
    let mut groups = std::collections::BTreeMap::<i64, (i64, usize)>::new();
    for &(t, pid, values) in &review.samples {
        if let Some(n) = values[index]
            && let Some(p) = lines.iter().find(|l| l.pid == pid)
        {
            let e = groups.entry(t).or_default();
            e.0 += if p.team == 100 { n } else { -n };
            e.1 += 1;
        }
    }
    groups
        .into_iter()
        .filter_map(|(t, (v, count))| {
            (count == lines.len()
                && lines.iter().any(|l| l.team == 100)
                && lines.iter().any(|l| l.team == 200))
            .then_some((t, v))
        })
        .collect()
}
pub fn populate(
    d: &Data<'_>,
    game: &Game,
    lines: &[Line],
    review: Option<&Review>,
    tab: i32,
    target: i64,
) {
    if d.get_chart_game() != game.id.to_string().as_str() {
        d.set_chart_game(game.id.to_string().into());
        d.set_chart_metric(0);
        d.set_chart_individual(false);
        d.set_stat_filter("".into());
        d.set_chart_list(false)
    }
    let objectives = |team| {
        lines
            .iter()
            .find(|l| l.team == team)
            .map(|l| l.objectives.clone())
            .unwrap_or_default()
    };
    d.set_blue_goals(objectives(100).into());
    d.set_red_goals(objectives(200).into());
    if tab == 1 {
        let filter = d.get_stat_filter();
        let filter = filter.trim();
        let mut grid = vec![];
        let prev = d.get_grid();
        let version = lines.first().map(|p| p.version.as_str()).unwrap_or("");
        d.set_stats_caption(format!("对局 {}     {}", game.id, version).into());
        for (i, name) in STATS.iter().enumerate().filter(|(_, k)| k.contains(filter)) {
            let vs = lines
                .iter()
                .map(|p| {
                    metric(
                        p,
                        i,
                        lines.iter().filter(|r| r.team == p.team).map(|r| r.k).sum(),
                    )
                })
                .collect::<Vec<_>>();
            let Some(cap) = vs.iter().flatten().max().copied() else {
                continue;
            };
            let cells = vs
                .iter()
                .map(|v| Row {
                    title: v
                        .map(|n| {
                            if i == 12 {
                                format!("{n}%")
                            } else {
                                n.to_string()
                            }
                        })
                        .unwrap_or_else(|| "—".into())
                        .into(),
                    rate: (v.unwrap_or_default() * 100 / cap.max(1)).clamp(0, 100) as i32,
                    on: *v == Some(cap) && cap > 0,
                    ..Default::default()
                })
                .collect();
            let last = prev.row_data(grid.len()).unwrap_or_default();
            grid.push(Battle {
                r: Row {
                    title: (*name).into(),
                    ..Default::default()
                },
                list: stable(last.list, cells),
                ..last
            });
        }
        model(prev, grid, |v| d.set_grid(v))
    }
    if tab != 4 {
        return;
    }
    let id = if d.get_chart_individual() { target } else { 0 };
    let data = review
        .map(|r| series(r, lines, id, d.get_chart_metric() as usize))
        .unwrap_or_default();
    let min = data.iter().map(|x| x.1).min().unwrap_or_default().min(0);
    let max = data
        .iter()
        .map(|x| x.1)
        .max()
        .unwrap_or(0)
        .max(if min == 0 { 1 } else { 0 });
    let end = data.last().map_or(1, |x| x.0.max(1));
    let y = |v: i64| ((max - v) * 162 / (max - min) + 4) as i32;
    d.set_chart_zero(y(0));
    d.set_chart_high(max.to_string().into());
    d.set_chart_low(min.to_string().into());
    let mut prev = None;
    let mut points = vec![];
    for (time, value) in data {
        let x = (time * 642 / end) as i32 + 3;
        let height = y(value);
        let (old_x, old_y) = prev.unwrap_or((x, height));
        points.push(Row {
            slot: x,
            length: height,
            offset: old_x,
            rate: old_y,
            title: format!("{}:{:02}", time / 60, time % 60).into(),
            sub: if id == 0 {
                format!("{value:+}")
            } else {
                value.to_string()
            }
            .into(),
            on: value >= 0,
            ..Default::default()
        });
        prev = Some((x, height));
    }
    model(d.get_curve(), points, |v| d.set_curve(v));
}
