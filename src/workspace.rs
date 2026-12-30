//! Transient search data and preferences shared by the native dialogs.
use crate::{
    Data, Row,
    analysis::*,
    gameplay::*,
    state::State,
    view::{Images, mark, model},
};
use std::collections::{HashMap, HashSet};

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
#[derive(Default)]
pub struct Desk {
    // No client contact, query, or profile identifier is written to preferences.
    pub pins: Vec<String>,
    pub contacts: Vec<(String, String)>,
    query: String,
    group: i32,
    contact_status: String,
    pub snippets: Vec<(String, String)>,
    pub snippet: usize,
    pub bindings: [i32; 12],
    pub reward_group: i32,
    pub guide_icons: Vec<(String, Vec<i64>)>,
}
impl Desk {
    pub fn reset_round(&mut self) {
        self.query.clear();
        self.contacts.clear();
        self.contact_status.clear();
        self.pins.clear();
        self.guide_icons.clear();
    }
}
fn reorder<T>(a: &mut Vec<T>, from: usize, to: usize) {
    if from < a.len() && to < a.len() && from != to {
        let x = a.remove(from);
        a.insert(to, x);
    }
}
impl State {
    pub fn use_wishes(&self) -> bool {
        self.prefs.wish_on
            && (self.prefs.keep_upgrading || !self.prefs.wishes.contains(&self.board.held))
    }
    fn contacts(&mut self) {
        #[cfg(test)]
        if self.is_demo() {
            self.desk.contacts = self
                .people
                .iter()
                .skip(1)
                .take(5)
                .map(|p| (p.id.clone(), p.name.clone()))
                .collect();
            return;
        }
        if !self.connected()
            || !self.desk.contacts.is_empty()
            || self.desk.contact_status == "读取中…"
        {
            return;
        }
        self.desk.contact_status = "读取中…".into();
        let (api, bus) = (self.api.clone(), self.bus.clone());
        tokio::spawn(async move {
            let result = api.read("friends", "").await;
            bus.post(move |s| {
                if !api.ok() {
                    return;
                }
                s.desk.contact_status = if result.is_err() {
                    "好友列表暂不可用".into()
                } else {
                    "暂无可见好友".into()
                };
                if let Ok(v) = result {
                    s.desk.contacts = arr(&v)
                        .iter()
                        .filter_map(|p| {
                            let name = label(p);
                            let name = if name.is_empty() {
                                text(&p["name"]).to_owned()
                            } else {
                                name
                            };
                            let key = identity(p);
                            (!name.is_empty() && !key.is_empty()).then(|| (key.into(), name))
                        })
                        .collect();
                    s.desk.contacts.sort_by_key(|v| v.1.to_lowercase());
                }
            });
        });
    }
    pub fn desk_command(&mut self, op: &str, i: i32, v: String) {
        let n = i.max(0) as usize;
        match op {
            "desk-open" => {
                self.desk.query.clear();
                self.desk.group = 0;
                if i == 3 {
                    if self.connected() && self.champs.is_empty() {
                        self.meta_at = 0;
                        self.refresh.notify_one();
                    }
                    for id in self.prefs.wishes.clone() {
                        self.icon(id)
                    }
                }
                if i == 5 {
                    let ids = self
                        .profiles
                        .get(&self.focus)
                        .and_then(|p| p.mastery.clone())
                        .unwrap_or_default();
                    for (id, _, _) in ids.into_iter().take(40) {
                        self.icon(id)
                    }
                }
            }
            "desk-filter" => {
                self.desk.query = v.trim().to_lowercase();
                self.desk.group = i;
                if i == 1 {
                    self.contacts()
                }
            }
            "desk-pin" => {
                if self.desk.pins.contains(&v) {
                    self.desk.pins.retain(|k| k != &v)
                } else if self.profiles.contains_key(&v) {
                    self.desk.pins.insert(0, v)
                }
            }
            "desk-forget" => {
                self.desk.pins.retain(|k| k != &v);
                self.study.recent.retain(|k| k != &v);
            }
            "desk-template" => {
                self.edit_snippets(i, &v);
            }
            "desk-interval" => {
                if let Ok(val) = v.trim().parse::<u64>() {
                    self.prefs.interval = val.clamp(500, 2000)
                }
            }
            "desk-bind" => {
                let idx = self.active_slot();
                if (0..=9).contains(&i) {
                    if i > 0
                        && self
                            .desk
                            .bindings
                            .iter()
                            .enumerate()
                            .any(|(k, &key)| k != idx && key == i)
                    {
                        self.tip("该快捷键已使用，请先解除原绑定");
                        return;
                    }
                    self.desk.bindings[idx] = i;
                }
            }
            "desk-field" => {
                if (0..=5).contains(&i) {
                    let value = self.prefs.send_flags ^ (1 << i);
                    if value & 63 != 0 {
                        self.prefs.send_flags = value
                    } else {
                        self.tip("至少保留一个评分字段")
                    }
                }
            }
            "desk-name" => self.prefs.title_mode = i.clamp(0, 2),
            "desk-only" => self.prefs.hero_only = !self.prefs.hero_only,
            "desk-clear-jungle" => {
                self.tip(if crate::jungle_cache::clear() {
                    "打野缓存已清空，本次运行不再写入"
                } else {
                    "清空失败，请检查目录权限"
                });
            }
            "desk-clear" => {
                self.desk.pins.clear();
                self.study.recent.clear();
                self.tip("已清除本次最近访问和置顶记录");
            }
            "desk-tab" => {
                if let Some(pos) = self.study.tabs.iter().position(|key| key == &v) {
                    reorder(&mut self.study.tabs, pos, n)
                }
            }
            "desk-close" => {
                let Some(pos) = self.study.tabs.iter().position(|key| key == &v) else {
                    return;
                };
                let closing = self
                    .study
                    .tabs
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| if i == 1 { *j != pos } else { *j > pos })
                    .map(|(_, key)| key.clone())
                    .collect::<Vec<_>>();
                if closing.contains(&self.focus) {
                    self.study_action("q-tab", 0, v)
                }
                for key in closing {
                    self.study_action("q-close", 0, key);
                }
            }
            "desk-wish" => {
                if let Some(pos) = self.prefs.wishes.iter().position(|id| id.to_string() == v) {
                    reorder(&mut self.prefs.wishes, pos, n)
                }
            }
            "desk-encounter" => {
                let key = self.focus.clone();
                if self
                    .met
                    .get(&key)
                    .is_some_and(|games| games.iter().any(|(_, g)| g.id.to_string() == v))
                {
                    self.page = 0;
                    self.open_live_match(&format!("{key}\n{v}"));
                }
            }
            "desk-hours" => {
                self.study.hours = (i as i64).clamp(0, 720);
                self.study.first_page()
            }
            "desk-peer" => {
                self.study.peer = v;
                self.study.first_page()
            }
            "desk-delay" => {
                self.prefs.delay = v.trim().parse::<u64>().unwrap_or(self.prefs.delay).min(10)
            }
            "desk-page" => {
                if [10, 20, 50].contains(&i) {
                    self.prefs.page_size = n;
                    self.study.size = n;
                    self.study.first_page()
                }
            }
            "desk-option" => {
                let p = &mut self.prefs;
                match v.as_str() {
                    "usage" => p.usage = !p.usage,
                    "borders" => p.borders = !p.borders,
                    "jungle" => p.all_jungle = !p.all_jungle,
                    "live-context" => {
                        p.live_context = !p.live_context;
                        crate::game_clock::sync(self);
                    }
                    "upgrade" => p.keep_upgrading = !p.keep_upgrading,
                    "quick" => p.quick = !p.quick,
                    _ => (),
                }
            }
            _ => (),
        }
    }
}
pub fn render(d: &Data<'_>, s: &State, imgs: &Images) {
    let p = &s.prefs;
    d.set_shortcuts(p.shortcuts);
    d.set_lobby(p.lobby);
    d.set_wishes(
        p.wishes
            .iter()
            .map(|i| s.champion(*i))
            .collect::<Vec<_>>()
            .join(" · ")
            .into(),
    );
    d.set_show_usage(p.usage);
    d.set_show_border(p.borders);
    d.set_all_jungle(p.all_jungle);
    d.set_live_context(p.live_context);
    d.set_delay(p.delay as i32);
    d.set_list_on(p.wish_on);
    d.set_upgrade(p.keep_upgrading);
    d.set_quick(p.quick);
    d.set_home_size(p.page_size as i32);
    d.set_sort_order(s.live_sort);
    d.set_hours(s.study.hours as i32);
    d.set_peer(s.study.peer.as_str().into());
    d.set_visits(s.study.recent.len() as i32);
    d.set_note_count(s.notes.get(crate::tags::owner(s)).map_or(0, |v| v.len()) as i32);
    let pane = d.get_pane();
    if s.page == 4 || pane == 3 {
        let hero = |&id: &i64| Row {
            id: id as i32,
            title: s.champion(id).into(),
            pic: imgs.get(s, id),
            mark: mark(s, id),
            on: p.wishes.contains(&id),
            ..Default::default()
        };
        model(d.get_queue(), p.wishes.iter().map(hero).collect(), |x| {
            d.set_queue(x)
        });
        if pane == 3 {
            let q = &s.desk.query;
            model(
                d.get_pool(),
                s.champs
                    .iter()
                    .filter(|(id, (a, b))| {
                        q.is_empty() || a.contains(q) || b.contains(q) || id.to_string() == *q
                    })
                    .map(|(id, _)| hero(id))
                    .collect(),
                |x| d.set_pool(x),
            );
        }
    }
    if pane == 2 {
        model(
            d.get_pinned(),
            s.desk
                .pins
                .iter()
                .filter_map(|k| {
                    s.profiles.get(k).map(|p| Row {
                        key: k.as_str().into(),
                        title: p.name.as_str().into(),
                        ..Default::default()
                    })
                })
                .collect(),
            |x| d.set_pinned(x),
        );
        let q = &s.desk.query;
        let mut names = Vec::new();
        let mut add = |key: &String, name: &str| {
            let player = s.profiles.get(key);
            let name = player.map_or(name, |p| p.name.as_str());
            if !name.to_lowercase().contains(q) {
                return;
            }
            names.push(Row {
                key: key.as_str().into(),
                title: name.into(),
                ok: player.is_some(),
                side: s.study.recent.contains(key),
                on: s.desk.pins.contains(key),
                sub: player.map_or_else(|| "好友".into(), |p| p.rank.as_str().into()),
                mark: name.chars().take(1).collect::<String>().into(),
                pic: player
                    .map(|p| imgs.get(s, p.icon + 300000))
                    .unwrap_or_default(),
                ..Default::default()
            })
        };
        match s.desk.group {
            1 => {
                for (k, n) in &s.desk.contacts {
                    add(k, n)
                }
            }
            2 => {
                for x in &s.people {
                    add(&x.id, &x.name)
                }
            }
            _ => {
                let mut seen = HashSet::new();
                for key in s.desk.pins.iter().chain(s.study.recent.iter()) {
                    if seen.insert(key) {
                        add(key, "")
                    }
                }
            }
        }
        d.set_directory_status(s.desk.contact_status.as_str().into());
        model(d.get_directory(), names, |v| d.set_directory(v));
    }
    if s.page == 1 && !s.focus.is_empty() {
        let mut known = HashMap::<String, String>::new();
        if let Some(person) = s.profiles.get(&s.focus) {
            for game in &person.games {
                for l in s.study.boards.get(&game.id).unwrap_or(&game.roster) {
                    if !l.who.is_empty() && l.who != s.focus && !l.kit.name.is_empty() {
                        known.insert(l.who.clone(), l.kit.name.clone());
                    }
                }
            }
        }
        d.set_peer_name(
            known
                .get(&s.study.peer)
                .map_or("全部玩家", String::as_str)
                .into(),
        );
        if pane == 7 {
            let mut rows = known
                .into_iter()
                .filter(|(_, n)| n.to_lowercase().contains(&s.desk.query))
                .map(|(id, n)| Row {
                    on: s.study.peer == id,
                    key: id.into(),
                    title: n.into(),
                    ..Default::default()
                })
                .collect::<Vec<_>>();
            rows.sort_by(|a, b| a.title.as_str().cmp(b.title.as_str()));
            model(d.get_peers(), rows, |v| d.set_peers(v))
        }
        let met = s
            .met
            .get(&s.focus)
            .into_iter()
            .flatten()
            .map(|(mine, their)| Row {
                key: their.id.to_string().into(),
                title: format!("{}    {}", their.played, s.champion(their.hero)).into(),
                sub: format!("{}/{}/{}", their.kills, their.deaths, their.assists).into(),
                on: mine.team == their.team,
                ..Default::default()
            })
            .collect();
        model(d.get_encounters(), met, |v| d.set_encounters(v));
    }
}
