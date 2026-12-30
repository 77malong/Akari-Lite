use crate::{
    analysis::*,
    client::{self, Link},
    gameplay::*,
};
use serde_json::Value as V;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};
use tokio::sync::{Mutex, OnceCell, Semaphore};

pub struct Profile {
    pub name: String,
    pub rank: String,
    pub flex: String,
    pub icon: i64,
    pub records: [(String, String); 2],
    pub mastery: Option<Vec<(i64, i64, i64)>>,
    pub level: i64,
    pub private: bool,
    pub games: Vec<Game>,
    pub platform: String,
    pub depth: crate::depth::Depth,
    pub summary: Summary,
    pub error: String,
    pub loading: bool,
    pub fetching: bool,
    pub auto_deep: bool,
    pub failures: usize,
    pub stamp: u64,
    pub fetched: Instant,
}
impl Profile {
    pub fn new(name: String, stamp: u64) -> Self {
        Self {
            name,
            rank: String::new(),
            flex: String::new(),
            icon: 0,
            records: Default::default(),
            mastery: None,
            level: 0,
            private: false,
            games: vec![],
            platform: String::new(),
            depth: Default::default(),
            summary: Summary::default(),
            error: String::new(),
            loading: true,
            fetching: false,
            auto_deep: false,
            failures: 0,
            stamp,
            fetched: Instant::now(),
        }
    }
    pub fn scouting(&self) -> impl Iterator<Item = &Game> {
        self.games.iter().chain(&self.depth.older)
    }
    pub fn jungle(&self, hero: i64) -> Jungle {
        Jungle::aggregate(self.scouting().filter(|g| hero == 0 || g.hero == hero))
    }
    pub fn details(&self) -> usize {
        self.scouting().filter(|g| g.detailed).count()
    }
    pub fn eligible(&self) -> usize {
        self.scouting().filter(|g| g.valid && g.jungler).count()
    }
    pub fn fresh(&self) -> bool {
        self.loading || self.fetching || self.fetched.elapsed().as_secs() < 180
    }
}
pub fn history(v: &V, id: &str) -> Result<Vec<Game>, String> {
    let games = v["games"]["games"]
        .as_array()
        .or_else(|| v["games"].as_array())
        .ok_or("客户端没有提供战绩列表")?;
    let mut seen = HashSet::new();
    let mut rows: Vec<_> = games
        .iter()
        .filter_map(|g| {
            let mut row = game(g, id)?;
            if arr(&g["participants"]).len() > 1 {
                row.roster = crate::query::roster(g)
            }
            Some(row)
        })
        .filter(|g| g.id > 0 && seen.insert(g.id))
        .collect();
    rows.sort_by_key(|g| std::cmp::Reverse(g.created));
    rows.truncate(50);
    Ok(rows)
}
pub fn rank(v: &V) -> String {
    queue_rank(v, "RANKED_SOLO_5x5")
}
pub fn queue_rank(v: &V, queue: &str) -> String {
    let r = &v["queueMap"][queue];
    let r = if r.is_null() {
        arr(&v["queues"])
            .iter()
            .find(|v| v["queueType"] == queue)
            .unwrap_or(&V::Null)
    } else {
        r
    };
    let t = match text(&r["tier"]) {
        "IRON" => "黑铁",
        "BRONZE" => "青铜",
        "SILVER" => "白银",
        "GOLD" => "黄金",
        "PLATINUM" => "铂金",
        "EMERALD" => "翡翠",
        "DIAMOND" => "钻石",
        "MASTER" => "大师",
        "GRANDMASTER" => "宗师",
        "CHALLENGER" => "王者",
        _ => return "暂无排位".into(),
    };
    format!(
        "{} {} · {} LP",
        t,
        text(&r["division"]),
        num(&r["leaguePoints"])
    )
}
pub fn parties(people: &[Seat], p: &HashMap<String, Profile>) -> Vec<String> {
    let mut out = vec![];
    for (i, m) in people.iter().enumerate() {
        let Some(a) = p.get(&m.id) else { continue };
        let ids: HashSet<_> = a.games.iter().map(|g| (g.id, g.team)).collect();
        for other in &people[i + 1..] {
            if m.enemy != other.enemy {
                continue;
            }
            let Some(b) = p.get(&other.id) else { continue };
            let count = b
                .games
                .iter()
                .filter(|g| ids.contains(&(g.id, g.team)))
                .count();
            if count >= 5 {
                out.push(format!("{} / {} · {} 场同队", a.name, b.name, count))
            }
        }
    }
    out
}
pub type GameParticipants = HashMap<String, Game>;
type CardCache = HashMap<i64, Arc<OnceCell<Arc<GameParticipants>>>>;
type Timelines = HashMap<i64, Arc<OnceCell<Arc<V>>>>;
pub struct Api {
    pub link: Arc<Link>,
    pub key: u32,
    pub owner: String,
    pub round: u64,
    main: Semaphore,
    deep: Semaphore,
    portraits: Semaphore,
    cache: Mutex<Timelines>,
    summaries: Mutex<CardCache>,
    extra: Semaphore,
    pub stopped: std::sync::atomic::AtomicBool,
    pub current_swap: std::sync::atomic::AtomicU64,
}
impl Api {
    pub fn new(link: Arc<Link>, key: u32, owner: String, round: u64) -> Self {
        Self {
            link,
            key,
            owner,
            round,
            main: Semaphore::new(5),
            deep: Semaphore::new(4),
            portraits: Semaphore::new(3),
            cache: Mutex::default(),
            summaries: Mutex::default(),
            extra: Semaphore::new(2),
            stopped: false.into(),
            current_swap: 0.into(),
        }
    }
    pub fn stop(&self) {
        self.stopped
            .store(true, std::sync::atomic::Ordering::Release)
    }
    pub fn allows_swap(&self, token: u64) -> bool {
        token != 0 && self.current_swap.load(std::sync::atomic::Ordering::Acquire) == token
    }
    pub fn ok(&self) -> bool {
        !self.stopped.load(std::sync::atomic::Ordering::Acquire)
    }
    pub async fn read(&self, kind: &str, id: &str) -> Result<V, String> {
        let _permit = if kind == "icon" {
            &self.portraits
        } else if kind == "timeline" {
            &self.deep
        } else {
            &self.main
        }
        .acquire()
        .await
        .map_err(|_| "查询已结束")?;
        if !self.ok() || self.owner.is_empty() {
            return Err("尚未连接或已切换对局".into());
        }
        client::read_lcu(&self.link, self.key, kind.into(), id.into()).await
    }
    pub async fn action(&self, kind: &str, data: V) -> Result<V, String> {
        if !self.ok() || self.owner.is_empty() {
            return Err("请先连接客户端".into());
        }
        let token = data["intent"].as_u64().unwrap_or(0);
        client::act(
            &self.link,
            self.key,
            self.owner.clone(),
            kind.into(),
            data,
            || self.ok() && (kind != "swap" || self.allows_swap(token)),
        )
        .await
    }
    // Reuse per-match data for both teams. The cache expires with this round.
    pub async fn card_game(&self, gid: i64, id: &str) -> Option<Game> {
        self.participants(gid).await.get(id).cloned()
    }
    pub async fn participants(&self, gid: i64) -> Arc<GameParticipants> {
        let cell = {
            let mut cache = self.summaries.lock().await;
            if cache.len() >= 220 && !cache.contains_key(&gid) {
                cache.retain(|_, cell| !cell.initialized());
            }
            cache.entry(gid).or_default().clone()
        };
        let games = cell
            .get_or_init(|| async {
                let mut result = GameParticipants::new();
                let Ok(_permit) = self.extra.acquire().await else {
                    return Arc::new(result);
                };
                if self.ok()
                    && !self.owner.is_empty()
                    && let Ok(raw) =
                        client::read_lcu(&self.link, self.key, "game".into(), gid.to_string()).await
                    && num(&raw["gameId"]) == gid
                {
                    for seat in arr(&raw["participantIdentities"]) {
                        let key = identity(&seat["player"]);
                        if !key.is_empty()
                            && let Some(g) = game(&raw, key)
                        {
                            result.insert(key.to_owned(), g);
                        }
                    }
                }
                Arc::new(result)
            })
            .await;
        let rows = games.clone();
        if rows.is_empty() {
            self.summaries.lock().await.remove(&gid);
        }
        rows
    }
    pub async fn time(&self, id: i64) -> Result<Arc<V>, String> {
        let cell = {
            let mut map = self.cache.lock().await;
            if map.len() >= 8
                && !map.contains_key(&id)
                && let Some(k) = map.iter().find(|(_, v)| v.initialized()).map(|(k, _)| *k)
            {
                map.remove(&k);
            }
            map.entry(id).or_default().clone()
        };
        let time = cell
            .get_or_try_init(|| async {
                let v = self.read("timeline", &id.to_string()).await?;
                if arr(&v["frames"]).is_empty() {
                    Err("无有效时间线".to_string())
                } else {
                    Ok(Arc::new(v))
                }
            })
            .await?;
        Ok(time.clone())
    }
}

#[derive(Default, Clone)]
pub struct Reward {
    pub source: String,
    pub id: String,
    pub title: String,
    pub choices: Vec<(String, String)>,
    pub max: usize,
    pub selected: Vec<String>,
    pub enabled: bool,
}
impl Reward {
    pub fn parse(kind: &str, item: &V) -> Option<Self> {
        let (id, name, opts, key, n) = match kind {
            "grants" if item["info"]["status"] == "PENDING_SELECTION" => (
                &item["info"]["id"],
                "奖励",
                &item["rewardGroup"]["rewards"],
                "id",
                num(&item["rewardGroup"]["selectionStrategyConfig"]["maxSelectionsAllowed"]),
            ),
            "missions" if item["status"] == "SELECT_REWARDS" => (
                &item["id"],
                "任务",
                &item["rewards"],
                "rewardGroup",
                num(&item["rewardStrategy"]["selectMaxGroupCount"]),
            ),
            "events" if num(&item["eventInfo"]["unclaimedRewardCount"]) > 0 => {
                (&item["eventId"], "活动", &V::Null, "id", 0)
            }
            _ => return None,
        };
        let id = text(id);
        if id.is_empty() {
            return None;
        }
        let choices: Vec<_> = arr(opts)
            .iter()
            .filter_map(|opt| {
                let value = text(&opt[key]);
                if value.is_empty() {
                    return None;
                }
                let title = [
                    text(&opt["localizations"]["title"]),
                    text(&opt["description"]),
                    value,
                ]
                .into_iter()
                .find(|x| !x.is_empty())?;
                Some((value.to_string(), title.to_string()))
            })
            .collect();
        if choices.is_empty() && kind != "events" {
            return None;
        }
        let max = (n.max(1) as usize).min(choices.len());
        let mut title = text(&item["eventInfo"]["eventName"]);
        if title.is_empty() {
            title = text(&item["title"])
        }
        if title.is_empty() {
            title = choices.first().map(|x| x.1.as_str()).unwrap_or(id)
        }
        let selected = if max == choices.len() {
            choices.iter().map(|x| x.0.clone()).collect()
        } else {
            vec![]
        };
        Some(Self {
            source: kind.into(),
            id: id.into(),
            title: format!("{name} · {title}"),
            max,
            selected,
            choices,
            enabled: false,
        })
    }
    pub fn toggle(&mut self, index: i32) {
        if index < 0 {
            self.enabled = !self.enabled;
            return;
        }
        if let Some((id, _)) = self.choices.get(index as usize) {
            self.enabled = true;
            if self.selected.contains(id) {
                self.selected.retain(|x| x != id)
            } else if self.max == 1 {
                self.selected = vec![id.clone()]
            } else if self.selected.len() < self.max {
                self.selected.push(id.clone())
            }
        }
    }
}
