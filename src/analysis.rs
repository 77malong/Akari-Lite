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
        jungler: g["mapId"] == 11 && (p["spell1Id"] == 11 || p["spell2Id"] == 11),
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

#[derive(Default, Clone, Debug)]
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
}
fn zone(x: i64, y: i64, lane: bool) -> Option<usize> {
    if x < 5000 && y > 9000 {
        return Some(0);
    }
    if x > 9000 && y < 5000 {
        return Some(2);
    }
    let diff = (y - x).abs();
    if lane {
        return (diff < 4000 && x + y > 6000 && x + y < 24000).then_some(1);
    }
    Some(if diff <= 3500 {
        1
    } else if y > x {
        0
    } else {
        2
    })
}
fn start(x: i64, y: i64) -> usize {
    [
        (3830, 7880),
        (3800, 6440),
        (7760, 4010),
        (6970, 5460),
        (10990, 7000),
        (11020, 8440),
        (7060, 10870),
        (7850, 9420),
    ]
    .iter()
    .enumerate()
    .min_by_key(|(_, (a, b))| (x - a).pow(2) + (y - b).pow(2))
    .unwrap()
    .0
}
pub fn analyze_time(g: &Game, t: &V) -> Option<Jungle> {
    let frames = arr(&t["frames"]);
    if !g.valid || !g.jungler || frames.is_empty() {
        return None;
    }
    let mut j = Jungle {
        n: 1,
        ..Default::default()
    };
    let pid = g.pid.to_string();
    let player = |i: usize| &t["frames"][i]["participantFrames"][&pid];
    let mut early = [false; 2];
    for (i, f) in frames.iter().enumerate() {
        if i <= 14 && player(i).is_object() {
            j.observed = i;
        }
        if (1..=14).contains(&i) && player(i)["position"].is_object() {
            let pos = &player(i)["position"];
            let (x, y) = (num(&pos["x"]), num(&pos["y"]));
            j.points.push((x, y, i));
            j.zones[zone(x, y, false).unwrap()] += 1;
            if i == 1 {
                let c = start(x, y);
                let side = usize::from(g.team == 200);
                let invade = usize::from(c / 4 != side);
                j.camp[side + 2 * invade][c % 4] += 1
            }
        }
        for e in arr(&f["events"]) {
            let stamp = num(&e["timestamp"]);
            let killer = num(&e["killerId"]);
            let assists = arr(&e["assistingParticipantIds"]);
            if e["type"] == "CHAMPION_KILL"
                && stamp <= 840000
                && (killer == g.pid || assists.iter().any(|id| *id == g.pid))
            {
                let x = num(&e["position"]["x"]);
                let y = num(&e["position"]["y"]);
                j.zones[zone(x, y, false).unwrap()] += 5;
                if let Some(lane) = zone(x, y, true) {
                    j.ganks[lane] += 1;
                    j.points.push((x, y, 0));
                    if stamp >= 90000 {
                        j.takedowns.push((stamp / 1000, lane, x, y));
                    }
                    if stamp >= 90000 && j.first_lane.is_empty() {
                        j.first_lane.push(stamp / 1000)
                    }
                }
                if stamp <= 240000 {
                    early[usize::from(stamp > 180000)] = true
                }
            }
            if e["type"] == "ELITE_MONSTER_KILL" {
                let our = e["killerTeamId"]
                    .as_i64()
                    .unwrap_or(if (1..=5).contains(&killer) { 100 } else { 200 })
                    == g.team;
                let k = match text(&e["monsterType"]) {
                    "DRAGON" => 0,
                    "HORDE" => 1,
                    "RIFTHERALD" => 2,
                    "BARON_NASHOR" => 3,
                    _ => continue,
                };
                if k == 0 && j.total == 0 {
                    j.total = 1;
                    j.first = i64::from(our)
                }
                if our {
                    if k == 0 && killer == g.pid && assists.is_empty() {
                        j.solo += 1
                    }
                    j.obj[k] += 1;
                    if j.time_n[k] == 0 {
                        j.times[k] = stamp as f64 / 1000.;
                        j.time_n[k] = 1
                    }
                }
            }
        }
    }
    if !player(3).is_null() {
        let a = player(3);
        let b = player(4);
        let cs = num(&a["minionsKilled"]) + num(&a["jungleMinionsKilled"]);
        let at3 = a["damageStats"]["totalDamageDoneToChampions"].as_i64();
        let at4 = b["damageStats"]["totalDamageDoneToChampions"].as_i64();
        j.early[0] = i64::from(
            (12..20).contains(&cs) && a["level"] == 3 && at3.map(|v| v > 0).unwrap_or(early[0]),
        );
        j.early[1] = i64::from(!b.is_null() && (early[1] || at4.unwrap_or(0) > at3.unwrap_or(0)));
    }
    Some(j)
}
impl Jungle {
    pub fn merge(&mut self, o: &Self) {
        self.n += o.n;
        self.total += o.total;
        self.first += o.first;
        self.solo += o.solo;
        for i in 0..4 {
            self.obj[i] += o.obj[i];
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
        format!(
            "打野 {} 场 · 3 级早抓 {} · 4 级早抓 {}",
            self.n,
            percent(self.early[0] as f64 / self.n as f64),
            percent(self.early[1] as f64 / self.n as f64)
        )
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
