//! Match-history paging and per-round enrichment. Only request detail for visible games.
use crate::{
    analysis::*,
    gameplay::{identity, label},
    state::State,
};
use serde_json::Value as V;
use std::collections::{HashMap, HashSet};

pub fn asset_path(s: &str) -> bool {
    s.starts_with("/lol-game-data/assets/")
        && s.len() < 320
        && !s.contains("..")
        && !s.contains("//")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-.".contains(&b))
        && [".png", ".jpg", ".jpeg"]
            .iter()
            .any(|e| s.to_lowercase().ends_with(e))
}
pub fn record(v: &V, q: &str) -> (String, String) {
    let r = &v["queueMap"][q];
    let r = if r.is_null() {
        arr(&v["queues"])
            .iter()
            .find(|r| r["queueType"] == q)
            .unwrap_or(&V::Null)
    } else {
        r
    };
    let (w, l) = (num(&r["wins"]), num(&r["losses"]));
    let rec = if w + l > 0 {
        format!("{w} 胜  {l} 负  ·  {}", percent(w as f64 / (w + l) as f64))
    } else {
        String::new()
    };
    let high = match text(&r["highestTier"]) {
        "" | "NA" | "NONE" | "UNRANKED" => String::new(),
        tier => {
            let value = serde_json::json!({"queues":[{"queueType":q,"tier":tier,"division":r["highestDivision"]}]});
            crate::profile::queue_rank(&value, q)
                .split(" · ")
                .next()
                .unwrap_or_default()
                .trim()
                .to_string()
        }
    };
    (rec, high)
}
#[derive(Clone, Debug, Default)]
pub struct Kit {
    pub name: String,
    pub level: i64,
    pub items: [i64; 7],
    pub spells: [i64; 2],
    pub runes: [i64; 2],
    pub runepage: [i64; 8],
    pub taken: i64,
    pub multi: i64,
    pub wards: i64,
    pub healing: i64,
}
impl Kit {
    pub fn read(who: &V, p: &V) -> Self {
        let s = &p["stats"];
        let mut name = label(who);
        if name.is_empty() {
            name = text(&who["summonerName"]).into()
        }
        if name.is_empty() {
            name = text(&who["riotIdGameName"]).into()
        }
        Self {
            name,
            level: num(&s["champLevel"]),
            items: std::array::from_fn(|i| num(&s[format!("item{i}")])),
            spells: [num(&p["spell1Id"]), num(&p["spell2Id"])],
            runes: [num(&s["perk0"]), num(&s["perkSubStyle"])],
            runepage: std::array::from_fn(|i| match i {
                0 => num(&s["perkPrimaryStyle"]),
                1 => num(&s["perkSubStyle"]),
                _ => num(&s[format!("perk{}", i - 2)]),
            }),
            taken: num(&s["totalDamageTaken"]),
            multi: num(&s["largestMultiKill"]),
            wards: num(&s["wardsPlaced"]),
            healing: num(&s["totalHeal"]),
        }
    }
    pub fn icons(&self) -> impl Iterator<Item = i64> + '_ {
        self.items
            .iter()
            .filter_map(|id| (*id > 0).then_some(*id + 100000))
            .chain(
                self.spells
                    .into_iter()
                    .filter(|i| *i > 0)
                    .map(|i| i + 200000),
            )
            .chain(
                self.runes
                    .into_iter()
                    .filter(|i| *i > 0)
                    .map(|i| i + 400000),
            )
    }
}
#[derive(Clone, Default, Debug)]
pub struct Line {
    pub bans: Vec<i64>,
    pub objectives: String,
    pub extras: [Option<i64>; 9],
    pub version: String,
    pub map: i64,
    pub who: String,
    pub pid: i64,
    pub hero: i64,
    pub team: i64,
    pub win: bool,
    pub kit: Kit,
    pub k: i64,
    pub d: i64,
    pub a: i64,
    pub damage: i64,
    pub gold: i64,
    pub cs: i64,
    pub vision: Option<f64>,
    pub role: i32,
}
impl Line {
    pub fn new(who: &str, g: &Game) -> Self {
        Self {
            bans: g.bans.clone(),
            objectives: g.objectives.clone(),
            extras: g.extras,
            version: g.version.clone(),
            map: g.map,
            who: who.to_owned(),
            pid: g.pid,
            hero: g.hero,
            team: g.team,
            win: g.win,
            kit: g.kit.clone(),
            k: g.kills,
            d: g.deaths,
            a: g.assists,
            damage: g.damage,
            gold: g.gold,
            cs: (g.cs_per_min * g.seconds as f64 / 60.).round() as i64,
            vision: g.vision,
            role: g.facts.position,
        }
    }
}
pub fn team_bans(g: &V, id: i64) -> Vec<i64> {
    let Some(t) = arr(&g["teams"]).iter().find(|t| num(&t["teamId"]) == id) else {
        return vec![];
    };
    arr(&t["bans"])
        .iter()
        .filter_map(|b| b["championId"].as_i64().filter(|v| *v > 0))
        .take(5)
        .collect()
}
pub fn team_info(g: &V, id: i64) -> String {
    let Some(t) = arr(&g["teams"]).iter().find(|t| num(&t["teamId"]) == id) else {
        return String::new();
    };
    [
        ("塔", "towerKills"),
        ("龙", "dragonKills"),
        ("男爵", "baronKills"),
        ("先锋", "riftHeraldKills"),
        ("巢虫", "hordeKills"),
    ]
    .iter()
    .filter_map(|(name, key)| t[*key].as_i64().map(|n| format!("{name} {n}")))
    .collect::<Vec<_>>()
    .join("    ")
}
pub fn roster(g: &V) -> Vec<Line> {
    let mut rows = arr(&g["participantIdentities"])
        .iter()
        .filter_map(|seat| {
            let key = identity(&seat["player"]);
            if key.is_empty() {
                return None;
            }
            Some(Line::new(key, &game(g, key)?))
        })
        .collect::<Vec<_>>();
    rows.sort_by_key(|r| (r.team, r.pid));
    rows
}
#[derive(Default, Debug)]
pub struct Review {
    pub events: Vec<(i64, i64, i64, String)>,
    pub builds: Vec<(i64, i64, i64, String)>,
    pub chart: Vec<[i64; 5]>,
    pub samples: Vec<(i64, i64, [Option<i64>; 5])>,
    pub logs: Vec<(Option<(i64, i64)>, String)>,
    pub skills: Vec<(i64, i64, String)>,
}
pub fn review(t: &V, roster: &[Line]) -> Review {
    let mut r = Review::default();
    for (i, f) in arr(&t["frames"]).iter().enumerate() {
        let mut totals = [0; 5];
        let mut complete = true;
        totals[0] = f["timestamp"].as_i64().unwrap_or(i as i64 * 60000) / 1000;
        for p in roster {
            let row = &f["participantFrames"][p.pid.to_string()];
            let idx = if p.team == 100 { 1 } else { 2 };
            complete &= row["totalGold"].as_i64().is_some() && row["xp"].as_i64().is_some();
            totals[idx] += num(&row["totalGold"]);
            totals[idx + 2] += num(&row["xp"]);
            if row.is_object() {
                let damage = &row["damageStats"];
                r.samples.push((
                    totals[0],
                    p.pid,
                    [
                        row["totalGold"].as_i64(),
                        row["xp"].as_i64(),
                        row["minionsKilled"]
                            .as_i64()
                            .map(|v| v + num(&row["jungleMinionsKilled"])),
                        damage["totalDamageDoneToChampions"].as_i64(),
                        damage["totalDamageTaken"].as_i64(),
                    ],
                ));
            }
        }
        if complete && totals[1] + totals[2] > 0 {
            r.chart.push(totals)
        }
        for e in arr(&f["events"]) {
            let time = num(&e["timestamp"]) / 1000;
            let killer = num(&e["killerId"]);
            let (target, act) = match text(&e["type"]) {
                "CHAMPION_KILL" => (num(&e["victimId"]), "击杀".into()),
                "ELITE_MONSTER_KILL" => (
                    0,
                    format!(
                        "击杀{}",
                        match text(&e["monsterType"]) {
                            "DRAGON" => "小龙",
                            "HORDE" => "巢虫",
                            "BARON_NASHOR" => "纳什男爵",
                            "RIFTHERALD" => "峡谷先锋",
                            _ => "史诗野怪",
                        }
                    ),
                ),
                "BUILDING_KILL" => (
                    0,
                    if e["buildingType"] == "TOWER_BUILDING" {
                        "摧毁防御塔"
                    } else {
                        "摧毁水晶"
                    }
                    .into(),
                ),
                "SKILL_LEVEL_UP" => {
                    if let Some(key) = ["", "Q", "W", "E", "R"]
                        .get(num(&e["skillSlot"]) as usize)
                        .filter(|s| !s.is_empty())
                    {
                        r.skills
                            .push((time, num(&e["participantId"]), key.to_string()))
                    }
                    continue;
                }
                "ITEM_PURCHASED" | "ITEM_SOLD" | "ITEM_UNDO" => {
                    let undo = e["type"] == "ITEM_UNDO";
                    let item = num(&e[if undo { "beforeId" } else { "itemId" }]);
                    let what = if undo {
                        "撤销"
                    } else if e["type"] == "ITEM_SOLD" {
                        "出售"
                    } else {
                        "购买"
                    };
                    if item > 0 {
                        r.builds
                            .push((time, num(&e["participantId"]), item, what.into()))
                    }
                    continue;
                }
                _ => continue,
            };
            let pos = e["position"]["x"].as_i64().zip(e["position"]["y"].as_i64());
            let received = arr(&e["victimDamageReceived"]);
            let amount = |key: &str| received.iter().map(|v| num(&v[key])).sum::<i64>();
            let detail = if received.is_empty() {
                String::new()
            } else {
                format!(
                    "物理 {}    魔法 {}    真实 {}",
                    amount("physicalDamage"),
                    amount("magicDamage"),
                    amount("trueDamage")
                )
            };
            r.logs.push((pos, detail));
            r.events.push((time, killer, target, act))
        }
    }
    r
}
#[derive(Clone, Default)]
struct Saved {
    hours: i64,
    peer: String,
    filter: i64,
    hero: i64,
    lane: i32,
    result: i32,
    page: usize,
}
// A live review has its own player and selected tab. Opening it must not
// replace the profile tab, its filters, or its expanded match.
pub struct LiveMatch {
    pub owner: String,
    pub game: Game,
    section: i32,
    selected: i64,
}
#[derive(Default)]
pub struct Study {
    pub modal: Option<LiveMatch>,
    pub tabs: Vec<String>,
    saved: HashMap<String, Saved>,
    pub recent: Vec<String>,
    pub hours: i64,
    pub peer: String,
    pub page: usize,
    pub size: usize,
    pub result: i32,
    pub panel: i32,
    pub period: i32,
    pub side: i32,
    pub expanded: i64,
    pub section: i32,
    pub selected: i64,
    pub boards: HashMap<i64, Vec<Line>>,
    pending: HashSet<i64>,
    pub reviews: HashMap<i64, Review>,
    reading: HashSet<i64>,
    pub assets: HashMap<i64, (String, String)>,
    started: bool,
}
impl Study {
    pub fn review_cursor(&self) -> (i64, i32, i64) {
        if let Some(sheet) = &self.modal {
            (sheet.game.id, sheet.section, sheet.selected)
        } else {
            (self.expanded, self.section, self.selected)
        }
    }
    pub fn reset(&mut self) {
        *self = Self::default()
    }
    pub fn first_page(&mut self) {
        self.page = 0;
        self.expanded = 0;
        self.section = 0
    }
    pub fn enter(&mut self, old: &str, id: &str) {
        self.first_page();
        self.panel = 0;
        self.hours = 0;
        self.peer.clear();
        self.result = 0;
        self.side = 0;
        self.period = 0;
        if self.size == 0 {
            self.size = 10
        }
        if !id.is_empty() && !self.tabs.iter().any(|s| s == id) {
            if self.tabs.len() >= 12 {
                let closed = self.tabs.remove(0);
                self.saved.remove(&closed);
            }
            self.tabs.push(id.to_owned())
        }
        if !id.is_empty() && id != old {
            self.recent.retain(|k| k != id);
            self.recent.insert(0, id.to_owned());
            self.recent.truncate(24)
        }
    }
    pub fn page_size(&self) -> usize {
        self.size.max(10)
    }
}
impl State {
    pub fn open_live_match(&mut self, value: &str) {
        if self.page != 0 {
            return;
        }
        let Some((owner, raw)) = value.split_once('\n') else {
            return;
        };
        let Ok(id) = raw.parse::<i64>() else { return };
        if id <= 0 || owner.is_empty() {
            return;
        }
        let game = self
            .profiles
            .get(owner)
            .and_then(|p| p.games.iter().find(|g| g.id == id))
            .or_else(|| {
                self.met
                    .get(owner)?
                    .iter()
                    .find(|(_, other)| other.id == id)
                    .map(|(_, other)| other)
            });
        let Some(game) = game else {
            self.tip("战绩已刷新，请重新选择");
            return;
        };
        self.search_seq += 1;
        if self.study.boards.get(&id).is_some_and(Vec::is_empty) {
            self.study.boards.remove(&id);
        }
        self.study.modal = Some(LiveMatch {
            owner: owner.to_owned(),
            game: game.clone(),
            section: 0,
            selected: 0,
        });
    }

    pub fn games<'a>(&self, gs: &'a [Game]) -> Vec<&'a Game> {
        let q = &self.study;
        let cutoff = crate::workspace::now_ms() - q.hours * 3600000;
        gs.iter()
            .filter(|g| {
                (q.hours == 0 || g.created >= cutoff)
                    && (q.peer.is_empty()
                        || q.boards
                            .get(&g.id)
                            .unwrap_or(&g.roster)
                            .iter()
                            .any(|l| l.who == q.peer))
                    && (self.filter == 0 || self.filter == g.queue)
                    && (self.history_hero == 0 || g.hero == self.history_hero)
                    && (self.history_lane == 0 || g.facts.position == self.history_lane)
                    && match self.study.result {
                        1 => g.valid && g.win,
                        2 => g.valid && !g.win,
                        3 => !g.valid,
                        _ => true,
                    }
            })
            .collect()
    }
    pub fn save_study(&mut self) {
        if !self.focus.is_empty() {
            self.study.saved.insert(
                self.focus.clone(),
                Saved {
                    hours: self.study.hours,
                    peer: self.study.peer.clone(),
                    filter: self.filter,
                    hero: self.history_hero,
                    lane: self.history_lane,
                    result: self.study.result,
                    page: self.study.page,
                },
            );
        }
    }
    pub fn study_action(&mut self, op: &str, i: i32, v: String) {
        let n = i as i64;
        match op {
            "q-tab" | "q-home" | "q-close" => {
                if op == "q-close" {
                    let Some(pos) = self.study.tabs.iter().position(|s| *s == v) else {
                        return;
                    };
                    self.study.tabs.remove(pos);
                    self.study.saved.remove(&v);
                    if self.focus != v {
                        return;
                    }
                    self.focus.clear();
                    if let Some(new) = self
                        .study
                        .tabs
                        .get(pos.min(self.study.tabs.len().saturating_sub(1)))
                        .cloned()
                    {
                        self.study_action("q-tab", 0, new)
                    }
                } else if op == "q-home" {
                    self.save_study();
                    self.focus.clear();
                    self.search_seq += 1
                } else {
                    let saved = self.study.saved.get(&v).cloned().unwrap_or_default();
                    if self.focus == v {
                        self.page = 1;
                        self.study.modal = None;
                        return;
                    }
                    self.open_profile(v);
                    self.filter = saved.filter;
                    self.history_hero = saved.hero;
                    self.history_lane = saved.lane;
                    self.study.result = saved.result;
                    self.study.peer = saved.peer;
                    self.study.hours = saved.hours;
                    self.study.page = saved.page;
                }
            }
            "q-panel" => self.study.panel = i.clamp(0, 1),
            "q-period" => self.study.period = i.clamp(0, 3),
            "q-side" => self.study.side = i.clamp(0, 2),
            "q-jungle" => self.jungle_hero = n,
            "q-page" => {
                self.study.page = i.max(0) as usize;
                self.study.expanded = 0;
            }
            "q-expand" => {
                let id = v.parse().unwrap_or(0);
                if id > 0 && self.study.boards.get(&id).is_some_and(Vec::is_empty) {
                    self.study.boards.remove(&id);
                }
                self.study.expanded = if self.study.expanded == id { 0 } else { id };
                self.study.section = 0;
                self.study.selected = 0;
            }
            "q-section" => {
                let tab = i.clamp(0, 5);
                if let Some(sheet) = &mut self.study.modal {
                    sheet.section = tab
                } else {
                    self.study.section = tab
                }
            }
            "q-person" => {
                if let Some(sheet) = &mut self.study.modal {
                    sheet.selected = n
                } else {
                    self.study.selected = n
                }
            }
            "q-retry" => {
                let (id, tab, _) = self.study.review_cursor();
                if (2..=4).contains(&tab) {
                    self.study.reviews.remove(&id);
                }
                if self.study.boards.get(&id).is_some_and(Vec::is_empty) {
                    self.study.boards.remove(&id);
                }
            }
            "q-reset" | "q-filter" | "q-hero" | "q-lane" | "q-size" | "q-result" => {
                self.study.first_page();
                self.study.panel = 0;
                match op {
                    "q-hero" => self.history_hero = n,
                    "q-lane" => self.history_lane = i.clamp(0, 5),
                    "q-filter" => self.filter = n,
                    "q-size" if [10, 20, 50].contains(&i) => self.study.size = i as usize,
                    "q-result" => self.study.result = i.clamp(0, 3),
                    "q-reset" => {
                        self.filter = 0;
                        self.history_hero = 0;
                        self.history_lane = 0;
                        self.study.result = 0;
                        self.study.hours = 0;
                        self.study.peer.clear()
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn request_assets(&mut self) {
        if self.study.started || !self.connected() {
            return;
        }
        self.study.started = true;
        for (kind, offset) in [
            ("items", 100000),
            ("spells", 200000),
            ("perks", 400000),
            ("styles", 400000),
        ] {
            let (api, bus) = (self.api.clone(), self.bus.clone());
            tokio::spawn(async move {
                let Ok(rows) = api.read(kind, "").await else {
                    return;
                };
                let icons: Vec<_> = arr(if kind == "styles" {
                    &rows["styles"]
                } else {
                    &rows
                })
                .iter()
                .filter_map(|row| {
                    let path = text(&row["iconPath"]);
                    let id = num(&row["id"]);
                    if !asset_path(path) || !(1..100000).contains(&id) {
                        return None;
                    }
                    Some((
                        offset + id,
                        (path.to_string(), text(&row["name"]).to_string()),
                    ))
                })
                .collect();
                bus.post(move |s| {
                    if api.ok() {
                        s.study.assets.extend(icons);
                        s.guide_images()
                    }
                })
            });
        }
    }
    pub fn prepare_history(&mut self) {
        if self.page != 0 {
            self.study.modal = None;
        }
        let live = self.study.modal.is_some();
        if !live && (self.page != 1 || self.focus.is_empty()) {
            return;
        }
        if !live && !self.study.tabs.contains(&self.focus) {
            self.study.enter("", &self.focus);
        }
        self.request_assets();
        if !live
            && self.connected()
            && let Some(p) = self.profiles.get_mut(&self.focus)
            && p.mastery.is_none()
        {
            p.mastery = Some(Vec::new());
            let (api, bus, key, stamp) = (
                self.api.clone(),
                self.bus.clone(),
                self.focus.clone(),
                p.stamp,
            );
            tokio::spawn(async move {
                let Ok(rows) = api.read("mastery", &key).await else {
                    return;
                };
                let mut list = arr(&rows)
                    .iter()
                    .map(|v| {
                        (
                            num(&v["championId"]),
                            num(&v["championLevel"]),
                            num(&v["championPoints"]),
                        )
                    })
                    .filter(|&(id, _, points)| id > 0 && points > 0)
                    .collect::<Vec<_>>();
                list.sort_by_key(|&(_, _, points)| std::cmp::Reverse(points));
                list.truncate(250);
                bus.post(move |s| {
                    if api.ok()
                        && let Some(player) = s.profiles.get_mut(&key).filter(|p| p.stamp == stamp)
                    {
                        player.mastery = Some(list)
                    }
                });
            });
        }
        let mut icons = HashSet::new();
        let (expanded, section, selected) = self.study.review_cursor();
        let (owner, matches) = if let Some(sheet) = &self.study.modal {
            icons.insert(sheet.game.hero);
            (sheet.owner.as_str(), vec![&sheet.game])
        } else {
            let Some(p) = self.profiles.get(&self.focus) else {
                return;
            };
            if p.loading {
                return;
            }
            let matches = self.games(&p.games);
            let size = self.study.page_size();
            self.study.page = self.study.page.min(matches.len().saturating_sub(1) / size);
            if let Some(top) = &p.mastery {
                icons.extend(top.iter().take(8).map(|t| t.0))
            }
            if p.icon > 0 {
                icons.insert(p.icon + 300000);
            }
            (
                self.focus.as_str(),
                matches
                    .into_iter()
                    .skip(self.study.page * size)
                    .take(size)
                    .collect::<Vec<_>>(),
            )
        };
        if self.study.boards.len() >= 180 {
            self.study
                .boards
                .retain(|id, _| matches.iter().any(|g| g.id == *id));
        }
        let mut remaining = 2usize.saturating_sub(self.study.pending.len());
        for g in matches {
            icons.extend(g.kit.icons());
            #[cfg(test)]
            if self.is_demo() && !self.study.boards.contains_key(&g.id) {
                self.study.boards.insert(g.id, mock::board(self, g, owner));
            }
            if !self.study.boards.contains_key(&g.id) {
                if !g.roster.is_empty() {
                    self.study.boards.insert(g.id, g.roster.clone());
                } else if remaining > 0 && self.connected() && self.study.pending.insert(g.id) {
                    let (api, bus, id) = (self.api.clone(), self.bus.clone(), g.id);
                    remaining -= 1;
                    tokio::spawn(async move {
                        let data = api.participants(id).await;
                        let mut rows = data
                            .iter()
                            .map(|(id, g)| Line::new(id, g))
                            .collect::<Vec<_>>();
                        rows.sort_by_key(|r| (r.team, r.pid));
                        bus.post(move |s| {
                            if api.ok() {
                                s.study.pending.remove(&id);
                                s.study.boards.insert(id, rows);
                            }
                        });
                    });
                }
            }
            let Some(group) = self.study.boards.get(&g.id) else {
                continue;
            };
            for row in group {
                icons.insert(row.hero);
                if g.id == expanded {
                    icons.extend(row.kit.icons());
                    if section == 5 {
                        icons.extend(
                            row.kit
                                .runepage
                                .iter()
                                .copied()
                                .filter(|n| *n > 0)
                                .map(|v| v + 400000),
                        );
                    }
                }
            }
            if expanded != g.id || group.is_empty() {
                continue;
            }
            if !self.study.reviews.contains_key(&g.id) && self.study.reading.insert(g.id) {
                #[cfg(test)]
                if self.is_demo() {
                    self.study.reviews.insert(g.id, mock::review(g, group));
                    self.study.reading.remove(&g.id);
                    continue;
                }
                {
                    let (api, bus, id, group) =
                        (self.api.clone(), self.bus.clone(), g.id, group.clone());
                    tokio::spawn(async move {
                        let r = api
                            .time(id)
                            .await
                            .map(|t| review(&t, &group))
                            .unwrap_or_default();
                        bus.post(move |s| {
                            if api.ok() {
                                s.study.reading.remove(&id);
                                if s.study.reviews.len() >= 18 {
                                    s.study.reviews.clear()
                                }
                                s.study.reviews.insert(id, r);
                            }
                        });
                    });
                }
            }
            if section == 3
                && let Some(r) = self.study.reviews.get(&g.id)
            {
                for (_, pid, item, _) in &r.builds {
                    if *pid == selected
                        || (selected == 0 && group.iter().any(|p| p.pid == *pid && p.who == owner))
                    {
                        icons.insert(100000 + *item);
                    }
                }
            }
        }
        for id in icons {
            self.icon(id)
        }
    }
}

#[cfg(test)]
#[path = "../tests/fixtures/history.rs"]
mod mock;
