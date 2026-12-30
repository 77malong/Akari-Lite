use crate::analysis::*;
use serde_json::{Value as V, json};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Seat {
    pub id: String,
    pub name: String,
    pub lane: String,
    pub hero: i64,
    pub enemy: bool,
    pub spells: [i64; 2],
}
pub fn identity(v: &V) -> &str {
    let id = text(&v["puuid"]);
    if v["nameVisibilityType"] == "HIDDEN" || id.bytes().all(|c| c == b'0' || c == b'-') {
        ""
    } else {
        id
    }
}
pub fn label(v: &V) -> String {
    let (n, tag) = (text(&v["gameName"]), text(&v["tagLine"]));
    if n.is_empty() {
        text(&v["displayName"]).into()
    } else if tag.is_empty() {
        n.into()
    } else {
        format!("{n}#{tag}")
    }
}
pub fn playing(phase: &str) -> bool {
    matches!(
        phase,
        "GameStart" | "InProgress" | "Reconnect" | "WaitingForStats" | "PreEndOfGame" | "EndOfGame"
    )
}
pub fn phase_name(p: &str) -> &str {
    match p {
        "Offline" => "等待客户端",
        "Connecting" => "连接中",
        "Lobby" => "组队房间",
        "Matchmaking" => "匹配中",
        "ReadyCheck" => "匹配确认",
        "ChampSelect" => "选择英雄",
        "GameStart" => "游戏加载",
        "InProgress" => "游戏中",
        "Reconnect" => "正在重连",
        "WaitingForStats" | "PreEndOfGame" => "等待结算",
        "EndOfGame" => "对局结束",
        _ => "客户端空闲",
    }
}
pub fn qid(s: &V) -> i64 {
    s["draft"]["queueId"]
        .as_i64()
        .unwrap_or_else(|| num(&s["queueId"]))
}
// Resolve the actual map side; ally/enemy status alone says nothing about it.
pub fn team_for(s: &V, id: &str) -> i64 {
    if id.is_empty() {
        return 0;
    }
    for (roster, side) in [
        (&s["teamOne"], 100),
        (&s["teamTwo"], 200),
        (&s["draft"]["myTeam"], 0),
        (&s["draft"]["theirTeam"], 0),
    ] {
        if let Some(p) = arr(roster).iter().find(|p| identity(p) == id) {
            return [num(&p["teamId"]), num(&p["team"])]
                .into_iter()
                .find(|v| matches!(v, 100 | 200))
                .unwrap_or(side);
        }
    }
    0
}
pub fn active_jungler(s: &V, seat: &Seat) -> bool {
    matches!(text(&s["phase"]), "GameStart" | "InProgress" | "Reconnect")
        && (matches!(qid(s), 400 | 420 | 430 | 440 | 490) || qid(s) == 0 && s["mode"] == "CLASSIC")
        && (crate::facts::position(&seat.lane) == 2 || seat.spells.contains(&11))
}
pub fn mode(s: &V) -> String {
    let q = qid(s);
    if q > 0 {
        return queue(q);
    }
    match text(&s["mode"]) {
        "KIWI" => "海克斯大乱斗",
        "ARAM" => "极地大乱斗",
        "URF" | "ARURF" => "无限乱斗",
        "CLASSIC" => "召唤师峡谷",
        _ => "等待对局",
    }
    .into()
}
fn different(a: &V, b: &V) -> bool {
    num(a) > 0 && num(b) > 0 && num(a) != num(b)
}
pub fn reset(old: &V, s: &V) -> bool {
    if old["key"] != s["key"] || identity(&old["me"]) != identity(&s["me"]) {
        return true;
    }
    let (last, now) = (text(&old["phase"]), text(&s["phase"]));
    if last == "ChampSelect" && now == "ChampSelect" {
        let (a, b) = (&old["draft"], &s["draft"]);
        return (!text(&a["id"]).is_empty() && !text(&b["id"]).is_empty() && a["id"] != b["id"])
            || different(&a["gameId"], &b["gameId"]);
    }
    if playing(last) {
        return !playing(now) || different(&old["gameId"], &s["gameId"]);
    }
    last == "ChampSelect" && now != last && !playing(now)
}
pub fn roster(s: &V, prev: &[Seat], lobby: bool) -> Vec<Seat> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |p: &V, enemy: bool| {
        let id = identity(p);
        if id.is_empty() || !seen.insert(id.to_string()) {
            return;
        }
        let old = prev.iter().find(|o| o.id == id);
        let pick = arr(&s["selections"])
            .iter()
            .find(|x| identity(x) == id)
            .unwrap_or(&V::Null);
        let mut name = label(p);
        if name.is_empty()
            && let Some(old) = old
        {
            name = old.name.clone()
        }
        let hero = [
            num(&p["championId"]),
            num(&p["championPickIntent"]),
            num(&pick["championId"]),
        ]
        .into_iter()
        .find(|&v| v > 0)
        .unwrap_or_else(|| old.map_or(0, |o| o.hero));
        let lane = [text(&p["assignedPosition"]), text(&p["selectedPosition"])]
            .into_iter()
            .find(|x| !x.is_empty())
            .unwrap_or_else(|| old.map_or("", |x| x.lane.as_str()))
            .into();
        let spells = std::array::from_fn(|i| {
            let k = if i == 0 { "spell1Id" } else { "spell2Id" };
            [num(&pick[k]), num(&p[k])]
                .into_iter()
                .find(|&v| v > 0)
                .unwrap_or_else(|| old.map_or(0, |o| o.spells[i]))
        });
        out.push(Seat {
            id: id.into(),
            name,
            lane,
            hero,
            enemy,
            spells,
        });
    };
    let phase = text(&s["phase"]);
    let d = &s["draft"];
    if lobby && phase == "Lobby" {
        for p in arr(&s["members"]) {
            add(p, false)
        }
    }
    if phase == "ChampSelect" {
        for p in arr(&d["myTeam"]) {
            add(p, false)
        }
        for p in arr(&d["theirTeam"]) {
            add(p, true)
        }
        if arr(&d["myTeam"]).is_empty() && arr(&d["theirTeam"]).is_empty() {
            return prev.to_vec();
        }
    }
    if playing(phase) {
        let (a, b) = (arr(&s["teamOne"]), arr(&s["teamTwo"]));
        let me = identity(&s["me"]);
        let mine = |p: &V| !me.is_empty() && identity(p) == me;
        let is_b = b.iter().any(mine)
            || (!a.iter().any(mine)
                && b.iter().any(|p| {
                    prev.iter()
                        .any(|seat| !seat.enemy && seat.id == identity(p))
                }));
        for p in a {
            add(p, is_b)
        }
        for p in b {
            add(p, !is_b)
        }
        if matches!(phase, "GameStart" | "Reconnect")
            || a.is_empty()
            || b.is_empty()
            || out.is_empty()
        {
            for p in prev {
                if !seen.contains(&p.id) {
                    out.push(p.clone())
                }
            }
        }
    }
    out.sort_by_key(|p| p.enemy);
    out
}
#[derive(Default, Debug, Clone)]
pub struct Board {
    pub enabled: bool,
    pub open: bool,
    pub held: i64,
    pub confirmed: bool,
    pub seat: i64,
    pub session: String,
    pub game: i64,
    pub entries: Vec<i64>,
    pub picks: Vec<i64>,
    pub others: Vec<i64>,
}
impl Board {
    pub fn read(s: &V) -> Self {
        let d = &s["draft"];
        let seat = d["localPlayerCellId"].as_i64().unwrap_or(-1);
        let team = arr(&d["myTeam"]);
        let me = team.iter().find(|v| v["cellId"] == seat);
        let held = me.map_or(0, |v| num(&v["championId"]));
        let enabled = s["phase"] == "ChampSelect"
            && yes(&d["benchEnabled"])
            && !yes(&d["isCustomGame"])
            && !yes(&d["isSpectating"])
            && !yes(&s["custom"]);
        let session = text(&d["id"]).to_string();
        let game = num(&d["gameId"]);
        let confirmed = seat >= 0 && me.is_some() && (!session.is_empty() || game > 0);
        let phase = &d["timer"]["phase"];
        let open = enabled
            && confirmed
            && held > 0
            && (phase == "FINALIZATION"
                || (!yes(&d["allowSubsetChampionPicks"]) && phase == "BAN_PICK"))
            && !arr(&d["trades"]).iter().any(|t| t["state"] == "SENT");
        let mut entries = vec![];
        if enabled {
            for v in arr(&d["benchChampions"]) {
                let id = num(&v["championId"]);
                if id > 0 && !entries.contains(&id) {
                    entries.push(id)
                }
            }
        }
        Self {
            enabled,
            open,
            held,
            confirmed,
            seat,
            session,
            game,
            entries,
            picks: arr(&s["picks"])
                .iter()
                .map(num)
                .filter(|v| *v > 0)
                .collect(),
            others: team
                .iter()
                .filter(|v| v["cellId"] != seat)
                .map(|v| num(&v["championId"]))
                .collect(),
        }
    }
    pub fn available(&self, id: i64) -> bool {
        self.open && self.held != id && self.entries.contains(&id) && self.picks.contains(&id)
    }
}
#[derive(Default, Debug)]
pub struct Watch {
    pub target: i64,
    pub pending: i64,
    pub note: String,
    pub paused: bool,
    pub token: u64,
    pub failed: bool,
    attempted: i64,
    until: u64,
    manual: bool,
    done: bool,
}
impl Watch {
    pub fn clear(&mut self) {
        *self = Self {
            token: self.token + 1,
            ..Default::default()
        }
    }
    pub fn choose(&mut self, id: i64) {
        if self.pending != 0 && id != 0 {
            return;
        }
        self.clear();
        self.target = id;
        self.manual = true
    }
    pub fn pause(&mut self) {
        self.paused = !self.paused;
        self.pending = 0;
        self.attempted = 0;
        self.failed = false;
        self.token += 1;
        self.note.clear()
    }
    pub fn fail(&mut self, token: u64, msg: String) {
        if self.token == token && self.pending > 0 {
            self.pending = 0;
            self.failed = true;
            self.note = msg
        }
    }
    pub fn tick(&mut self, b: &Board, wishes: &[i64], ms: u64) -> Option<V> {
        if self.paused {
            return None;
        }
        if self.pending > 0 {
            if b.held == self.pending {
                self.pending = 0;
                self.attempted = 0;
                self.failed = false;
                self.done = self.manual;
                self.note = "已确认拿到目标英雄".into()
            } else if b.enabled && b.confirmed && !b.entries.contains(&self.pending) {
                self.pending = 0;
                self.attempted = 0;
                self.note = "目标已离开备战席，可立即改选".into()
            } else if ms >= self.until {
                self.fail(self.token, "未确认换到，请重试或改选".into())
            } else {
                return None;
            }
        }
        if self.done || !b.enabled || !b.confirmed {
            return None;
        }
        if !self.manual {
            let bound = wishes
                .iter()
                .position(|&i| i == b.held)
                .unwrap_or(wishes.len());
            if let Some(&id) = wishes[..bound].iter().find(|&&i| b.available(i)) {
                self.target = id
            } else {
                if !b.entries.contains(&self.attempted) {
                    self.attempted = 0
                }
                return None;
            }
        }
        let id = self.target;
        if id == 0 {
            return None;
        }
        if b.held == id {
            self.done = true;
            self.failed = false;
            self.note = "已确认拿到目标英雄".into();
            return None;
        }
        if !b.entries.contains(&id) {
            self.attempted = 0;
            self.failed = false;
            self.note = if b.others.contains(&id) {
                "队友已拿到，等待回池或改选"
            } else {
                "等待目标回池，随时可改选"
            }
            .into();
            return None;
        }
        if self.attempted == id {
            return None;
        }
        if !b.available(id) {
            self.note = if b.held > 0 {
                "等待客户端允许换人"
            } else {
                "开局请自行选择英雄"
            }
            .into();
            return None;
        }
        self.pending = id;
        self.failed = false;
        self.attempted = id;
        self.until = ms + 2000;
        self.token += 1;
        self.note = "已提交，等待本人英雄变化".into();
        Some(json!({"target":id,"held":b.held,"seat":b.seat,"session":b.session,"gameId":b.game}))
    }
}
#[derive(Default)]
pub struct Accept {
    pub deadline: Option<u64>,
    pub done: bool,
}
impl Accept {
    pub fn tick(&mut self, s: &V, on: bool, delay: u64, now: u64) -> bool {
        if s["phase"] != "ReadyCheck" {
            *self = Self::default();
            return false;
        }
        if !on || self.done {
            self.deadline = None;
            return false;
        }
        let r = &s["ready"];
        if r["playerResponse"] != "None" || r["state"] != "InProgress" {
            self.deadline = None;
            return false;
        }
        if now >= *self.deadline.get_or_insert(now + delay * 1000) {
            self.done = true;
            self.deadline = None;
            return true;
        }
        false
    }
}
