//! Rust port of League Akari 1.5.1 shared/data-adapter/analysis/player,
//! Copyright 2026 Hanxven (MIT, see vendor/AKARI-LICENSE).
use serde_json::Value as V;
use std::collections::HashMap;
pub fn arr(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn text(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn num(v: &V) -> i64 {
    v.as_i64().unwrap_or_default()
}
pub fn yes(v: &V) -> bool {
    v == true
}
fn val(v: &V) -> f64 {
    v.as_f64().unwrap_or_default()
}
fn nz(n: f64) -> f64 {
    if n == 0. { 1. } else { n }
}
fn ratio(v: f64, min: f64, max: f64) -> f64 {
    ((v - min) / (max - min)).clamp(0., 1.)
}
pub fn percent(n: f64) -> String {
    format!("{}%", (100. * n).round() as i32)
}
// Convert once on ingestion instead of doing local-time lookups on every frame.
pub fn local_match_time(ms: i64) -> String {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    if !(1..=253402300799999).contains(&ms) {
        return String::new();
    }
    let ticks = (ms as u64 + 11644473600000) * 10000;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut here = SYSTEMTIME::default();
    // The null time zone asks Windows for the user's configured local time zone.
    if unsafe {
        FileTimeToSystemTime(&file, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut here) != 0
    } {
        format!(
            "{:02}-{:02} {:02}:{:02}",
            here.wMonth, here.wDay, here.wHour, here.wMinute
        )
    } else {
        String::new()
    }
}
pub fn duration(sec: i64) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}
pub fn queue(id: i64) -> String {
    match id {
        420 => "单双排",
        440 => "灵活排位",
        430 => "匹配",
        400 => "征召",
        490 => "快速模式",
        450 => "极地大乱斗",
        900 => "无限乱斗",
        1900 => "无限火力",
        2400 | 3270 => "海克斯大乱斗",
        1700 | 1750 => "斗魂竞技场",
        0 => "等待模式",
        _ => return format!("模式 {id}"),
    }
    .into()
}
#[derive(Default, Debug, Clone)]
pub struct Game {
    pub kit: crate::query::Kit,
    pub roster: Vec<crate::query::Line>,
    pub facts: crate::facts::Facts,
    pub id: i64,
    pub queue: i64,
    pub bans: Vec<i64>,
    pub objectives: String,
    pub extras: [Option<i64>; 9],
    pub map: i64,
    pub version: String,
    pub played: String,
    pub created: i64,
    pub neutral: bool,
    pub cs_per_min: f64,
    pub vision: Option<f64>,
    pub hero: i64,
    pub team: i64,
    pub pid: i64,
    pub win: bool,
    pub valid: bool,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub gold: i64,
    pub damage: i64,
    pub seconds: i64,
    pub kp: f64,
    pub full: bool,
    pub base: f64,
    pub jungler: bool,
    // Zero for rows in the ordinary 50-match list. Older jungle samples are
    // sparse, so store their ordinal including intervening non-jungle games.
    pub history_rank: usize,
    pub analysis: Option<Jungle>,
    pub detailed: bool,
}
fn pve(q: i64) -> bool {
    matches!(q,31..=36|52|800|801|810|820|830..=832|840..=842|850..=852|860|870|880|890|2000|2010|2020|90..=92|950|951|960|961|981|982|990|1030..=1032|1040|1041|1050|1051|1060|1061|1070|1071)
        || ((1800..=1890).contains(&q) && q % 10 == 0)
}
pub fn game(g: &V, user: &str) -> Option<Game> {
    let id = arr(&g["participantIdentities"])
        .iter()
        .find(|p| p["player"]["puuid"] == user)?;
    let pid = num(&id["participantId"]);
    let ps = arr(&g["participants"]);
    let p = ps.iter().find(|p| p["participantId"] == pid)?;
    let s = &p["stats"];
    let team = num(&p["teamId"]);
    let mates: Vec<_> = ps
        .iter()
        .filter(|q| {
            if g["gameMode"] == "CHERRY" {
                q["stats"]["playerSubteamId"] == s["playerSubteamId"]
            } else {
                q["teamId"] == team
            }
        })
        .collect();
    let n = mates.len() as f64;
    let total = |k: &str| mates.iter().map(|e| val(&e["stats"][k])).sum::<f64>();
    let part = |k: &str| {
        if n <= 1. {
            0.
        } else {
            val(&s[k]) / nz(total(k)) / (1. / n)
        }
    };
    let secs = num(&g["gameDuration"]);
    let cs =
        (val(&s["neutralMinionsKilled"]) + val(&s["totalMinionsKilled"])) * 60. / nz(secs as f64);
    let kp = (val(&s["kills"]) + val(&s["assists"])) / nz(total("kills"));
    let heal = val(&s["totalHeal"]) / nz(total("totalDamageTaken") / nz(n));
    let parts = [
        3. * ratio(part("totalDamageDealtToChampions"), 1., 2.),
        2. * ratio(part("totalDamageTaken"), 1., 2.),
        2. * ratio(heal, 0.2, if n == 1. { 1. } else { 1.4 }),
        2. * ratio(cs, 5., 10.),
        2. * ratio(part("goldEarned"), 1., 1.5),
        2. * ratio(kp, 0.3, 1.),
        2. * ratio(part("visionScore"), 1., 2.),
    ];
    let base = parts.iter().sum();
    let facts = crate::facts::read(g, p, total, n > 1., parts);
    let q = num(&g["queueId"]);
    let valid = g["gameType"] == "MATCHED_GAME"
        && !pve(q)
        && !text(&g["endOfGameResult"]).starts_with("Abort_")
        && !yes(&s["gameEndedInEarlySurrender"]);
    Some(Game {
        kit: crate::query::Kit::read(&id["player"], p),
        bans: crate::query::team_bans(g, team),
        objectives: crate::query::team_info(g, team),
        map: num(&g["mapId"]),
        version: text(&g["gameVersion"]).to_owned(),
        extras: [
            "physicalDamageDealtToChampions",
            "magicDamageDealtToChampions",
            "trueDamageDealtToChampions",
            "damageDealtToObjectives",
            "damageDealtToTurrets",
            "wardsKilled",
            "visionWardsBoughtInGame",
            "neutralMinionsKilled",
            "timeCCingOthers",
        ]
        .map(|k| s[k].as_i64()),
        facts,
        id: num(&g["gameId"]),
        queue: q,
        played: local_match_time(num(&g["gameCreation"])),
        created: num(&g["gameCreation"]),
        neutral: !valid
            && (yes(&s["gameEndedInEarlySurrender"])
                || text(&g["endOfGameResult"]).starts_with("Abort_")
                || g["gameMode"] == "PRACTICETOOL"),
        cs_per_min: cs,
        vision: s["visionScore"].as_f64(),
        team,
        pid,
        hero: num(&p["championId"]),
        win: yes(&s["win"]) && !yes(&s["teamEarlySurrendered"]),
        valid,
        kills: num(&s["kills"]),
        deaths: num(&s["deaths"]),
        assists: num(&s["assists"]),
        gold: num(&s["goldEarned"]),
        damage: num(&s["totalDamageDealtToChampions"]),
        seconds: secs,
        kp,
        full: n > 1.,
        base,
        jungler: g["mapId"] == 11
            && g["gameMode"] == "CLASSIC"
            && matches!(q, 400 | 420 | 430 | 440 | 490)
            && (p["spell1Id"] == 11 || p["spell2Id"] == 11)
            && mates
                .iter()
                .filter(|a| a["spell1Id"] == 11 || a["spell2Id"] == 11)
                .count()
                == 1,
        ..Game::default()
    })
}
#[derive(Default, Clone, Debug)]
pub struct Summary {
    pub n: usize,
    pub wr: f64,
    pub kda: f64,
    pub kp: f64,
    pub full: bool,
    pub score: f64,
    pub popular: Vec<(i64, usize, usize)>,
}
pub fn summary<'a>(games: impl Iterator<Item = &'a Game>) -> Summary {
    let (mut s, mut ka, mut d) = (
        Summary {
            full: true,
            ..Default::default()
        },
        0,
        0,
    );
    let mut heroes = HashMap::<i64, (usize, usize)>::new();
    for g in games.filter(|g| g.valid) {
        s.n += 1;
        s.wr += g.win as u8 as f64;
        s.kp += g.kp;
        s.full &= g.full;
        s.score += g.base;
        ka += g.kills + g.assists;
        d += g.deaths;
        let e = heroes.entry(g.hero).or_default();
        e.0 += 1;
        e.1 += usize::from(g.win);
    }
    let n = s.n.max(1) as f64;
    s.wr /= n;
    s.kp /= n;
    s.kda = ka as f64 / nz(d as f64);
    s.score = s.score / n + ((s.kda - 2.).max(0.).sqrt() * 3. / 7.).min(1.) + ratio(s.wr, 0.5, 1.);
    s.popular = heroes.into_iter().map(|(id, (a, b))| (id, a, b)).collect();
    s.popular
        .sort_by_key(|(id, n, _)| (std::cmp::Reverse(*n), *id));
    s
}

#[derive(Default, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Jungle {
    pub n: i64,
    pub zones: [i64; 3],
    pub ganks: [i64; 3],
    pub early: [i64; 2],
    pub camp: [[i64; 4]; 4],
    pub first: i64,
    pub total: i64,
    pub obj: [i64; 4],
    pub times: [f64; 4],
    pub time_n: [i64; 4],
    pub solo: i64,
    // x, y, minute (zero denotes an in-lane takedown)
    pub points: Vec<(i64, i64, usize)>,
    pub first_lane: Vec<i64>,
    pub takedowns: Vec<(i64, usize, i64, i64)>,
    pub observed: usize,
    // Coverage through each minute; an absent timestamp must not count as a quiet game.
    pub coverage: u16,
    pub measured: [i64; 2],
    pub contests: i64,
    pub contact: i64,
    pub joined: [i64; 4],
    pub routes: [i64; 4], // top->bot, bot->top, top->top, bot->bot
    pub invade: [i64; 2], // visited enemy jungle in the top/bottom half before 4:00
    pub trackable: i64,
    pub opening: Option<usize>, // 0 upper, 1 lower
    // Single-game evidence only, like opening. Aggregating it would erase the
    // relationship between the player's champion and the observation.
    pub clear: Option<(i64, i64)>, // nominal seconds bracketing 24 jungle CS
    #[serde(default)]
    pub clear_late: bool, // all 14 samples present, still below 24
    pub first_support: Option<bool>, // another player shared the first lane takedown
}
pub use crate::jungle::analyze_time;
impl Jungle {
    pub fn covers(&self, minute: usize) -> bool {
        if self.coverage == 0 {
            return self.observed >= minute;
        }
        let mask = (1u16 << minute) - 1;
        self.coverage & mask == mask
    }
    pub fn merge(&mut self, o: &Self) {
        self.n += o.n;
        self.total += o.total;
        self.first += o.first;
        self.solo += o.solo;
        self.contests += o.contests;
        self.contact += o.contact;
        self.trackable += o.trackable;
        for i in 0..4 {
            self.obj[i] += o.obj[i];
            self.joined[i] += o.joined[i];
            self.routes[i] += o.routes[i];
            self.times[i] += o.times[i];
            self.time_n[i] += o.time_n[i];
            for k in 0..4 {
                self.camp[i][k] += o.camp[i][k]
            }
            if i < 3 {
                self.zones[i] += o.zones[i];
                self.ganks[i] += o.ganks[i]
            }
            if i < 2 {
                self.measured[i] += o.measured[i];
                self.invade[i] += o.invade[i];
                self.early[i] += o.early[i]
            }
        }
        self.points.extend_from_slice(&o.points);
        self.first_lane.extend_from_slice(&o.first_lane);
        self.takedowns.extend_from_slice(&o.takedowns);
    }
    pub fn aggregate<'a>(games: impl Iterator<Item = &'a Game>) -> Self {
        let mut j = Self::default();
        for s in games.filter_map(|g| g.analysis.as_ref()) {
            j.merge(s)
        }
        j
    }
    pub fn tendency(&self) -> String {
        if self.n == 0 {
            return "暂无有效打野样本".into();
        }
        let show = |i: usize| {
            if self.measured[i] > 0 {
                format!("{}/{}", self.early[i], self.measured[i])
            } else {
                "—".into()
            }
        };
        format!("参杀  3分前 {} · 3–4分 {}", show(0), show(1))
    }
    pub fn camps(&self, side: usize) -> String {
        let mut txt = vec![];
        for k in [side, side + 2] {
            for (i, name) in ["蓝", "三狼", "红", "锋喙鸟"].iter().enumerate() {
                let n = self.camp[k][i];
                if n > 0 {
                    txt.push(format!(
                        "{}{} {} 场",
                        if k >= 2 { "入侵" } else { "" },
                        name,
                        n
                    ))
                }
            }
        }
        if txt.is_empty() {
            "暂无样本".into()
        } else {
            txt.join(" · ")
        }
    }
}
