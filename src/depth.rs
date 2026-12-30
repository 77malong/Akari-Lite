//! The visible match list remains 50 rows. Only an identified jungler, or an
//! explicit analysis request, can use the separate, sparse older history.
use crate::{
    analysis::{Game, analyze_time, num, text},
    archive, jungle_cache,
    profile::Api,
    state::State,
};
use serde_json::Value;
use std::{collections::HashSet, time::Duration};

pub const LIMIT: usize = 200;
const PAGE: usize = 50;
const TARGET: usize = 50;
const SAME: usize = 15;

#[derive(Default)]
pub struct Depth {
    pub older: Vec<Game>,
    pub scanned: usize,
    pub focus: Option<i64>,
    pub unavailable: bool,
    pub failures: usize,
}

#[derive(Default)]
pub struct Goal {
    hero: i64,
    pub complete: usize,
    pub same: usize,
}
impl Goal {
    pub fn new(hero: i64) -> Self {
        Self {
            hero,
            ..Default::default()
        }
    }
    pub fn observe(&mut self, g: &Game) {
        if g.analysis.as_ref().is_some_and(|j| j.covers(14)) {
            self.complete += 1;
            self.same += usize::from(self.hero > 0 && g.hero == self.hero)
        }
    }
    pub fn want(&self, hero: i64) -> bool {
        self.complete < TARGET || (self.hero > 0 && hero == self.hero && self.same < SAME)
    }
    pub fn done(&self) -> bool {
        !self.want(self.hero)
    }
}

pub struct Scan {
    ids: HashSet<i64>,
    oldest: i64,
    pub goal: Goal,
    pub data: Depth,
}
impl Scan {
    pub fn new(games: &[Game], hero: i64) -> Self {
        let mut goal = Goal::new(hero);
        for g in games {
            goal.observe(g)
        }
        Self {
            ids: games.iter().map(|g| g.id).collect(),
            oldest: games.last().map_or(0, |g| g.created),
            goal,
            data: Depth {
                scanned: games.len(),
                focus: Some(hero),
                ..Default::default()
            },
        }
    }
    // Every distinct game, including ARAM, consumes one position. Duplicates
    // and overlapping entries can never be counted twice or move the cutoff.
    pub fn candidate(&mut self, g: &Value, key: &str, platform: &str) -> Option<Game> {
        let gid = num(&g["gameId"]);
        let time = num(&g["gameCreation"]);
        if self.data.scanned >= LIMIT || self.ids.contains(&gid) {
            return None;
        }
        if gid <= 0 || time <= 0 || time >= self.oldest || text(&g["platformId"]) != platform {
            self.data.unavailable = true;
            return None;
        }
        self.ids.insert(gid);
        self.oldest = time;
        let rank = self.data.scanned;
        self.data.scanned += 1;
        let p = archive::jungler(g, key)?;
        let hero = num(&p["championId"]);
        if !self.goal.want(hero) {
            return None;
        }
        Some(Game {
            id: gid,
            created: time,
            history_rank: rank,
            version: text(&g["gameVersion"]).to_owned(),
            hero,
            team: num(&p["teamId"]),
            pid: num(&p["participantId"]),
            queue: num(&g["queueId"]),
            map: 11,
            valid: true,
            jungler: true,
            ..Game::default()
        })
    }
}
impl Api {
    pub async fn analyze(&self, platform: &str, g: &mut Game) -> Result<(), String> {
        let key = jungle_cache::key(platform, g);
        let j = if let Some(j) = key.and_then(jungle_cache::get) {
            j
        } else {
            let t = self.time(g.id).await?;
            let j = analyze_time(g, &t).ok_or("无有效时间线")?;
            if let Some(key) = key {
                jungle_cache::put(key, &j)
            }
            j
        };
        g.analysis = Some(j);
        g.detailed = true;
        Ok(())
    }
    pub(crate) async fn older_games(&self, mut scan: Scan, platform: &str, key: &str) -> Depth {
        let Some(archive) = self.link.archive(self.key, platform).await else {
            scan.data.unavailable = true;
            return scan.data;
        };
        let mut unavailable = 0;
        'pages: for start in (PAGE..LIMIT).step_by(PAGE) {
            if !self.ok() || scan.goal.done() {
                break;
            }
            let Ok(list) = archive.page(key, start).await else {
                scan.data.unavailable = true;
                break;
            };
            let n = list.len();
            let before = scan.data.scanned;
            for row in list {
                if !self.ok() || scan.goal.done() || scan.data.unavailable {
                    break 'pages;
                }
                let Some(mut g) = scan.candidate(&row, key, platform) else {
                    continue;
                };
                match self.analyze(platform, &mut g).await {
                    Ok(()) => {
                        unavailable = 0;
                        scan.goal.observe(&g);
                        scan.data.older.push(g)
                    }
                    Err(e) => {
                        scan.data.failures += 1;
                        if e != "无有效时间线" {
                            unavailable += 1
                        }
                        if unavailable >= 3 || e.contains("429") {
                            scan.data.unavailable = true;
                            break 'pages;
                        }
                    }
                }
            }
            if n < PAGE || before == scan.data.scanned {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        scan.data
    }
}
impl State {
    pub fn depth_hero(&self, id: &str) -> i64 {
        if self.focus == id && self.jungle_hero > 0 {
            return self.jungle_hero;
        }
        self.people
            .iter()
            .find(|m| m.id == id)
            .map_or(0, |m| m.hero)
    }
    pub fn expand_history(&mut self, id: &str) {
        if !self.api.ok() || !self.connected() {
            return;
        }
        let hero = self.depth_hero(id);
        let Some(p) = self.profiles.get_mut(id) else {
            return;
        };
        if p.loading || p.fetching || p.private || !p.error.is_empty() || p.games.len() < PAGE {
            return;
        }
        let scan = Scan::new(&p.games, hero);
        if scan.goal.done() {
            p.depth = scan.data;
            return;
        }
        p.fetching = true;
        let stamp = p.stamp;
        let platform = p.platform.clone();
        let id = id.to_owned();
        let (api, bus) = (self.api.clone(), self.bus.clone());
        tokio::spawn(async move {
            let depth = api.older_games(scan, &platform, &id).await;
            if !api.ok() {
                return;
            }
            bus.post(move |s| {
                if let Some(p) = s.profiles.get_mut(&id).filter(|p| p.stamp == stamp) {
                    p.fetching = false;
                    let heroes: Vec<_> = depth.older.iter().map(|g| g.hero).collect();
                    if depth.unavailable
                        && depth.older.len() < p.depth.older.len()
                        && depth.focus == p.depth.focus
                    {
                        p.depth.unavailable = true;
                    } else {
                        p.depth = depth
                    }
                    for h in heroes {
                        s.icon(h)
                    }
                }
            });
            jungle_cache::flush()
        });
    }
}
