//! Project live seats onto the compact two-team view. Keep histories stable across
//! clock ticks, rank responses and incremental timeline updates.
use crate::{
    Data, Dot, Player, Row,
    analysis::*,
    gameplay::*,
    profile::*,
    state::State,
    view::{Images, mark, model, tier},
};
use slint::{Model, ModelRc, VecModel};

fn seat_role(seat: &Seat) -> i32 {
    let known = crate::facts::position(&seat.lane);
    if known == 0 && seat.spells.contains(&11) {
        2
    } else {
        known
    }
}
fn short_rank(rank: &str) -> String {
    match rank {
        "暂无排位" => "未定级".into(),
        "" | "段位不可用" => "—".into(),
        _ => rank.replace(" · ", " ").replace(" LP", ""),
    }
}
pub(crate) fn stable<T: Clone + PartialEq + 'static>(old: ModelRc<T>, rows: Vec<T>) -> ModelRc<T> {
    if old.row_count() == rows.len() && old.iter().eq(rows.iter().cloned()) {
        old
    } else {
        ModelRc::new(VecModel::from(rows))
    }
}

fn history(s: &State, imgs: &Images, p: &Profile, card: &mut Player) {
    let games = p
        .games
        .iter()
        .take(50)
        .map(|g| Row {
            key: g.id.to_string().into(),
            id: g.hero as i32,
            pic: imgs.get(s, g.hero),
            mark: mark(s, g.hero),
            title: match g.queue {
                420 => "单双排位".into(),
                0 => "其他模式".into(),
                q => queue(q).into(),
            },
            sub: g.played.clone().into(),
            mid: format!("{} / {} / {}", g.kills, g.deaths, g.assists).into(),
            end: if g.neutral {
                "重开"
            } else if g.win {
                "胜"
            } else {
                "负"
            }
            .into(),
            hot: s.champion(g.hero).into(),
            on: g.win,
            side: g.neutral,
            ..Default::default()
        })
        .collect();
    let heroes = p
        .summary
        .popular
        .iter()
        .filter(|(id, _, _)| *id > 0)
        .take(9)
        .map(|&(id, n, w)| Row {
            id: id as i32,
            pic: imgs.get(s, id),
            mark: mark(s, id),
            title: format!(
                "{} · {n} 场 · {}",
                s.champion(id),
                percent(w as f64 / n as f64)
            )
            .into(),
            on: w * 2 >= n,
            ..Default::default()
        })
        .collect();
    card.games = stable(card.games.clone(), games);
    card.heroes = stable(card.heroes.clone(), heroes);
}

fn jungle(card: &mut Player, p: &Profile, seat: &Seat, my_role: i32, s: &State) {
    let enemy = seat.enemy;
    let j = p.jungle(0);
    if j.n == 0 {
        return;
    }
    card.info.jg = true;
    let side = team_for(&s.snap, &card.info.key);
    let hero = card.info.id as i64;
    let scout = crate::scouting::Scout::context(p.scouting(), 0, hero, side);
    let (lead, hint) = scout.short();
    if active_jungler(&s.snap,seat) {
        card.bands = stable(card.bands.clone(),scout.plan.bands());
    }
    card.scout_tip = scout.brief(&j, enemy, my_role).into();
    let mut scopes = vec![];
    let mut heroes = vec![0];
    if hero > 0 && p.scouting().any(|g| g.hero == hero && g.analysis.is_some()) {
        heroes.push(hero)
    }
    for g in p.scouting() {
        if g.analysis.is_some() && !heroes.contains(&g.hero) {
            heroes.push(g.hero)
        }
    }
    for id in heroes {
        let a = p.jungle(id);
        if a.n == 0 {
            continue;
        }
        let stat = crate::scouting::Scout::context(
            p.scouting().filter(|g| id == 0 || g.hero == id),
            0,
            if id == 0 { hero } else { id },
            side,
        );
        let counts = |i: usize| {
            [i, i + 2]
                .iter()
                .map(|&k| a.camp[k].iter().sum::<i64>())
                .sum::<i64>()
        };
        scopes.push(Row {
            id: id as i32,
            title: if id == 0 {
                "综合倾向".into()
            } else {
                s.champion(id).into()
            },
            sub: stat.brief(&a, enemy, my_role).into(),
            mid: format!("蓝方  {} 场     {}", counts(0), a.camps(0)).into(),
            end: format!("红方  {} 场     {}", counts(1), a.camps(1)).into(),
            ..Default::default()
        })
    }
    card.scout_tabs = stable(card.scout_tabs.clone(), scopes);
    card.map_title = lead.into();
    card.zones = hint.into();
    let mut cells = [0; 49];
    for &(x, y, _) in &j.points {
        let bin = |t: i64| (t.clamp(0, 14999) * 7 / 15000) as usize;
        cells[bin(x) + bin(y) * 7] += 1;
    }
    let mut indexes: Vec<_> = (0..49).filter(|&i| cells[i] > 0).collect();
    indexes.sort_by_key(|&i| std::cmp::Reverse(cells[i]));
    let dots = indexes
        .into_iter()
        .take(15)
        .enumerate()
        .map(|(rank, i)| Dot {
            u: ((i % 7) as f32 + 0.5) / 7.,
            v: 1. - ((i / 7) as f32 + 0.5) / 7.,
            kill: rank < 4,
        })
        .collect();
    card.heat = stable(card.heat.clone(), dots);
}

pub(crate) fn team_header(s: &State, enemy: bool) -> Row {
    let side = |team: &str| {
        arr(&s.snap[team]).iter().any(|v| {
            s.people
                .iter()
                .any(|p| p.enemy == enemy && identity(v) == p.id)
        })
    };
    let (name, red) = if s.is_demo() {
        if enemy {
            ("红队", true)
        } else {
            ("蓝队", false)
        }
    } else if side("teamOne") {
        ("蓝队", false)
    } else if side("teamTwo") {
        ("红队", true)
    } else if enemy {
        ("对方", true)
    } else {
        ("我方", false)
    };
    let seats: Vec<_> = s
        .people
        .iter()
        .filter(|m| m.enemy == enemy)
        .cloned()
        .collect();
    let a = summary(
        seats
            .iter()
            .filter_map(|m| s.profiles.get(&m.id))
            .flat_map(|p| p.games.iter()),
    );
    let groups = parties(&seats, &s.profiles);
    let mut header = Row {
        title: name.into(),
        side: red,
        sub: groups.join("    ").into(),
        end: format!("{} 胜 / {} 场", (a.wr * a.n as f64).round() as usize, a.n).into(),
        ..Default::default()
    };
    if a.n > 0 {
        header.rate = (a.wr * 100.).round() as i32;
        header.wr = percent(a.wr).into();
        header.kda = format!("{:.2}", a.kda).into();
    }
    header
}

pub fn render(d: &Data<'_>, s: &State, imgs: &Images) {
    let groups = crate::tags::groups(s);
    let mut seats: Vec<_> = s.people.iter().collect();
    seats.sort_by_key(|seat| {
        let pos = seat_role(seat);
        let key = match s.live_sort {
            1..=3 => s
                .profiles
                .get(&seat.id)
                .filter(|p| p.summary.n > 0)
                .map_or(i32::MAX, |p| {
                    let a = &p.summary;
                    let v = match s.live_sort {
                        1 => a.wr,
                        2 => a.kda,
                        _ => a.score,
                    };
                    -(v * 10000.).round() as i32
                }),
            4 => 0,
            5 => groups
                .iter()
                .position(|g| g.members.contains(&seat.id))
                .map_or(i32::MAX, |n| n as i32),
            _ => {
                if pos == 0 {
                    6
                } else {
                    pos
                }
            }
        };
        (seat.enemy, key)
    });
    let allies = seats.iter().filter(|p| !p.enemy).count();
    d.set_allies(allies as i32);
    d.set_sort_order(s.live_sort);
    let bounds = crate::tags::iqr(s);

    model(
        d.get_blue_groups(),
        groups
            .iter()
            .filter(|g| !g.enemy)
            .map(|g| g.header.clone())
            .collect(),
        |v| d.set_blue_groups(v),
    );
    model(
        d.get_red_groups(),
        groups
            .iter()
            .filter(|g| g.enemy)
            .map(|g| g.header.clone())
            .collect(),
        |v| d.set_red_groups(v),
    );
    let old = d.get_cards();
    let mut done = 0;
    let mut cards = Vec::with_capacity(seats.len());
    for (i, m) in seats.iter().enumerate() {
        let profile = s.profiles.get(&m.id);
        let full = profile.map_or(m.name.as_str(), |p| p.name.as_str());
        let (name, tag) = full.rsplit_once('#').unwrap_or((full, ""));
        let rank = profile.map_or("", |p| p.rank.as_str());
        let mut card = Player {
            info: Row {
                key: m.id.clone().into(),
                slot: i as i32,
                role: seat_role(m),
                title: name.into(),
                pic: imgs.get(s, m.hero),
                mark: mark(s, m.hero),
                id: m.hero as i32,
                mid: "查询中…".into(),
                hot: s.champion(m.hero).into(),
                tier: tier(rank),
                rank_name: short_rank(rank).into(),
                side: m.enemy,
                on: s.selected.contains(&m.id),
                ..Default::default()
            },
            ..Default::default()
        };
        if !tag.is_empty() {
            card.tag = format!("#{tag}").into()
        }
        if let Some(p) = profile {
            card.flex = short_rank(&p.flex).into();
            card.flex_tier = tier(&p.flex);
            if p.level > 0 {
                card.level = p.level.to_string().into()
            }
            if !p.loading {
                done += 1;
                card.info.ok = !p.error.is_empty();
                card.info.mid = if card.info.ok {
                    "查询失败 · 点击重试"
                } else {
                    "暂无近期对局"
                }
                .into();
                let show_jungle =
                    s.prefs.all_jungle || card.info.role == 2 || m.spells.contains(&11);
                let my_role = s
                    .people
                    .iter()
                    .find(|p| p.id == crate::tags::owner(s))
                    .map_or(0, seat_role);
                card.revision = format!(
                    "{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{:?}/{}/{}/{}/{}",
                    s.api.key,
                    p.stamp,
                    p.games
                        .iter()
                        .filter(|g| s.icons.contains_key(&g.hero))
                        .count(),
                    s.champs.len(),
                    p.games.len(),
                    p.details(),
                    m.hero,
                    team_for(&s.snap, &m.id),
                    my_role,
                    m.enemy,
                    show_jungle,
                    p.depth.focus,
                    p.depth.scanned,
                    p.depth.older.len(),
                    active_jungler(&s.snap,m),
                    s.api.round
                )
                .into();
                let prev = old.row_data(i).filter(|c| c.info.key == card.info.key);
                let cached = prev.as_ref().is_some_and(|c| c.revision == card.revision);
                if let Some(c) = prev {
                    card.games = c.games;
                    card.heroes = c.heroes;
                    card.badges = c.badges;
                    if cached && show_jungle {
                        card.info.jg = c.info.jg;
                        card.heat = c.heat;
                        card.scout_tabs = c.scout_tabs;
                        card.scout_tip = c.scout_tip;
                        card.map_title = c.map_title;
                        card.zones = c.zones;
                        card.bands = c.bands;
                    }
                    card.scores = c.scores;
                    card.lanes = c.lanes;
                    card.met = c.met;
                }
                if !cached {
                    history(s, imgs, p, &mut card)
                }
                if show_jungle && !cached {
                    jungle(&mut card, p, m, my_role, s)
                }
            }
            crate::tags::fill(&mut card, s, p, imgs, &groups, bounds);
        }
        cards.push(card);
    }
    model(
        d.get_teams(),
        vec![team_header(s, false), team_header(s, true)],
        |v| d.set_teams(v),
    );
    model(
        d.get_players(),
        cards.iter().map(|p| p.info.clone()).collect(),
        |v| d.set_players(v),
    );
    if let Some(items) = old
        .as_any()
        .downcast_ref::<VecModel<Player>>()
        .filter(|v| v.row_count() == cards.len())
    {
        for (index, card) in cards.into_iter().enumerate() {
            if items.row_data(index).as_ref() != Some(&card) {
                items.set_row_data(index, card)
            }
        }
    } else {
        d.set_cards(ModelRc::new(VecModel::from(cards)))
    }
    let hidden = ["myTeam", "theirTeam"]
        .iter()
        .flat_map(|k| arr(&s.snap["draft"][*k]))
        .filter(|p| p["nameVisibilityType"] == "HIDDEN")
        .count();
    let hint = if hidden > 0 {
        format!(" · {hidden} 个未公开席位")
    } else {
        String::new()
    };
    d.set_progress(format!("已查询 {done} / {} 人{hint}", seats.len()).into());
}
