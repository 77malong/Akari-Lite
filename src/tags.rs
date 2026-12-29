//! Mirror V6's player-card-tags/tags/index.ts order, including independent switches.
use crate::{
    Chip, Player, Row,
    analysis::*,
    facts::{Metrics, POSITIONS},
    gameplay::{Seat, identity},
    profile::Profile,
    state::State,
    view::{Images, mark},
};
use slint::{Color, ModelRc};
use std::collections::BTreeMap;

pub const LABELS: [&str; 21] = [
    "自己",
    "已标记",
    "预组队小队",
    "极高胜率",
    "遇到过 / 上局队友或对手",
    "生涯隐藏",
    "连胜",
    "连败",
    "优异 / 通天代",
    "闪现异位",
    "难抓 / 好抓 / 非常好抓",
    "场均单杀",
    "伤害占比",
    "承伤占比",
    "经济占比",
    "每分钟补兵",
    "伤害转化率",
    "问号次数",
    "视野分",
    "K 头 / 打工",
    "Akari 评分",
];
pub const ALL: u32 = (1 << 21) - 1;
pub const DEFAULT: u32 = ((1 << 12) - 1) | (1 << 19);
const COLORS: [u32; 21] = [
    0x37246c, 0x49914d, 0x48e5db, 0x7e2c85, 0x5cacea, 0x870808, 0x18571c, 0x893b3b, 0xb81b86,
    0x3a1bb8, 0x24606d, 0x9019a8, 0x692723, 0x135225, 0xa73d2a, 0x5a4a1f, 0x8f411e, 0xe7da30,
    0x2451a6, 0x04614b, 0xb81b86,
];
const PARTY: [u32; 12] = [
    0x48e5db, 0x628aff, 0xd4de17, 0x2eda3e, 0xff9f1c, 0xda4e2e, 0xbc2ebc, 0xfa4e80, 0x0b3d91,
    0x7f0000, 0x8b4513, 0x555555,
];
fn color(rgb: u32) -> Color {
    Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
pub fn options(s: &State) -> Vec<Row> {
    LABELS
        .iter()
        .enumerate()
        .map(|(i, t)| Row {
            id: i as i32,
            title: (*t).into(),
            on: s.prefs.card_tags & (1 << i) != 0,
            ..Default::default()
        })
        .collect()
}
pub type Notes = BTreeMap<String, BTreeMap<String, String>>;
pub fn load_notes() -> Notes {
    std::fs::read(crate::state::prefs_path().with_file_name("akari-native.marks.json"))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}
pub fn owner(s: &State) -> &str {
    if s.is_demo() { "sample0" } else { &s.api.owner }
}
impl State {
    pub fn set_card_tags(&mut self, mask: u32) {
        let extra = mask & !self.prefs.card_tags;
        self.prefs.card_tags = mask;
        if extra & ((1 << 10) | (15 << 12) | (1 << 19)) != 0 && self.connected() {
            for m in self.people.clone() {
                self.deepen(&m.id, 20)
            }
        }
    }
    pub fn remember_encounters(&mut self) {
        let Some(me) = self.profiles.get(owner(self)) else {
            return;
        };
        if self.met.len() > 200 {
            self.met
                .retain(|id, _| self.people.iter().any(|p| p.id == *id));
        }
        for other in &self.people {
            if other.id == owner(self) {
                continue;
            }
            let Some(p) = self.profiles.get(&other.id) else {
                continue;
            };
            for theirs in &p.games {
                let Some(ours) = me.games.iter().find(|g| g.id == theirs.id) else {
                    continue;
                };
                let stored = self.met.entry(other.id.clone()).or_default();
                if stored.iter().any(|(g, _)| g.id == ours.id) {
                    continue;
                }
                let slim = |g: &Game| Game {
                    id: g.id,
                    queue: g.queue,
                    seconds: g.seconds,
                    played: g.played.clone(),
                    hero: g.hero,
                    team: g.team,
                    win: g.win,
                    neutral: g.neutral,
                    kills: g.kills,
                    deaths: g.deaths,
                    assists: g.assists,
                    facts: crate::facts::Facts {
                        created: g.facts.created,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                stored.push((slim(ours), slim(theirs)));
                stored.sort_by_key(|(g, _)| std::cmp::Reverse(g.facts.created));
                stored.truncate(40);
            }
        }
    }

    pub fn mark_seat(&mut self, id: &str, value: &str) {
        let key = owner(self).to_owned();
        if key.is_empty()
            || key == id
            || !(self.people.iter().any(|m| m.id == id)
                || (self.focus == id && self.profiles.contains_key(id)))
        {
            return;
        }
        let mut notes = self.notes.clone();
        let row = notes.entry(key).or_default();
        let clean: String = value.trim().chars().take(160).collect();
        if clean.is_empty() {
            row.remove(id);
        } else {
            row.insert(id.to_owned(), clean);
        }
        if !self.is_demo() {
            let path = crate::state::prefs_path().with_file_name("akari-native.marks.json");
            let temp = path.with_extension("json.tmp");
            if std::fs::write(&temp, serde_json::to_vec_pretty(&notes).unwrap())
                .and_then(|_| std::fs::rename(&temp, &path))
                .is_err()
            {
                self.tip("标记未保存，请检查程序目录是否可写");
                return;
            }
        }
        self.notes = notes;
        self.tip(if self.is_demo() {
            "已更新演示标记，仅本次有效"
        } else if value.trim().is_empty() {
            "已删除标记"
        } else {
            "标记已保存到程序目录"
        })
    }
}
fn co_party(s: &State, seat: &Seat) -> String {
    ["members", "teamOne", "teamTwo", "myTeam", "theirTeam"]
        .iter()
        .flat_map(|&key| {
            arr(if key == "myTeam" || key == "theirTeam" {
                &s.snap["draft"][key]
            } else {
                &s.snap[key]
            })
        })
        .find(|p| identity(p) == seat.id)
        .map(|p| text(&p["partyId"]))
        .unwrap_or_default()
        .into()
}
pub struct Group {
    pub members: Vec<String>,
    pub header: Chip,
    pub enemy: bool,
}
pub fn groups(s: &State) -> Vec<Group> {
    let seats = &s.people;
    let mut ids: Vec<_> = (0..seats.len()).collect();
    let party: Vec<_> = seats.iter().map(|seat| co_party(s, seat)).collect();
    for (i, a) in seats.iter().enumerate() {
        for (j, b) in seats.iter().enumerate().skip(i + 1) {
            if a.enemy != b.enemy {
                continue;
            }
            let linked = (!party[i].is_empty() && party[i] != "0" && party[i] == party[j])
                || s.profiles
                    .get(&a.id)
                    .zip(s.profiles.get(&b.id))
                    .is_some_and(|(x, y)| {
                        x.games
                            .iter()
                            .filter(|g| {
                                g.team > 0
                                    && y.games.iter().any(|h| g.id == h.id && g.team == h.team)
                            })
                            .take(5)
                            .count()
                            >= 5
                    });
            if linked && ids[i] != ids[j] {
                let (old, new) = (ids[j], ids[i]);
                for id in &mut ids {
                    if *id == old {
                        *id = new
                    }
                }
            }
        }
    }
    let mut result = vec![];
    for i in 0..seats.len() {
        let members: Vec<_> = seats
            .iter()
            .enumerate()
            .filter(|(j, _)| ids[*j] == i)
            .map(|(_, m)| m.id.clone())
            .collect();
        if members.len() < 2 {
            continue;
        }
        let index = result.len();
        let size = members.len();
        let mut high = false;
        let mut streak = 0;
        let mut loss = true;
        let mut names = vec![];
        for id in &members {
            let Some(p) = s.profiles.get(id) else {
                loss = false;
                continue;
            };
            let a = &p.summary;
            if !high && a.n >= 13 && a.wr >= 0.90 {
                high = true
            } else {
                streak += p
                    .games
                    .iter()
                    .filter(|g| g.valid)
                    .take_while(|g| g.win)
                    .count()
            }
            loss &= a.n >= 2 && a.wr <= 0.25;
            names.push(p.name.clone())
        }
        let flag = if high && streak >= 4 * (size - 1) {
            "胜率队"
        } else if loss {
            "败率队"
        } else {
            ""
        };
        let header = Chip {
            kind: 2,
            title: format!("{size} 黑").into(),
            extra: flag.into(),
            tone: color(PARTY[index % 12]),
            dark: matches!(index, 0..=4 | 7),
            tip: format!(
                "小队 {} · 根据组队信息或近期同队记录判断\n{}",
                (b'A' + index as u8) as char,
                names.join("\n")
            )
            .into(),
            ..Default::default()
        };
        result.push(Group {
            members,
            header,
            enemy: seats[i].enemy,
        })
    }
    result
}
fn decimal(v: f64) -> String {
    let t = format!("{v:.1}");
    t.strip_suffix(".0").unwrap_or(&t).to_owned()
}
fn width(t: &str) -> i32 {
    // Microsoft YaHei UI, 11 logical pixels, 4 px on each edge.
    let w: f32 = t
        .chars()
        .map(|c| match c {
            ' ' => 3.3,
            '.' => 2.7,
            '/' => 4.8,
            '0'..='9' => 6.5,
            '%' => 9.7,
            'i' | 'l' => 2.9,
            'r' => 4.1,
            'A' | 'K' => 7.5,
            _ if c.is_ascii() => 6.,
            _ => 11.,
        })
        .sum();
    w.ceil() as i32 + 8
}
#[derive(Default)]
struct Strip {
    rows: Vec<Chip>,
    x: i32,
    line: i32,
    mask: u32,
}
impl Strip {
    fn push(&mut self, kind: usize, title: impl Into<String>, tip: impl Into<String>) {
        if self.mask & (1 << kind) == 0 {
            return;
        }
        let title = title.into();
        let w = width(&title);
        if self.x + w > 222 {
            self.line += 1;
            self.x = 0;
        }
        let rgb = match (kind, title.as_str()) {
            (10, "好抓") => 0x8f541e,
            (10, "非常好抓") => 0xa81919,
            _ => COLORS[kind],
        };
        self.rows.push(Chip {
            kind: kind as i32,
            title: title.into(),
            tip: tip.into().into(),
            tone: color(rgb),
            dark: matches!(kind, 4 | 17),
            left: self.x,
            line: self.line,
            wide: w,
            ..Default::default()
        });
        self.x += w + 4;
    }
}
pub fn iqr(s: &State) -> (f64, f64) {
    let mut v: Vec<_> = s
        .people
        .iter()
        .filter_map(|m| s.profiles.get(&m.id))
        .filter(|p| p.summary.n > 0)
        .map(|p| p.summary.kda)
        .collect();
    if v.len() < 5 {
        return (f64::NEG_INFINITY, f64::INFINITY);
    }
    v.sort_by(f64::total_cmp);
    let at = |x: f64| {
        let i = (v.len() - 1) as f64 * x;
        let l = v[i.floor() as usize];
        l + (v[i.ceil() as usize] - l) * i.fract()
    };
    let (q1, q3) = (at(0.25), at(0.75));
    let margin = (q3 - q1) * 0.65;
    (q1 - margin, q3 + margin)
}
fn encounter(s: &State, who: &str, p: &Profile, imgs: &Images) -> (String, Vec<Row>) {
    let Some(me) = s.profiles.get(owner(s)) else {
        return Default::default();
    };
    let mut shared: Vec<_> = p
        .games
        .iter()
        .filter_map(|other| {
            me.games
                .iter()
                .find(|g| g.id == other.id)
                .map(|g| (g, other))
        })
        .collect();
    // Merge the last 40 shared games confirmed in this session. No encounter
    // history or profile data is written to a shared computer.
    if let Some(old) = s.met.get(who) {
        for (a, b) in old {
            if !shared.iter().any(|(g, _)| g.id == a.id) {
                shared.push((a, b));
            }
        }
    }
    shared.sort_by_key(|(g, _)| std::cmp::Reverse(g.facts.created));
    let Some(&(first, other)) = shared.first() else {
        return Default::default();
    };
    let latest = |p: &Profile| p.games.iter().max_by_key(|g| g.facts.created).map(|g| g.id);
    let name = if latest(me) == Some(first.id)
        && latest(p) == Some(first.id)
        && first.team > 0
        && other.team > 0
    {
        if first.team == other.team {
            "上局队友"
        } else {
            "上局对手"
        }
    } else {
        "遇到过"
    };
    let kda = |g: &Game| format!("{} / {} / {}", g.kills, g.deaths, g.assists);
    let rows = shared
        .iter()
        .take(40)
        .map(|&(a, b)| Row {
            key: a.id.to_string().into(),
            title: a.played.clone().into(),
            pic: imgs.get(s, a.hero),
            mark: mark(s, a.hero),
            sub: kda(a).into(),
            mid: kda(b).into(),
            end: if a.neutral {
                "重开"
            } else if a.win {
                "胜利"
            } else {
                "失败"
            }
            .into(),
            on: a.win,
            hot: if a.team == 0 || b.team == 0 {
                "—"
            } else if a.team == b.team {
                "友"
            } else {
                "敌"
            }
            .into(),
            id: b.hero as i32,
            alt: imgs.get(s, b.hero),
            ..Default::default()
        })
        .collect();
    (name.to_owned(), rows)
}

fn perf(strip: &mut Strip, m: &Metrics, a: &Summary, jungler: bool) {
    let n = m.n;
    if n == 0 {
        return;
    }
    if m.streak >= 3 {
        strip.push(
            6,
            format!("{} 连胜", m.streak),
            format!("截止到现在，该玩家 {} 连胜，很棒", m.streak),
        )
    }
    if m.streak <= -3 {
        strip.push(
            7,
            format!("{} 连败", -m.streak),
            format!("截止到现在，该玩家 {} 连败", -m.streak),
        )
    }
    if n >= 8 && a.score >= 8. {
        strip.push(8, "通天代", "该玩家的水平远远超过当前段位")
    } else if n >= 5 && a.score >= 6.5 {
        strip.push(8, "优异", "该玩家在近期对局中表现优异")
    }
    let [d, f] = m.flash;
    if d > 0 && f > 0 {
        strip.push(
            9,
            "闪现异位",
            "该玩家近期在 D / F 两个位置都放置过闪现，按键习惯不稳定。",
        )
    }
    if !jungler && let Some(v) = m.early {
        let label = if v > 2. {
            "非常好抓"
        } else if v >= 1.5 {
            "好抓"
        } else if v < 1. {
            "难抓"
        } else {
            ""
        };
        if !label.is_empty() {
            strip.push(10,label,format!("在最近已分析的 {} 场召唤师峡谷对局中，该玩家 15 分钟前被敌方打野参与击杀的场均次数为 {v:.2} 次",m.early_n))
        }
    }
    if let Some(v) = m.solo.filter(|v| *v > 0.) {
        strip.push(
            11,
            format!("{v:.1} 单杀"),
            format!("在近期 {n} 场游戏中，该玩家场均单杀 {v:.2} 次"),
        )
    }
    if m.teams > 0 {
        for (i, t) in ["伤害", "承伤", "经济"].iter().enumerate() {
            let v = m.shares[i] * 100.;
            strip.push(
                12 + i,
                format!("{t} {:.0}%", v.round()),
                format!(
                    "在最近的 {} 场完整对局中，该玩家的平均队伍{t}占比为 {v:.2}%",
                    m.teams
                ),
            )
        }
    }
    let mut cs = format!(
        "在最近的 {n} 场对局中，该玩家平均每分钟补兵 {:.2} 个。",
        m.cs
    );
    if m.teams > 0 {
        cs += &format!(
            "\n平均补兵队伍占比为 {:.2}%（{} 场）。",
            m.shares[3] * 100.,
            m.teams
        )
    }
    strip.push(15, format!("{:.1} 补兵 / 分", m.cs), cs);
    let conv = m.conversion * 100.;
    strip.push(16,format!("伤转率 {:.0}%",conv.round()),format!("在最近的 {n} 场对局中，该玩家的平均伤害转化率为 {conv:.2}%\n\n伤转率 = 对英雄造成的总伤害 ÷ 获得金币，表示每 1 金币转化出的英雄伤害。\n用于判断玩家把经济转化为英雄伤害的效率。"));
    if let Some(v) = m.pings {
        strip.push(
            17,
            format!("问号 {} 次", decimal(v)),
            format!("该玩家平均每局发送敌方消失信号 {v:.3} 次"),
        )
    }
    if let Some(v) = m.vision {
        strip.push(
            18,
            format!("视野分 {}", decimal(v)),
            format!("该玩家平均每局视野得分 {v:.3} 分"),
        )
    }
    if let Some(v) = m.efficiency
        && !(0.65..=1.35).contains(&v)
    {
        let (t, eff) = if v > 1.35 {
            ("K 头", "以较少的队伍伤害换取了较多的击杀数")
        } else {
            ("打工", "以较多的队伍伤害换取了较少的击杀数")
        };
        strip.push(
            19,
            t,
            format!(
                "在最近的 {} 场完整对局中，该玩家的平均击杀伤害比率为 {:.2}%，{eff}",
                m.teams,
                v * 100.
            ),
        )
    }
    strip.push(
        20,
        format!("Akari {:.2}", a.score),
        "Akari Score 摘要了该玩家近期的部分数据指标，仅供参考。",
    );
}

pub fn fill(
    card: &mut Player,
    s: &State,
    p: &Profile,
    imgs: &Images,
    groups: &[Group],
    bounds: (f64, f64),
) {
    let id = card.info.key.as_str();
    let mine = id == owner(s);
    let mut tags = Strip {
        mask: s.prefs.card_tags,
        ..Default::default()
    };
    card.mine = mine;
    if mine {
        tags.push(0, "自己", "")
    } else {
        let mut authors = vec![];
        if let Some(note) = s.notes.get(owner(s)).and_then(|map| map.get(id)) {
            card.note = note.as_str().into();
            authors.push(format!("已标记\n{note}"));
        }
        for (from, map) in &s.notes {
            if from != owner(s)
                && let Some(note) = map.get(id)
            {
                let by = s
                    .profiles
                    .get(from)
                    .map_or("其他本机账号", |p| p.name.as_str());
                authors.push(format!("来自 {by}\n{note}"));
            }
        }
        if !authors.is_empty() {
            tags.push(1, "已标记", authors.join("\n\n"))
        }
    }
    if let Some((i, group)) = groups
        .iter()
        .enumerate()
        .find(|(_, g)| g.members.iter().any(|k| k == id))
    {
        card.party = group.header.tone;
        card.grouped = true;
        if tags.mask & 4 != 0 {
            tags.push(
                2,
                format!("小队 {}", (b'A' + i as u8) as char),
                group.header.tip.to_string(),
            );
            let tip = tags.rows.last_mut().unwrap();
            tip.tone = group.header.tone;
            tip.dark = group.header.dark;
        }
    }
    let a = &p.summary;
    let m = Metrics::calculate(&p.games, a);
    if a.n >= 16 && a.wr >= 0.85 {
        tags.push(
            3,
            "极高胜率",
            format!(
                "该玩家的胜率高到不可置信。在近期 {} 场的对局中，赢了 {} 场",
                a.n,
                (a.wr * a.n as f64).round() as usize
            ),
        )
    }
    if !mine && tags.mask & (1 << 4) != 0 {
        let (name, met) = encounter(s, id, p, imgs);
        if !met.is_empty() {
            tags.push(
                4,
                name,
                format!(
                    "最近在 {} 遇到过该玩家，近期共遇到过 {} 次",
                    met[0].title,
                    met.len()
                ),
            );
            card.met = crate::live::stable(card.met.clone(), met)
        } else {
            card.met = ModelRc::default()
        }
    }
    if p.private {
        tags.push(
            5,
            "生涯隐藏",
            "该玩家设置了生涯为隐藏。其他人无法查看个人主页中的战绩和成就等信息。",
        )
    }
    let jungle = card.info.role == 2
        || s.people
            .iter()
            .any(|m| m.id == id && m.spells.contains(&11));
    perf(&mut tags, &m, a, jungle);
    card.lines = if tags.rows.is_empty() {
        0
    } else {
        tags.line + 1
    };
    card.badges = crate::live::stable(card.badges.clone(), tags.rows);
    if a.n == 0 {
        return;
    }
    let n = a.n;
    let wins = (n as f64 * a.wr).round() as usize;
    card.flash_d = m.flash[0] as i32;
    card.flash_f = m.flash[1] as i32;
    card.info.rate = (a.wr * 100.).round() as i32;
    card.win_tone = if a.wr >= 0.53 {
        1
    } else if a.wr <= 0.47 {
        -1
    } else {
        0
    };
    card.info.wr = percent(a.wr).into();
    card.info.kda = format!("{:.2}", a.kda).into();
    card.info.length = n as i32;
    card.info.score = format!("{:.3}", a.score).into();
    card.kda_tone = if a.kda > bounds.1 {
        1
    } else if a.kda < bounds.0 {
        -1
    } else {
        0
    };
    card.win_tip = format!(
        "在近期 {n} 场对局中，该玩家的胜率为 {}，{wins} 胜 {} 负",
        card.info.wr,
        n - wins
    )
    .into();
    if matches!(crate::gameplay::qid(&s.snap), 1700 | 1750) && m.arena[0] > 0 {
        let [played, won, first] = m.arena;
        let rate = won as f64 / played as f64;
        let top = percent(first as f64 / played as f64);
        card.info.wr = format!("{} / {top}", percent(rate)).into();
        card.info.length = played as i32;
        card.win_tone = if rate >= 0.53 {
            1
        } else if rate <= 0.47 {
            -1
        } else {
            0
        };
        card.win_tip = format!(
            "{}。其中，斗魂竞技场的 {played} 场对局中，该玩家的首位率是 {top}",
            card.win_tip
        )
        .into()
    }
    let [k, d, b] = m.kda;
    card.kda_tip = format!(
        "在近期 {n} 场对局中，该玩家的平均 KDA 是 {} ({k:.2} / {d:.2} / {b:.2})",
        card.info.kda
    )
    .into();
    let mut positions: Vec<usize> = (1..=5).filter(|&i| m.positions[i] > 0).collect();
    positions.sort_by_key(|&i| std::cmp::Reverse(m.positions[i]));
    let mut tip = POSITIONS[card.info.role as usize].to_owned();
    if !positions.is_empty() {
        tip += "\n近期偏好  ";
        tip += &positions
            .iter()
            .map(|&i| format!("{} {} 场", POSITIONS[i], m.positions[i]))
            .collect::<Vec<_>>()
            .join("  ")
    }
    card.lane_tip = tip.into();
    card.lanes = crate::live::stable(
        card.lanes.clone(),
        positions.iter().take(3).map(|i| *i as i32).collect(),
    );
    let parts = [
        "KDA", "胜率", "伤害", "承伤", "治疗", "补兵", "经济", "参团", "视野",
    ]
    .into_iter()
    .zip(m.score)
    .map(|(name, score)| Row {
        title: name.into(),
        sub: format!("{score:.2}").into(),
        rate: (score * 100.).round() as i32,
        ..Default::default()
    })
    .collect();
    card.scores = crate::live::stable(card.scores.clone(), parts);
}

#[cfg(test)]
#[path = "../tests/unit/tags.rs"]
mod tests;
