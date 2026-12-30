use crate::{
    analysis::*,
    client::{self, Link},
    gameplay::*,
    profile::*,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{Notify, mpsc};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub card_tags: u32,
    pub all_jungle: bool,
    pub live_context: bool,
    pub keep_upgrading: bool,
    pub quick: bool,
    pub borders: bool,
    pub usage: bool,
    pub page_size: usize,
    pub sort: i32,
    pub title_mode: i32,
    pub send_flags: u32,
    pub hero_only: bool,
    pub auto: bool,
    pub delay: u64,
    pub lobby: bool,
    pub route: bool,
    pub popup: bool,
    pub online: bool,
    pub shortcuts: bool,
    pub wish_on: bool,
    pub wishes: Vec<i64>,
    pub interval: u64,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            card_tags: crate::tags::DEFAULT,
            all_jungle: false,
            live_context: false,
            keep_upgrading: true,
            quick: false,
            borders: true,
            usage: true,
            page_size: 10,
            sort: 0,
            title_mode: 0,
            send_flags: 7,
            hero_only: false,
            auto: false,
            delay: 0,
            lobby: true,
            route: true,
            popup: true,
            online: true,
            shortcuts: false,
            wish_on: false,
            wishes: vec![],
            interval: 750,
        }
    }
}
pub fn prefs_path() -> std::path::PathBuf {
    std::env::current_exe()
        .unwrap_or_default()
        .with_file_name("akari-native.prefs.json")
}
pub type Job = Box<dyn FnOnce(&mut State) + Send>;
#[derive(Clone)]
pub struct Bus(pub mpsc::UnboundedSender<Job>);
impl Bus {
    pub fn post(&self, f: impl FnOnce(&mut State) + Send + 'static) {
        let _ = self.0.send(Box::new(f));
    }
    pub fn send(&self, name: &str, i: i32, v: String) {
        let name = name.to_string();
        self.post(move |s| s.command(&name, i, v))
    }
}
pub type Shared = Arc<Mutex<State>>;
pub struct State {
    pub revision: u64,
    pub born: Instant,
    pub api: Arc<Api>,
    pub bus: Bus,
    pub link: Arc<Link>,
    pub refresh: Arc<Notify>,
    #[cfg(test)]
    pub demo: bool,
    pub prefs: Prefs,
    pub snap: V,
    pub clock: crate::game_clock::Clock,
    pub people: Vec<Seat>,
    pub profiles: HashMap<String, Profile>,
    pub champs: BTreeMap<i64, (String, String)>,
    pub icons: HashMap<i64, Vec<u8>>,
    pub loading_icons: HashSet<i64>,
    pub meta_at: u64,
    pub generation: u64,
    pub page: i32,
    pub focus: String,
    pub study: crate::query::Study,
    pub desk: crate::workspace::Desk,
    pub filter: i64,
    pub history_hero: i64,
    pub history_lane: i32,
    pub notes: crate::tags::Notes,
    pub met: HashMap<String, Vec<(Game, Game)>>,
    pub live_sort: i32,
    pub jungle_hero: i64,
    pub search_seq: u64,
    pub board: Board,
    pub watch: Watch,
    pub accept: Accept,
    pub show_select: bool,
    pub search_hero: String,
    pub tiers: HashMap<i64, (i64, String)>,
    pub build: String,
    pub build_id: i64,
    pub guide_seq: u64,
    pub rank_seq: u64,
    pub preset: i32,
    pub side: i32,
    pub selected: HashSet<String>,
    pub custom: String,
    pub cancel: Arc<AtomicU64>,
    pub sending: bool,
    pub gifts: Vec<Reward>,
    pub gift_log: String,
    pub confirming: bool,
    pub claiming: bool,
    pub reading: bool,
    pub stop_rewards: Arc<AtomicU64>,
    pub toast: String,
    pub until: u64,
    pub request_main: u32,
    pub center: u32,
    pub quit: bool,
    pub failed: u8,
    pub last_draft: Option<V>,
    pub history_calls: usize,
}
impl State {
    pub fn is_demo(&self) -> bool {
        #[cfg(test)]
        {
            self.demo
        }
        #[cfg(not(test))]
        {
            false
        }
    }
    pub fn new(bus: Bus, link: Arc<Link>, refresh: Arc<Notify>, demo: bool) -> Self {
        let mut prefs: Prefs = if demo {
            Prefs::default()
        } else {
            std::fs::read(prefs_path())
                .ok()
                .and_then(|v| serde_json::from_slice(&v).ok())
                .unwrap_or_default()
        };
        prefs.delay = prefs.delay.min(10);
        prefs.interval = prefs.interval.clamp(500, 2000);
        prefs.wishes.truncate(200);
        if ![10, 20, 50].contains(&prefs.page_size) {
            prefs.page_size = 10
        }
        prefs.title_mode = prefs.title_mode.clamp(0, 2);
        let sort = prefs.sort.clamp(0, 5);
        let mut desk = crate::workspace::Desk::default();
        if !demo {
            desk.snippets = crate::messaging::load();
        }
        if desk.snippets.is_empty() {
            desk.snippets.push(("常用文案 1".into(), String::new()))
        }
        let custom = desk.snippets[0].1.clone();
        Self {
            revision: 1,
            born: Instant::now(),
            api: Arc::new(Api::new(link.clone(), 0, String::new(), 0)),
            bus,
            link,
            refresh,
            #[cfg(test)]
            demo,
            prefs,
            snap: json!({"phase":"Offline"}),
            clock: Default::default(),
            people: vec![],
            profiles: HashMap::new(),
            champs: BTreeMap::new(),
            icons: HashMap::new(),
            loading_icons: HashSet::new(),
            meta_at: 0,
            generation: 0,
            page: 1,
            focus: String::new(),
            study: Default::default(),
            desk,
            filter: 0,
            history_hero: 0,
            history_lane: 0,
            met: HashMap::new(),
            notes: if demo {
                Default::default()
            } else {
                crate::tags::load_notes()
            },
            live_sort: sort,
            jungle_hero: 0,
            search_seq: 0,
            board: Board::default(),
            watch: Watch::default(),
            accept: Accept::default(),
            show_select: false,
            search_hero: String::new(),
            tiers: HashMap::new(),
            build: String::new(),
            build_id: 0,
            guide_seq: 0,
            rank_seq: 0,
            preset: 0,
            side: 0,
            selected: HashSet::new(),
            custom,
            cancel: Arc::default(),
            sending: false,
            gifts: vec![],
            gift_log: String::new(),
            confirming: false,
            claiming: false,
            reading: false,
            stop_rewards: Arc::default(),
            toast: String::new(),
            until: 0,
            request_main: 0,
            center: 0,
            quit: false,
            failed: 0,
            last_draft: None,
            history_calls: 0,
        }
    }
    pub fn now(&self) -> u64 {
        self.born.elapsed().as_millis() as u64
    }
    pub fn phase(&self) -> &str {
        text(&self.snap["phase"])
    }
    pub fn connected(&self) -> bool {
        !self.api.owner.is_empty() && !self.is_demo()
    }
    pub fn tip(&mut self, msg: impl Into<String>) {
        self.toast = msg.into();
        self.until = self.now() + 3700
    }
    pub fn champion(&self, id: i64) -> String {
        if let Some((name, _)) = self.champs.get(&id) {
            return name.clone();
        }
        match id {
            0 => "待选择",
            53 => "蒸汽机器人",
            104 => "法外狂徒",
            112 => "机械先驱",
            222 => "暴走萝莉",
            99 => "光辉女郎",
            22 => "寒冰射手",
            1 => "黑暗之女",
            86 => "德玛西亚之力",
            16 => "众星之子",
            64 => "盲僧",
            51 => "皮城女警",
            21 => "赏金猎人",
            _ => return format!("#{id}"),
        }
        .into()
    }
    pub fn cancel_messages(&mut self) {
        self.cancel.fetch_add(1, Ordering::AcqRel);
        self.sending = false
    }
    fn change_round(&mut self, s: &V) {
        let key = num(&s["key"]) as u32;
        let me = identity(&s["me"]).to_string();
        if key != self.api.key || me != self.api.owner {
            self.met.clear();
            self.champs.clear();
            self.icons.clear();
            self.meta_at = 0;
            let phrases = std::mem::take(&mut self.desk.snippets);
            let key = self.desk.snippet;
            self.desk = Default::default();
            self.desk.snippets = phrases;
            self.desk.snippet = key;
            self.custom = self
                .desk
                .snippets
                .get(key)
                .map_or_else(String::new, |p| p.1.clone())
        }
        self.loading_icons.clear();
        self.api.stop();
        self.api = Arc::new(Api::new(self.link.clone(), key, me, self.api.round + 1));
        self.cancel_messages();
        self.stop_rewards.fetch_add(1, Ordering::AcqRel);
        self.gifts.clear();
        self.confirming = false;
        self.reading = false;
        self.claiming = false;
        self.gift_log.clear();
        self.search_seq += 1;
        self.focus.clear();
        self.study.reset();
        self.desk.reset_round();
        self.profiles.clear();
        self.people.clear();
        self.selected.clear();
        self.study.modal = None;
        self.watch.clear();
        self.accept = Accept::default();
        self.build.clear();
        self.build_id = 0;
        self.guide_seq += 1;
        self.rank_seq += 1;
        self.tiers.clear();
        self.show_select = false;
        self.last_draft = None;
        self.search_hero.clear();
    }
    pub fn apply(&mut self, s: V) {
        let phase = text(&s["phase"]);
        let old = self.phase().to_string();
        if phase != "Offline"
            && identity(&s["me"]).is_empty()
            && self.connected()
            && self.failed < 2
        {
            self.failed += 1;
            return;
        }
        self.failed = 0;
        let new = reset(
            self.last_draft
                .as_ref()
                .filter(|_| phase == "ChampSelect")
                .unwrap_or(&self.snap),
            &s,
        );
        if new {
            self.change_round(&s)
        }
        if phase == "ChampSelect" {
            if num(&s["draft"]["gameId"]) > 0 || !text(&s["draft"]["id"]).is_empty() {
                self.last_draft = Some(s.clone())
            }
        } else {
            self.last_draft = None
        }
        self.board = Board::read(&s);
        self.people = roster(
            &s,
            if phase == "ChampSelect" && old != phase {
                &[]
            } else {
                &self.people
            },
            self.prefs.lobby,
        );
        if new || old != phase {
            self.cancel_messages();
            if self.prefs.route
                && (phase == "ChampSelect"
                    || phase == "Lobby" && self.prefs.lobby
                    || playing(phase) && !playing(&old) && old != "ChampSelect")
            {
                self.study.modal = None;
                self.page = 0
            }
            if old == "ChampSelect" && phase != old {
                self.watch.clear();
                self.show_select = false;
                self.build.clear();
                self.build_id = 0;
                self.guide_seq += 1;
                self.tiers.clear();
                self.rank_seq += 1;
                self.search_hero.clear()
            }
            if phase == "ChampSelect" {
                self.show_select = self.prefs.popup
            }
        }
        let force = phase == "EndOfGame" && old != phase;
        let guides = phase == "ChampSelect" && (new || old != phase || qid(&self.snap) != qid(&s));
        self.snap = s;
        crate::game_clock::sync(self);
        if !self.connected() {
            return;
        }
        let me_icon = num(&self.snap["me"]["profileIconId"]);
        if me_icon > 0 {
            self.icon(300000 + me_icon);
        }
        if guides {
            self.read_tiers()
        }
        if self.now() >= self.meta_at && self.champs.is_empty() {
            self.metadata()
        }
        let mut seats = self.people.clone();
        seats.sort_by_key(|m| !active_jungler(&self.snap, m));
        for p in seats {
            let reuse = (playing(self.phase()) || self.phase() == "ChampSelect")
                && self
                    .profiles
                    .get(&p.id)
                    .is_some_and(|v| v.loading || v.error.is_empty());
            if force || !reuse {
                self.load(p.id, p.name, force)
            } else {
                self.extend_jungler(&p.id)
            }
            self.icon(p.hero)
        }
        if self.phase() == "ChampSelect" {
            for id in self.board.entries.clone() {
                self.icon(id)
            }
        }
    }
    fn metadata(&mut self) {
        self.meta_at = self.now() + 12000;
        let (api, bus) = (self.api.clone(), self.bus.clone());
        tokio::spawn(async move {
            if let Ok(rows) = api.read("champions", "").await {
                bus.post(move |s| {
                    if api.ok() {
                        for v in arr(&rows) {
                            let id = num(&v["id"]);
                            if id > 0 {
                                s.champs.insert(
                                    id,
                                    (
                                        text(&v["name"]).to_string(),
                                        text(&v["alias"]).to_lowercase(),
                                    ),
                                );
                            }
                        }
                    }
                })
            }
        });
    }
    pub fn icon(&mut self, id: i64) {
        if id <= 0
            || !self.connected()
            || self.icons.contains_key(&id)
            || !self.loading_icons.insert(id)
        {
            return;
        }
        let uri = match id {
            300001..=399999 => {
                format!("/lol-game-data/assets/v1/profile-icons/{}.jpg", id - 300000)
            }
            100000.. => {
                if let Some((path, _)) = self.study.assets.get(&id) {
                    path.clone()
                } else {
                    self.loading_icons.remove(&id);
                    return;
                }
            }
            _ => id.to_string(),
        };
        let (api, bus) = (self.api.clone(), self.bus.clone());
        tokio::spawn(async move {
            if let Ok(uri) = api.read("icon", &uri).await
                && let Some((_, b)) = text(&uri).split_once(',')
                && let Ok(bytes) = STANDARD.decode(b)
                && let Ok(img) = image::load_from_memory(&bytes)
            {
                let buf = img.thumbnail_exact(52, 52).to_rgba8().into_raw();
                bus.post(move |s| {
                    if api.ok() {
                        s.icons.insert(id, buf);
                    }
                })
            }
        });
    }
    pub fn load(&mut self, id: String, name: String, force: bool) {
        if !self.connected()
            || id.is_empty()
            || (!force && self.profiles.get(&id).is_some_and(Profile::fresh))
        {
            return;
        }
        if self.profiles.len() >= 35
            && let Some(old) = self
                .profiles
                .keys()
                .find(|k| {
                    **k != self.focus
                        && !self.study.tabs.contains(k)
                        && !self.people.iter().any(|p| p.id == **k)
                })
                .cloned()
        {
            self.profiles.remove(&old);
        }
        self.generation += 1;
        let stamp = self.generation;
        self.history_calls += 1;
        self.profiles.insert(
            id.clone(),
            Profile::new(
                if name.is_empty() {
                    "查询中".into()
                } else {
                    name
                },
                stamp,
            ),
        );
        let (api, bus) = (self.api.clone(), self.bus.clone());
        let (a, b, key) = (api.clone(), bus.clone(), id.clone());
        tokio::spawn(async move {
            let (who, ranked) = tokio::join!(a.read("profile", &key), a.read("rank", &key));
            b.post(move |s| {
                if let Some(p) = s.profiles.get_mut(&key).filter(|p| p.stamp == stamp) {
                    p.private = who.as_ref().is_ok_and(|r| r["privacy"] == "PRIVATE");
                    p.icon = who.as_ref().map_or(0, |v| num(&v["profileIconId"]));
                    if let Ok(v) = &ranked {
                        p.records = ["RANKED_SOLO_5x5", "RANKED_FLEX_SR"]
                            .map(|q| crate::query::record(v, q));
                    }
                    p.level = who.as_ref().map_or(0, |v| num(&v["summonerLevel"]));
                    p.flex = ranked
                        .as_ref()
                        .map(|v| queue_rank(v, "RANKED_FLEX_SR"))
                        .unwrap_or_default();
                    let new = who.as_ref().map(label).unwrap_or_default();
                    if !new.is_empty() {
                        p.name = new
                    } else if p.name == "查询中" {
                        p.name = "未知玩家".into()
                    }
                    p.rank = ranked
                        .as_ref()
                        .map(rank)
                        .unwrap_or_else(|_| "段位不可用".into());
                }
            });
        });
        tokio::spawn(async move {
            let rows = api.read("history", &id).await.and_then(|v| {
                let platform = text(&v["platformId"]);
                let platform = if platform.is_empty() {
                    text(&v["games"]["games"][0]["platformId"])
                } else {
                    platform
                };
                history(&v, &id).map(|games| (games, platform.to_owned()))
            });
            bus.post(move |s| {
                if let Some(p) = s.profiles.get_mut(&id).filter(|v| v.stamp == stamp) {
                    p.loading = false;
                    match rows {
                        Ok((games, platform)) => {
                            p.platform = platform;
                            let heroes: Vec<_> = games.iter().map(|g| g.hero).collect();
                            p.games = games;
                            p.summary = summary(p.games.iter());
                            s.remember_encounters();
                            s.deepen(&id, 20);
                            for hero in heroes {
                                s.icon(hero)
                            }
                        }
                        Err(e) => p.error = e,
                    }
                }
            })
        });
    }
    fn extend_jungler(&mut self, id: &str) {
        if !self
            .people
            .iter()
            .any(|p| p.id == id && active_jungler(&self.snap, p))
        {
            return;
        }
        if let Some(p) = self.profiles.get_mut(id)
            && !p.loading
            && !p.fetching
            && !p.auto_deep
            && p.error.is_empty()
        {
            p.auto_deep = true;
            self.deepen(id, 50)
        }
    }
    pub fn deepen(&mut self, id: &str, count: usize) {
        if !self.connected() {
            return;
        }
        let Some(p) = self.profiles.get_mut(id) else {
            return;
        };
        if p.fetching || p.loading {
            return;
        }
        // Publish the first 20 first. Expand only confirmed live junglers and
        // explicit detail requests. Reuse already populated rows.
        let live = count == 20 && self.people.iter().any(|m| m.id == id);
        let need_team = self.prefs.card_tags & ((7 << 12) | (1 << 19) | (1 << 15)) != 0;
        let need_early = self.prefs.card_tags & (1 << 10) != 0;
        let work: Vec<_> = p
            .games
            .iter()
            .take(count)
            .filter(|g| {
                g.valid
                    && ((g.jungler && !g.detailed)
                        || (live
                            && ((need_team && !g.full && g.facts.shares.is_none())
                                || (need_early && g.facts.lanes && g.facts.early.is_none()))))
            })
            .cloned()
            .collect();
        if work.is_empty() {
            if count == 20 {
                self.extend_jungler(id)
            } else {
                self.expand_history(id)
            }
            return;
        }
        p.fetching = true;
        p.failures = 0;
        let stamp = p.stamp;
        let platform = p.platform.clone();
        let id = id.to_string();
        let (api, bus) = (self.api.clone(), self.bus.clone());
        tokio::spawn(async move {
            let mut out = vec![];
            for group in work.chunks(2) {
                if !api.ok() {
                    return;
                }
                let mut tasks = tokio::task::JoinSet::new();
                for mut g in group.iter().cloned() {
                    let a = api.clone();
                    let region = platform.clone();
                    let player = id.clone();
                    tasks.spawn(async move {
                        if live
                            && !g.full
                            && let Some(full) = a.card_game(g.id, &player).await
                            && full.full
                            && full.valid
                            && full.hero == g.hero
                        {
                            g.facts.enemy_jg = full.facts.enemy_jg;
                            g.facts.shares = full.facts.shares;
                            g.facts.kill_ratio = full.facts.kill_ratio;
                            g.facts.pings = g.facts.pings.or(full.facts.pings);
                            g.facts.solo = g.facts.solo.or(full.facts.solo);
                            g.pid = full.pid;
                            g.team = full.team;
                        }
                        let mut failed = false;
                        if g.jungler && !g.detailed {
                            failed = a.analyze(&region, &mut g).await.is_err();
                        } else if !g.jungler
                            && need_early
                            && g.facts.lanes
                            && !g.facts.enemy_jg.is_empty()
                            && let Ok(t) = a.time(g.id).await
                        {
                            crate::facts::timeline(&mut g, &t)
                        }
                        (g, failed)
                    });
                }
                while let Some(Ok(row)) = tasks.join_next().await {
                    out.push(row)
                }
            }
            bus.post(move |s| {
                if let Some(p) = s.profiles.get_mut(&id).filter(|p| p.stamp == stamp) {
                    p.fetching = false;
                    for (result, failed) in out {
                        if let Some(g) = p.games.iter_mut().find(|g| g.id == result.id) {
                            *g = result;
                        }
                        p.failures += usize::from(failed);
                    }
                    if count == 20 {
                        s.extend_jungler(&id)
                    } else {
                        s.expand_history(&id)
                    }
                }
            });
            crate::jungle_cache::flush()
        });
    }
    pub fn open_profile(&mut self, id: String) {
        if let Some(p) = self.profiles.get(&id) {
            let heroes = p.games.iter().map(|g| g.hero).collect::<Vec<_>>();
            if !p.error.is_empty() {
                self.load(id.clone(), p.name.clone(), true)
            }
            for h in heroes {
                self.icon(h)
            }
        }
        if !self.profiles.contains_key(&id) {
            self.load(id.clone(), String::new(), false);
        }
        self.save_study();
        self.search_seq += 1;
        if self.study.size == 0 {
            self.study.size = self.prefs.page_size
        }
        self.study.enter(&self.focus, &id);
        self.focus = id;
        self.page = 1;
        self.filter = 0;
        self.history_hero = 0;
        self.history_lane = 0;
        self.jungle_hero = 0;
        self.study.modal = None
    }
    fn advance(&mut self) -> bool {
        let now = self.now();
        let mut changed = false;
        if self.until != 0 && now >= self.until {
            self.until = 0;
            self.toast.clear();
            changed = true
        }
        #[cfg(test)]
        if self.is_demo() && self.board.enabled && self.show_select {
            let list = if self.use_wishes() {
                self.prefs.wishes.as_slice()
            } else {
                &[]
            };
            let before = self.watch.note.clone();
            if let Some(order) = self.watch.tick(&self.board, list, now) {
                let target = num(&order["target"]);
                if let Some(v) = self.board.entries.iter_mut().find(|v| **v == target) {
                    *v = self.board.held;
                    self.board.held = target;
                    self.watch.tick(&self.board, list, now);
                    self.watch.note = "已模拟换人 · 无游戏操作".into();
                }
                return true;
            }
            return changed || before != self.watch.note;
        }
        if !self.connected() {
            return changed;
        }
        let before = self.accept.deadline;
        if self
            .accept
            .tick(&self.snap, self.prefs.auto, self.prefs.delay, now)
        {
            let (a, b) = (self.api.clone(), self.bus.clone());
            tokio::spawn(async move {
                let r = a.action("accept", V::Null).await;
                b.post(move |s| {
                    if a.ok() {
                        s.tip(r.err().unwrap_or_else(|| "已提交接受对局".into()))
                    }
                })
            });
        }
        changed |= before != self.accept.deadline;
        if self.phase() == "ChampSelect" {
            let note = self.watch.note.clone();
            if let Some(mut order) = self.watch.tick(
                &self.board,
                if self.use_wishes() {
                    &self.prefs.wishes
                } else {
                    &[]
                },
                now,
            ) {
                let (a, b, r, t) = (
                    self.api.clone(),
                    self.bus.clone(),
                    self.refresh.clone(),
                    self.watch.token,
                );
                a.current_swap.store(t, Ordering::Release);
                order["intent"] = json!(t);
                tokio::spawn(async move {
                    if let Err(e) = a.action("swap", order).await {
                        b.post(move |s| {
                            if a.ok() {
                                s.watch.fail(t, format!("换人未确认 · {e}"))
                            }
                        })
                    }
                    r.notify_one()
                });
                changed = true
            }
            changed |= self.watch.note != note
        }
        if self.watch.pending == 0 {
            self.api.current_swap.store(0, Ordering::Release)
        }
        changed
    }
}

pub fn start(rt: &tokio::runtime::Runtime, demo: bool) -> (Shared, Bus) {
    let (tx, mut rx) = mpsc::unbounded_channel::<Job>();
    let bus = Bus(tx);
    let link = Arc::new(Link::default());
    let refresh = Arc::new(Notify::new());
    let state = Arc::new(Mutex::new(State::new(
        bus.clone(),
        link.clone(),
        refresh.clone(),
        demo,
    )));
    let shared = state.clone();
    let sender = bus.clone();
    if !demo {
        rt.spawn(crate::game_clock::watch(state.clone()));
        rt.spawn(client::supervise(link.clone(), refresh.clone()));
        rt.spawn(async move{
    loop{
     let begin=Instant::now();let mut delay=2400;
     if let Ok(data)=client::snapshot(&link).await{
       delay=match text(&data["phase"]){"ChampSelect"=>650,"ReadyCheck"=>500,_=>2400};
       sender.post(move|s|s.apply(data))
     }
     tokio::select!{_=refresh.notified()=>{},_=tokio::time::sleep(Duration::from_millis(delay))=>{}}
     let elapsed=begin.elapsed();if elapsed<Duration::from_millis(60){tokio::time::sleep(Duration::from_millis(60)-elapsed).await}
    }
   });
    }
    rt.spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(80));
        loop {
            let op = tokio::select! {msg=rx.recv()=>msg,_=tick.tick()=>None};
            let mut s = shared.lock().unwrap();
            if let Some(f) = op {
                f(&mut s);
                s.prepare_history();
                s.revision += 1
            }
            if s.advance() {
                s.revision += 1
            }
            if s.quit {
                break;
            }
        }
    });
    (state, bus)
}
