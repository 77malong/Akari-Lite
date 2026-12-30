//! Build stable view models for the profile, match cards and analysis panel.
use crate::{
    Battle, Data, Row,
    analysis::*,
    facts::POSITIONS,
    live::stable,
    query::{Kit, Line},
    scouting::Scout,
    state::State,
    view::{Images, mark, model, tier},
};
use slint::{Model, ModelRc};
fn pair(k: &str, v: String) -> Row {
    Row {
        title: k.into(),
        sub: v.into(),
        ..Default::default()
    }
}
fn code(id: i64, title: String, on: bool) -> Row {
    Row {
        id: id as i32,
        title: title.into(),
        on,
        ..Default::default()
    }
}
fn count(n: i64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    format!("{},{:03}", n / 1000, n % 1000)
}
fn kit(s: &State, imgs: &Images, k: &Kit, old: ModelRc<Row>) -> ModelRc<Row> {
    let mut data = Vec::with_capacity(11);
    for (i, item) in k
        .items
        .iter()
        .chain(&k.spells)
        .chain(&k.runes)
        .chain(
            k.runepage
                .iter()
                .take(if s.study.review_cursor().1 == 5 { 8 } else { 0 }),
        )
        .enumerate()
    {
        let id = if *item == 0 {
            0
        } else {
            *item
                + if i < 7 {
                    100000
                } else if i < 9 {
                    200000
                } else {
                    400000
                }
        };
        let mut name = s
            .study
            .assets
            .get(&id)
            .map(|t| t.1.clone())
            .unwrap_or_default();
        if name.is_empty() && s.is_demo() {
            name = match *item {
                8128 => "黑暗收割",
                8143 => "猛然冲击",
                8137 => "第六感",
                8135 => "寻宝猎人",
                9111 => "凯旋",
                9104 => "传说·欢欣",
                8100 => "主宰",
                8000 => "精密",
                3006 => "狂战士胫甲",
                3020 => "法师之靴",
                3031 => "无尽之刃",
                3036 => "多米尼克领主的致意",
                3046 => "幻影之舞",
                3071 => "黑色切割者",
                3072 => "饮血剑",
                3089 => "灭世者的死亡之帽",
                3135 => "虚空之杖",
                3142 => "幽梦之灵",
                3157 => "中娅沙漏",
                3340 => "侦查守卫",
                3364 => "神谕透镜",
                4 => "闪现",
                11 => "惩戒",
                14 => "引燃",
                _ => "",
            }
            .into()
        }
        if name.is_empty() && id > 0 {
            name = format!(
                "{} {}",
                if i < 7 {
                    "物品"
                } else if i < 9 {
                    "技能"
                } else {
                    "符文"
                },
                item
            )
        }
        data.push(Row {
            id: *item as i32,
            title: name.into(),
            pic: imgs.get(s, id),
            ..Default::default()
        });
    }
    stable(old, data)
}
fn match_row(s: &State, imgs: &Images, g: &Game) -> Row {
    let kp = if g.full {
        Some(g.kp)
    } else {
        s.study.boards.get(&g.id).and_then(|rows| {
            let kills = rows
                .iter()
                .filter(|r| r.team == g.team)
                .map(|r| r.k)
                .sum::<i64>();
            (kills > 0).then(|| (g.kills + g.assists) as f64 / kills as f64)
        })
    };
    let ratio = if g.deaths == 0 {
        "完美".to_owned()
    } else {
        format!("{:.2}", (g.kills + g.assists) as f64 / g.deaths as f64)
    };
    let mut extra = String::new();
    if let Some(kp) = kp {
        extra = format!(" ({})", percent(kp))
    }
    let dmg =
        g.facts.shares.map(|p| percent(p[0])).unwrap_or_else(|| {
            format!("{:.0}/分", g.damage as f64 * 60. / g.seconds.max(1) as f64)
        });
    Row {
        key: g.id.to_string().into(),
        pic: imgs.get(s, g.hero),
        mark: mark(s, g.hero),
        id: g.hero as i32,
        title: s.champion(g.hero).into(),
        sub: if g.queue == 420 {
            "单双排位".into()
        } else {
            queue(g.queue).into()
        },
        mid: format!("{} / {} / {}", g.kills, g.deaths, g.assists).into(),
        offset: g.kills as i32,
        slot: g.deaths as i32,
        length: g.assists as i32,
        tier: g.kit.level as i32,
        role: g.facts.position,
        end: format!("{}  ·  {}", duration(g.seconds), g.played).into(),
        wr: if g.neutral {
            "重开"
        } else if g.win {
            "胜利"
        } else {
            "失败"
        }
        .into(),
        kda: format!("{ratio}{extra}").into(),
        hot: format!("{} 伤害", count(g.damage)).into(),
        score: dmg.into(),
        rank_name: format!("{} 金币", count(g.gold)).into(),
        rate: (g.cs_per_min * 10.).round() as i32,
        on: g.win,
        ok: g.neutral,
        side: g.id == s.study.expanded,
        ..Default::default()
    }
}
fn make_battle(s: &State, imgs: &Images, g: &Game, r: Row, prev: Battle) -> Battle {
    let mut group = vec![];
    let mut badges = vec![];
    let mut push = |id: i64, value: String| badges.push(code(id, value, false));
    if (2..=5).contains(&g.kit.multi) {
        push(
            0,
            ["双杀", "三杀", "四杀", "五杀"][g.kit.multi as usize - 2].into(),
        )
    }
    if let Some(k) = g.facts.solo
        && k >= 1.
    {
        push(1, format!("单杀×{k:.0}"))
    }
    if let Some(p) = s.study.boards.get(&g.id) {
        for (idx, m) in p.iter().take(10).enumerate() {
            let title = m
                .kit
                .name
                .split('#')
                .next()
                .filter(|n| !n.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| s.champion(m.hero));
            group.push(Row {
                title: title.into(),
                sub: m.kit.name.as_str().into(),
                key: m.who.as_str().into(),
                pic: imgs.get(s, m.hero),
                mark: mark(s, m.hero),
                on: m.who == s.focus,
                side: m.team == 200,
                id: idx as i32,
                ..Default::default()
            })
        }
        if p.len() > 1 {
            let ours = p.iter().filter(|v| v.team == g.team);
            if ours.clone().all(|m| m.damage <= g.damage) && g.damage > 0 {
                push(0, "伤害".into())
            }
            if ours.clone().all(|m| m.k + m.a <= g.kills + g.assists) && g.kills + g.assists > 0 {
                push(2, "参团".into())
            }
            if ours.clone().all(|m| m.gold <= g.gold) && g.gold > 0 {
                push(3, "经济".into())
            }
            if ours.clone().all(|m| m.kit.taken <= g.kit.taken) && g.kit.taken > 0 {
                push(4, "承伤".into())
            }
        }
    }
    if g.deaths == 0 && g.valid {
        push(2, "零阵亡".into())
    }
    badges.truncate(5);
    Battle {
        r,
        kit: kit(s, imgs, &g.kit, prev.kit),
        list: stable(prev.list, group),
        tags: stable(prev.tags, badges),
    }
}
pub fn live_detail(d: &Data<'_>, s: &State, imgs: &Images) {
    let Some(sheet) = s.study.modal.as_ref().filter(|_| s.page == 0) else {
        d.set_detail("".into());
        return;
    };
    let g = &sheet.game;
    let name = s
        .profiles
        .get(&sheet.owner)
        .map(|p| p.name.as_str())
        .unwrap_or_default();
    let mode = if g.queue > 0 {
        queue(g.queue)
    } else {
        String::new()
    };
    let time = if g.seconds > 0 {
        duration(g.seconds)
    } else {
        String::new()
    };
    let meta = [mode.as_str(), &g.played, time.as_str(), name]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("    ·    ");
    d.set_detail(
        if meta.is_empty() {
            format!("对局 {}", g.id)
        } else {
            meta
        }
        .into(),
    );
    detail(s, d, imgs, g, &sheet.owner);
}
fn detail(s: &State, d: &Data<'_>, imgs: &Images, g: &Game, owner: &str) {
    let q = &s.study;
    let (_, section, selected) = q.review_cursor();
    d.set_review_tab(section);
    let rows = q.boards.get(&g.id).map(Vec::as_slice).unwrap_or_default();
    let own = rows
        .iter()
        .find(|p| p.who == owner)
        .map_or(g.pid, |r| r.pid);
    let target = if selected > 0 { selected } else { own };
    d.set_selected_pid(target as i32);
    let bans = |team| {
        let Some(p) = rows.iter().find(|p| p.team == team && !p.bans.is_empty()) else {
            return String::new();
        };
        format!(
            "禁用   {}",
            p.bans
                .iter()
                .map(|id| s.champion(*id))
                .collect::<Vec<_>>()
                .join("  ·  ")
        )
    };
    d.set_blue_bans(bans(100).into());
    d.set_red_bans(bans(200).into());
    crate::review::populate(d, g, rows, q.reviews.get(&g.id), section, target);
    let old = d.get_members();
    let mut blue = 0;
    let mut members = vec![];
    for team in [100, 200] {
        let part = || rows.iter().filter(|p| p.team == team);
        let (mut k, mut deaths, mut a, mut gold) = (0, 0, 0, 0);
        for p in part() {
            k += p.k;
            deaths += p.d;
            a += p.a;
            gold += p.gold
        }
        let cap = rows.iter().map(|p| p.damage).max().unwrap_or(1).max(1);
        let cap2 = rows.iter().map(|p| p.kit.taken).max().unwrap_or(1).max(1);
        let heading = format!(
            "{}  {}队       {k} / {deaths} / {a}       {:.1}k 金币",
            if g.neutral {
                "重开"
            } else if part().any(|m| m.win) {
                "胜利"
            } else {
                "失败"
            },
            if team == 100 { "蓝" } else { "红" },
            gold as f64 / 1000.
        );
        if team == 100 {
            blue = part().count();
            d.set_blue_label(heading.into())
        } else {
            d.set_red_label(heading.into())
        }
        for p in part() {
            let last = old.row_data(members.len()).unwrap_or_default();
            let title = if p.kit.name.is_empty() {
                s.champion(p.hero)
            } else {
                p.kit.name.clone()
            };
            let row = Row {
                key: p.who.as_str().into(),
                champion: s.champion(p.hero).into(),
                title: title.into(),
                id: p.pid as i32,
                pic: imgs.get(s, p.hero),
                mark: mark(s, p.hero),
                on: p.who == owner,
                side: team == 200,
                sub: format!(
                    "{} / {} / {}  ({})",
                    p.k,
                    p.d,
                    p.a,
                    percent(if p.who == owner && g.full {
                        g.kp
                    } else {
                        (p.k + p.a) as f64 / k.max(1) as f64
                    })
                )
                .into(),
                kda: format!("{:.2} KDA", (p.k + p.a) as f64 / p.d.max(1) as f64).into(),
                hot: count(p.damage).into(),
                score: count(p.kit.taken).into(),
                mid: format!("{:.1}k", p.gold as f64 / 1000.).into(),
                end: format!("{} 补刀", p.cs).into(),
                tier: p.kit.level as i32,
                role: p.role,
                offset: (100 * p.damage / cap) as i32,
                length: (100 * p.kit.taken / cap2) as i32,
                slot: p.kit.wards as i32,
                wr: p
                    .vision
                    .map(|v| format!("{v:.0}"))
                    .unwrap_or_else(|| "—".to_owned())
                    .into(),
                rank_name: count(p.kit.healing).into(),
                ..Default::default()
            };
            members.push(Battle {
                r: row,
                kit: kit(s, imgs, &p.kit, last.kit),
                ..last
            });
        }
    }
    d.set_blue_count(blue as i32);
    model(old, members, |v| d.set_members(v));
    let has_runes = rows
        .iter()
        .any(|p| p.kit.runepage[2..].iter().any(|id| *id > 0));
    let has_builds = q
        .reviews
        .get(&g.id)
        .is_some_and(|r| !r.builds.is_empty() || !r.skills.is_empty());
    let mut tabs = vec![];
    for (id, label) in [
        (0, "总览"),
        (1, "详尽表格"),
        (5, "符文"),
        (2, "事件"),
        (3, "构建"),
        (4, "时间线"),
    ] {
        if (id == 3 && !has_builds) || (id == 5 && !has_runes) {
            continue;
        }
        tabs.push(code(id, label.into(), id == section as i64))
    }
    model(d.get_review_options(), tabs, |v| d.set_review_options(v));
    let mut events = vec![];
    let find = |pid| rows.iter().find(|p| p.pid == pid);
    let hero =
        |p: Option<&Line>| p.map_or_else(|| "兵线 / 防御塔".to_string(), |p| s.champion(p.hero));
    if let Some(review) = q.reviews.get(&g.id) {
        match section {
            2 => {
                for (idx, (time, k, v, what)) in review.events.iter().enumerate() {
                    let who = find(*k);
                    let (pos, damage) = review.logs.get(idx).cloned().unwrap_or_default();
                    events.push(Row {
                        slot: pos.map_or(0, |p| p.0 as i32),
                        length: pos.map_or(0, |p| p.1 as i32),
                        jg: pos.is_some() && rows.iter().any(|l| l.map == 11),
                        ok: pos.is_some() || !damage.is_empty(),
                        hot: damage.into(),
                        title: duration(*time).into(),
                        sub: hero(who).into(),
                        mid: what.as_str().into(),
                        end: if *v > 0 {
                            hero(find(*v))
                        } else {
                            String::new()
                        }
                        .into(),
                        pic: imgs.get(s, who.map_or(0, |p| p.hero)),
                        alt: imgs.get(s, find(*v).map_or(0, |p| p.hero)),
                        side: who.is_some_and(|p| p.team == 200),
                        on: *k == own || *v == own,
                        ..Default::default()
                    })
                }
            }
            3 => {
                for (ts, p, skill) in review.skills.iter().filter(|(_, p, _)| *p == target) {
                    events.push(Row {
                        slot: *ts as i32,
                        title: duration(*ts).into(),
                        sub: hero(find(*p)).into(),
                        pic: imgs.get(s, find(*p).map_or(0, |p| p.hero)),
                        mid: "技能升级".into(),
                        end: skill.as_str().into(),
                        on: true,
                        ..Default::default()
                    })
                }
                for (time, p, item, what) in review.builds.iter().filter(|(_, p, ..)| *p == target)
                {
                    let id = *item + 100000;
                    let name = s
                        .study
                        .assets
                        .get(&id)
                        .map(|v| v.1.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("物品 {item}"));
                    events.push(Row {
                        title: duration(*time).into(),
                        slot: *time as i32,
                        sub: hero(find(*p)).into(),
                        mid: what.as_str().into(),
                        end: name.into(),
                        pic: imgs.get(s, find(*p).map_or(0, |p| p.hero)),
                        alt: imgs.get(s, id),
                        ..Default::default()
                    })
                }
            }
            4 => {
                for &[t, b, r, bxp, rxp] in &review.chart {
                    events.push(Row {
                        title: duration(t).into(),
                        sub: format!("{}   /   {}", count(b), count(bxp)).into(),
                        mid: format!("{:+}", b - r).into(),
                        end: format!("{}   /   {}", count(r), count(rxp)).into(),
                        side: r > b,
                        rate: (100 * b / (b + r).max(1)) as i32,
                        ..Default::default()
                    })
                }
            }
            _ => {}
        }
    }
    if section == 3 {
        events.sort_by_key(|r| r.slot);
    }
    d.set_review_status(
        if rows.is_empty() {
            if q.boards.contains_key(&g.id) {
                "客户端未提供这场的参与者"
            } else {
                "正在读取单局详情…"
            }
        } else if (2..=4).contains(&section)
            && events.is_empty()
            && (section != 4 || d.get_chart_list() || d.get_curve().row_count() == 0)
        {
            if !q.reviews.contains_key(&g.id) {
                "正在读取时间线…"
            } else {
                "此局没有可用的时间线记录"
            }
        } else {
            ""
        }
        .into(),
    );
    model(d.get_events(), events, |v| d.set_events(v));
}

pub fn render(d: &Data<'_>, s: &State, imgs: &Images) {
    let q = &s.study;
    let tab = |key: &String| {
        s.profiles.get(key).map(|p| Row {
            key: key.as_str().into(),
            title: p.name.split('#').next().unwrap_or_default().into(),
            sub: p.name.as_str().into(),
            on: *key == s.focus,
            pic: imgs.get(s, p.icon + 300000),
            mark: p.name.chars().take(1).collect::<String>().into(),
            ..Default::default()
        })
    };
    model(d.get_tabs(), q.tabs.iter().filter_map(tab).collect(), |v| {
        d.set_tabs(v)
    });
    model(
        d.get_recent(),
        q.recent.iter().take(6).filter_map(tab).collect(),
        |v| d.set_recent(v),
    );
    d.set_profile_key(s.focus.as_str().into());
    let Some(p) = s.profiles.get(&s.focus) else {
        d.set_j_follows(false);
        d.set_outlook(ModelRc::default());
        d.set_profile("".into());
        d.set_history(ModelRc::default());
        d.set_matches(ModelRc::default());
        d.set_query_key("".into());
        return;
    };
    d.set_profile(p.name.as_str().into());
    let (name, tag) = p.name.split_once('#').unwrap_or((&p.name, ""));
    d.set_person(Row {
        title: name.into(),
        sub: if tag.is_empty() {
            String::new()
        } else {
            format!("#{tag}")
        }
        .into(),
        pic: imgs.get(s, p.icon + 300000),
        id: p.level as i32,
        mark: name.chars().take(1).collect::<String>().into(),
        ok: p.private,
        ..Default::default()
    });
    d.set_mine(s.focus == crate::tags::owner(s));
    d.set_profile_note(
        s.notes
            .get(crate::tags::owner(s))
            .and_then(|notes| notes.get(&s.focus))
            .cloned()
            .unwrap_or_default()
            .into(),
    );
    model(
        d.get_rank_list(),
        [&p.rank, &p.flex]
            .into_iter()
            .enumerate()
            .map(|(i, value)| {
                let (t, high) = &p.records[i];
                Row {
                    title: ["单双排位", "灵活排位"][i].into(),
                    tier: tier(value),
                    sub: if value.is_empty() {
                        "—"
                    } else {
                        value.as_str()
                    }
                    .into(),
                    mid: t.as_str().into(),
                    end: high.as_str().into(),
                    role: tier(high),
                    ..Default::default()
                }
            })
            .collect(),
        |v| d.set_rank_list(v),
    );
    let games = s.games(&p.games);
    let size = q.page_size();
    let pages = games.len().div_ceil(size).max(1);
    let start = size * q.page.min(pages - 1);
    let end = (start + size).min(games.len());
    d.set_view_mode(q.panel);
    d.set_map_side(q.side);
    d.set_period(q.period);
    d.set_current_page((start / size + 1) as i32);
    d.set_page_count(pages as i32);
    d.set_page_size(size as i32);
    d.set_query_key(
        format!(
            "{}:{}:{}/{}/{}/{}/{}/{}/{}/{}/{}",
            q.hours,
            q.peer,
            s.focus,
            p.stamp,
            s.filter,
            s.history_hero,
            s.history_lane,
            q.result,
            q.page,
            size,
            q.panel
        )
        .into(),
    );
    d.set_expanded_id(
        if q.expanded > 0 {
            q.expanded.to_string()
        } else {
            String::new()
        }
        .into(),
    );
    d.set_review_tab(q.section);
    d.set_expand_index(
        games[start..end]
            .iter()
            .position(|g| g.id == q.expanded)
            .unwrap_or(0) as i32,
    );
    d.set_filter(if s.filter == 0 {
        "全部模式".into()
    } else {
        queue(s.filter).into()
    });
    let hero = if s.history_hero == 0 {
        String::new()
    } else {
        s.champion(s.history_hero)
    };
    let lane = POSITIONS[s.history_lane as usize];
    d.set_select_hero(
        if hero.is_empty() {
            "全部英雄"
        } else {
            hero.as_str()
        }
        .into(),
    );
    d.set_select_lane(lane.into());
    d.set_hero_name(if s.history_lane > 0 {
        lane.into()
    } else {
        hero.into()
    });
    d.set_result(q.result);
    let filtered = s.filter > 0 || s.history_lane > 0 || s.history_hero > 0 || q.result > 0;
    d.set_filters(filtered || q.hours > 0 || !q.peer.is_empty());
    d.set_empty(
        if p.loading {
            "正在加载近期战绩…"
        } else if !p.error.is_empty() {
            p.error.as_str()
        } else if p.games.is_empty() {
            "暂无战绩"
        } else if games.is_empty() {
            "暂无符合条件的战绩"
        } else {
            ""
        }
        .into(),
    );
    let mut queues = p.games.iter().map(|g| g.queue).collect::<Vec<_>>();
    queues.push(0);
    queues.sort_unstable();
    queues.dedup();
    model(
        d.get_modes(),
        queues
            .into_iter()
            .map(|id| {
                code(
                    id,
                    if id == 0 {
                        "全部模式".into()
                    } else {
                        queue(id)
                    },
                    s.filter == id,
                )
            })
            .collect(),
        |v| d.set_modes(v),
    );
    let champions = |jungle: bool| {
        let current = if jungle {
            s.jungle_hero
        } else {
            s.history_hero
        };
        let mut rows = vec![code(0, "全部英雄".into(), current == 0)];
        let mut heroes = std::collections::BTreeMap::new();
        for g in p
            .games
            .iter()
            .chain(p.depth.older.iter().filter(|_| jungle))
        {
            if !jungle || g.jungler {
                *heroes.entry(g.hero).or_insert(0) += 1
            }
        }
        let mut heroes = heroes.into_iter().collect::<Vec<_>>();
        heroes.sort_by_key(|row| std::cmp::Reverse(row.1));
        for (id, n) in heroes {
            rows.push(Row {
                pic: imgs.get(s, id),
                mark: mark(s, id),
                sub: format!("{n} 场").into(),
                ..code(id, s.champion(id), current == id)
            })
        }
        rows
    };
    model(d.get_champions(), champions(false), |v| d.set_champions(v));
    model(d.get_j_heroes(), champions(true), |v| d.set_j_heroes(v));
    let a = summary(games.iter().copied());
    let n = a.n.max(1) as f64;
    let share = |i: usize| {
        let values = games
            .iter()
            .filter(|g| g.valid)
            .filter_map(|g| g.facts.shares.map(|v| v[i]))
            .collect::<Vec<_>>();
        if values.len() != a.n || values.is_empty() {
            "—".into()
        } else {
            percent(values.iter().sum::<f64>() / n)
        }
    };
    let wins = games.iter().filter(|g| g.valid && g.win).count();
    let sides = |team| {
        let total = games
            .iter()
            .filter(|g| g.valid && g.team == team)
            .collect::<Vec<_>>();
        let w = total.iter().filter(|g| g.win).count();
        if total.is_empty() {
            "—".into()
        } else {
            format!(
                "{w} 胜 {} 负    {}",
                total.len() - w,
                percent(w as f64 / total.len() as f64)
            )
        }
    };
    let metrics = vec![
        pair(
            "Akari Score",
            if a.full {
                format!("{:.2}", a.score)
            } else {
                "—".into()
            },
        ),
        pair("平均 KDA", format!("{:.2}", a.kda)),
        pair("参团率", if a.full { percent(a.kp) } else { "—".into() }),
        pair("伤害比", share(0)),
        pair("承伤比", share(1)),
        pair("经济比", share(2)),
        pair(
            "补刀 / 分",
            format!(
                "{:.1}",
                games
                    .iter()
                    .filter(|g| g.valid)
                    .map(|g| g.cs_per_min)
                    .sum::<f64>()
                    / n
            ),
        ),
        pair(
            "胜负",
            format!("{wins} 胜 {} 负    {}", a.n - wins, percent(a.wr)),
        ),
        pair("蓝色方", sides(100)),
        pair("红色方", sides(200)),
    ];
    model(
        d.get_metrics(),
        if a.n > 0 { metrics } else { vec![] },
        |v| d.set_metrics(v),
    );
    model(
        d.get_mains(),
        a.popular
            .iter()
            .take(8)
            .map(|&(id, k, w)| Row {
                pic: imgs.get(s, id),
                mark: mark(s, id),
                sub: format!("{k} 场").into(),
                end: percent(w as f64 / k as f64).into(),
                ..code(id, s.champion(id), s.history_hero == id)
            })
            .collect(),
        |v| d.set_mains(v),
    );
    let top = p
        .mastery
        .iter()
        .flatten()
        .map(|&(id, level, points)| Row {
            pic: imgs.get(s, id),
            mark: mark(s, id),
            sub: format!("{} 级", level).into(),
            end: count(points).into(),
            ..code(id, s.champion(id), s.history_hero == id)
        })
        .collect();
    model(d.get_mastery(), top, |v| d.set_mastery(v));
    let mut around = Vec::new();
    for opponent in [false, true] {
        let mut people = std::collections::HashMap::<String, (String, i64, i32, i32, usize)>::new();
        for (i, g) in games[start..end].iter().enumerate() {
            let Some(rows) = q.boards.get(&g.id) else {
                continue;
            };
            for row in rows {
                if row.who == s.focus
                    || row.kit.name.is_empty()
                    || row.who.is_empty()
                    || (row.team != g.team) != opponent
                {
                    continue;
                }
                let data = people
                    .entry(row.who.clone())
                    .or_insert_with(|| (row.kit.name.clone(), row.hero, 0, 0, i));
                data.2 += 1;
                data.3 += i32::from(g.win);
            }
        }
        let mut list = people.into_iter().collect::<Vec<_>>();
        list.sort_by(|a, b| {
            b.1.2
                .cmp(&a.1.2)
                .then(a.1.4.cmp(&b.1.4))
                .then(a.0.cmp(&b.0))
        });
        for (key, (name, hero, total, wins, _)) in list.into_iter().take(5) {
            around.push(Row {
                key: key.into(),
                title: name.into(),
                pic: imgs.get(s, hero),
                mark: mark(s, hero),
                sub: format!("{total} 场").into(),
                end: format!("{wins} 胜 {} 负", total - wins).into(),
                side: opponent,
                ..Default::default()
            });
        }
    }
    model(d.get_neighbors(), around, |v| d.set_neighbors(v));
    let history: Vec<_> = games.iter().map(|g| match_row(s, imgs, g)).collect();
    let old = d.get_matches();
    let matches = (start..end)
        .map(|i| {
            make_battle(
                s,
                imgs,
                games[i],
                history[i].clone(),
                old.row_data(i - start).unwrap_or_default(),
            )
        })
        .collect();
    model(old, matches, |v| d.set_matches(v));
    model(d.get_history(), history, |v| d.set_history(v));
    if let Some(g) = games.iter().find(|g| g.id == q.expanded) {
        detail(s, d, imgs, g, &s.focus)
    }
    let selection = || {
        p.scouting().filter(|g| {
            (s.jungle_hero == 0 || g.hero == s.jungle_hero)
                && (q.side == 0 || g.team == q.side as i64 * 100)
        })
    };
    let j = Jungle::aggregate(selection());
    let current = s.people.iter().find(|v| v.id == s.focus);
    let hero = if s.jungle_hero > 0 {
        s.jungle_hero
    } else {
        current.map_or(0, |v| v.hero)
    };
    let side = if q.side > 0 {
        q.side as i64 * 100
    } else {
        crate::gameplay::team_for(&s.snap, &s.focus)
    };
    let scout = Scout::context(selection(), q.period, hero, side);
    let (call, hint) = scout.short();
    d.set_j_summary(call.into());
    d.set_j_call(hint.into());
    d.set_j_hero(if s.jungle_hero > 0 {
        s.champion(s.jungle_hero).into()
    } else {
        "全部英雄".into()
    });
    let scanned = p.depth.scanned.max(p.games.len());
    let failures = p.failures + p.depth.failures;
    let mut status = format!("已查 {scanned} 场  ·  有效 {} 场", scout.n);
    if hero > 0 {
        status.push_str(&format!("  ·  同英雄 {} 场", scout.same_hero))
    }
    if p.depth.unavailable {
        status.push_str("  ·  扩展中断")
    } else if failures > 0 {
        status.push_str(&format!("  ·  缺失 {failures}"))
    }
    d.set_j_status(status.into());
    d.set_j_news(
        if scout.n == 0 {
            if p.fetching {
                "正在读取打野时间线…"
            } else if p.eligible() == 0 {
                "已读取的战绩中没有可分析的峡谷打野对局"
            } else {
                "当前条件下没有可用时间线"
            }
        } else {
            "历史倾向，未显示实时位置"
        }
        .into(),
    );
    d.set_first_camp(j.camps(0).into());
    d.set_second_camp(j.camps(1).into());
    let n = j.n.max(1) as f64;
    d.set_j_objects(
        format!(
            "场均小龙 {:.1}    巢虫 {:.1}    先锋 {:.1}    大龙 {:.1}",
            j.obj[0] as f64 / n,
            j.obj[1] as f64 / n,
            j.obj[2] as f64 / n,
            j.obj[3] as f64 / n
        )
        .into(),
    );
    d.set_j_early(if j.n > 0 {
        j.tendency().into()
    } else {
        "暂无有效样本".into()
    });
    let extend = !p.private
        && p.games.len() == 50
        && (p.depth.focus != Some(s.depth_hero(&s.focus))
            || p.depth.unavailable
            || p.depth.failures > 0);
    let incomplete = p.details() < p.eligible();
    d.set_deep_label(
        if p.loading || p.fetching {
            "分析中…"
        } else if extend {
            if p.depth.unavailable || p.depth.failures > 0 {
                "重试扩展"
            } else {
                "深入分析"
            }
        } else if p.eligible() == 0 {
            "无打野局"
        } else if p.details() == p.eligible() {
            "已补齐"
        } else {
            "补查时间线"
        }
        .into(),
    );
    d.set_can_deep(!p.loading && !p.fetching && (extend || incomplete) && !s.is_demo());
    model(
        d.get_points(),
        crate::scouting::period_map(selection(), q.period),
        |v| d.set_points(v),
    );
    model(d.get_tips(), scout.tips(&j), |v| d.set_tips(v));
    d.set_j_follows(current.is_some_and(|v| {
        crate::gameplay::active_jungler(&s.snap, v)
            && (s.jungle_hero == 0 || s.jungle_hero == v.hero)
            && (q.side == 0 || side == crate::gameplay::team_for(&s.snap, &s.focus))
    }));
    model(d.get_outlook(), scout.plan.bands(), |v| d.set_outlook(v));
    model(d.get_lanes(), scout.by_lane(), |v| d.set_lanes(v));
}
