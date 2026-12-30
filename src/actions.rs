use crate::{analysis::*, gameplay::*, profile::*, state::*};
use serde_json::json;
use std::sync::atomic::Ordering;
use std::time::Duration;
impl State {
    pub fn lines(&self) -> Vec<String> {
        self.compose(self.active_slot())
    }
    fn send(&mut self, rows: Vec<String>) {
        if !self.connected() {
            return self.tip("未连接游戏，未发送");
        }
        if self.sending || rows.is_empty() {
            return self.tip("请先核对消息预览或等待发送完成");
        }
        if rows.iter().any(|line| {
            line.chars().count() > 150
                || line.starts_with('/')
                || line.chars().any(char::is_control)
        }) {
            return self.tip("每条消息限 150 字且不能是指令");
        }
        self.sending = true;
        let flag = self.cancel.clone();
        let ticket = flag.fetch_add(1, Ordering::AcqRel) + 1;
        let phase = self.phase().to_string();
        let interval = self.prefs.interval;
        let (api, bus) = (self.api.clone(), self.bus.clone());
        tokio::spawn(async move {
            let mut result = "已提交发送".to_string();
            for (i, message) in rows.into_iter().enumerate() {
                if i > 0 {
                    tokio::time::sleep(Duration::from_millis(interval)).await
                }
                if !api.ok() || flag.load(Ordering::Acquire) != ticket {
                    return;
                }
                if let Err(e) = api
                    .action("message", json!({"message":message,"phase":phase}))
                    .await
                {
                    result = e;
                    break;
                }
            }
            bus.post(move |s| {
                if flag.load(Ordering::Acquire) == ticket {
                    s.sending = false;
                    s.tip(result)
                }
            })
        });
    }
    fn read_gifts(&mut self) {
        self.read_source(None)
    }
    fn read_source(&mut self, source: Option<&'static str>) {
        if !self.connected() {
            return self.tip("请先登录英雄联盟客户端");
        }
        if self.reading || self.claiming {
            return;
        }
        self.reading = true;
        self.confirming = false;
        let group = source;
        self.gifts.retain(|g| group.is_some_and(|s| g.source != s));
        let (api, bus) = (self.api.clone(), self.bus.clone());
        tokio::spawn(async move {
            let mut rewards = vec![];
            let mut errors = vec![];
            for (kind, title) in [("grants", "奖励"), ("missions", "任务"), ("events", "事件")]
            {
                if group.is_some_and(|s| s != kind) {
                    continue;
                }
                let v = api.read(kind, "").await;
                match v {
                    Ok(rows) if rows.is_array() => {
                        rewards.extend(arr(&rows).iter().filter_map(|r| Reward::parse(kind, r)))
                    }
                    _ => errors.push(title),
                }
            }
            bus.post(move |s| {
                if api.ok() {
                    s.gifts.extend(rewards);
                    s.reading = false;
                    if !errors.is_empty() {
                        s.gift_log
                            .push_str(&format!("\n{}读取失败，请稍后再试", errors.join("、")))
                    }
                }
            })
        });
    }
    fn claim(&mut self, group: i32) {
        if self.reading || self.claiming || !self.connected() {
            return;
        }
        let items = self
            .gifts
            .iter()
            .filter(|g| g.enabled && crate::messaging::group(&g.source) == group)
            .cloned()
            .collect::<Vec<_>>();
        if items.is_empty() {
            return self.tip("请先选择要领取的项目");
        }
        if items.iter().any(|r| r.selected.len() != r.max) {
            return self.tip("请按数量完成奖励选择");
        }
        if !self.confirming || group != self.desk.reward_group {
            self.desk.reward_group = group;
            self.confirming = true;
            return;
        }
        self.confirming = false;
        self.claiming = true;
        self.gift_log.clear();
        let stop = self.stop_rewards.clone();
        let ticket = stop.load(Ordering::Acquire);
        let (api, bus) = (self.api.clone(), self.bus.clone());
        tokio::spawn(async move {
            let mut results = vec![];
            for item in items {
                if ticket != stop.load(Ordering::Acquire) || !api.ok() {
                    results.push("已停止后续领取".into());
                    break;
                }
                let data = json!({"source":item.source,"id":item.id,"choices":item.selected});
                match api.action("claim", data).await {
                    Ok(_) => results.push(format!("{} · 已提交", item.title)),
                    Err(e) => {
                        results.push(format!("{} · {e}，未继续领取", item.title));
                        break;
                    }
                }
            }
            bus.post(move |s| {
                if api.ok() {
                    s.claiming = false;
                    s.gift_log = results.join("\n");
                    s.read_gifts()
                }
            })
        });
    }
    fn search(&mut self, query: String) {
        #[cfg(test)]
        if self.is_demo() && !self.people.is_empty() {
            let q = query.trim();
            let found = if q.is_empty() {
                Some("sample0".to_owned())
            } else {
                self.profiles
                    .iter()
                    .find(|(_, p)| p.name == q || p.name.split('#').next() == Some(q))
                    .map(|(id, _)| id.clone())
            };
            if let Some(id) = found {
                self.open_profile(id)
            } else {
                self.tip("演示中可搜索风过河谷、星港或其他演示玩家")
            }
            return;
        }
        if !self.connected() {
            self.tip("请先登录游戏客户端");
            return;
        }
        if query.trim().is_empty() {
            let id = self.api.owner.clone();
            self.load(id.clone(), label(&self.snap["me"]), false);
            self.open_profile(id);
            return;
        }
        self.search_seq += 1;
        let ticket = self.search_seq;
        let (api, bus) = (self.api.clone(), self.bus.clone());
        self.tip("正在查询玩家…");
        tokio::spawn(async move {
            let result = api.read("search", query.trim()).await;
            bus.post(move |s| {
                if ticket == s.search_seq && api.ok() {
                    match result {
                        Ok(v) if !identity(&v).is_empty() => {
                            let id = identity(&v).to_string();
                            s.load(id.clone(), label(&v), false);
                            s.open_profile(id);
                            s.toast.clear()
                        }
                        _ => s.tip("未找到玩家，请检查游戏名和标签"),
                    }
                }
            })
        });
    }
    pub fn command(&mut self, op: &str, i: i32, v: String) {
        let id = i as i64;
        if op.starts_with("desk-") {
            self.desk_command(op, i, v);
            return;
        }
        match op {
            "page" => {
                self.page = i;
                self.study.modal = None;
                self.search_seq += 1;
                if i == 3 && self.connected() {
                    self.read_gifts()
                }
                if i != 3 {
                    self.confirming = false;
                    if self.claiming {
                        self.stop_rewards.fetch_add(1, Ordering::AcqRel);
                    }
                }
            }
            "search" => self.search(v),
            "profile" => self.open_profile(v),
            "scout" => {
                self.open_profile(v);
                self.jungle_hero = id;
                self.study.panel = 1;
            }
            "q-copied" => self.tip("已复制游戏名和标签"),
            key if key.starts_with("q-") => self.study_action(key, i, v),
            "sort-live" => {
                self.live_sort = i.clamp(0, 5);
                self.prefs.sort = self.live_sort
            }
            "hero-history" => {
                self.open_profile(v);
                self.history_hero = id;
            }
            "lane-history" => {
                self.open_profile(v);
                self.history_lane = i.clamp(0, 5);
            }
            "clear-hero" => {
                self.study.first_page();
                self.history_hero = 0;
                self.history_lane = 0;
            }
            "tag-switch" if (0..21).contains(&i) => {
                self.set_card_tags(self.prefs.card_tags ^ (1u32 << i))
            }
            "tag-preset" => self.set_card_tags(match i {
                1 => crate::tags::ALL,
                2 => 0,
                _ => crate::tags::DEFAULT,
            }),
            "mark" => {
                if let Some((who, note)) = v.split_once('\n') {
                    self.mark_seat(who, note)
                }
            }
            "reload-one" => {
                if let Some(p) = self.profiles.get(&v) {
                    self.load(v, p.name.clone(), true)
                }
            }
            "send-one" => {
                self.selected.clear();
                self.selected.insert(v);
                self.side = 0;
                self.page = 2;
                self.preset = 0
            }
            "refresh" => {
                self.refresh.notify_one();
                if self.page == 1 && !self.focus.is_empty() {
                    self.load(self.focus.clone(), String::new(), true)
                } else {
                    for p in self.people.clone() {
                        self.load(p.id, p.name, true)
                    }
                }
                if self.phase() == "ChampSelect" {
                    self.read_tiers()
                }
            }
            "next-mode" | "next-hero" => {
                if let Some(p) = self.profiles.get(&self.focus) {
                    let mode = op == "next-mode";
                    let mut options = vec![0];
                    for g in p.games.iter().chain(p.depth.older.iter().filter(|_| !mode)) {
                        let n = if mode {
                            g.queue
                        } else if g.analysis.is_some() {
                            g.hero
                        } else {
                            0
                        };
                        if !options.contains(&n) {
                            options.push(n)
                        }
                    }
                    let current = if mode {
                        &mut self.filter
                    } else {
                        &mut self.jungle_hero
                    };
                    *current = options[(options.iter().position(|x| *x == *current).unwrap_or(0)
                        + 1)
                        % options.len()];
                }
            }
            "filter" => self.filter = id,
            "jungle" => self.jungle_hero = id,
            "details" => self.deepen(&self.focus.clone(), 50),
            "match" => self.open_live_match(&v),
            "close-match" => self.study.modal = None,
            "show" => self.request_main += 1,
            "center" => {
                self.center += 1;
                self.request_main += 1
            }
            "select" => {
                self.show_select = i != 0;
                if i != 0 {
                    self.search_hero.clear();
                    if self.tiers.is_empty() {
                        self.read_tiers()
                    }
                }
            }
            "submit" => self.accept.done = true,
            "delay" => self.prefs.delay = (self.prefs.delay + 1) % 11,
            "toggle" => match v.as_str() {
                "auto" => self.prefs.auto = !self.prefs.auto,
                "popup" => self.prefs.popup = !self.prefs.popup,
                "route" => self.prefs.route = !self.prefs.route,
                "lobby" => {
                    self.prefs.lobby = !self.prefs.lobby;
                    self.refresh.notify_one()
                }
                "online" => {
                    self.prefs.online = !self.prefs.online;
                    self.guide(0);
                    self.read_tiers()
                }
                "hotkeys" => self.prefs.shortcuts = !self.prefs.shortcuts,
                _ => {}
            },
            "save" => {
                if self.is_demo() {
                    self.tip("离线演示不写入设置")
                } else if std::fs::write(
                    prefs_path(),
                    serde_json::to_vec_pretty(&self.prefs).unwrap(),
                )
                .is_ok()
                {
                    self.tip("设置已保存到程序目录，不含玩家信息与聊天文本")
                } else {
                    self.tip("目录不可写，设置仅本次有效")
                }
            }
            "target" if self.board.enabled => {
                self.watch.choose(id);
                self.search_hero.clear()
            }
            "pause" => self.watch.pause(),
            "list" => {
                self.prefs.wish_on = !self.prefs.wish_on;
                self.watch.clear()
            }
            "star" => {
                if self.prefs.wishes.contains(&id) {
                    self.prefs.wishes.retain(|&v| v != id)
                } else if id > 0 {
                    self.prefs.wishes.push(id)
                }
            }
            "query" => self.search_hero = v.trim().to_lowercase(),
            "build" => self.guide(id),
            "sync" => {
                self.refresh.notify_one();
                self.read_tiers()
            }
            "preset" => self.preset = i,
            "side" => {
                self.side = i;
                self.selected.clear()
            }
            "interval" => {
                self.prefs.interval = match self.prefs.interval {
                    500 => 750,
                    750 => 1000,
                    1000 => 1500,
                    1500 => 2000,
                    _ => 500,
                }
            }
            "choose" => {
                if !self.selected.remove(&v) {
                    self.selected.insert(v);
                }
            }
            "text" => {
                self.custom = v;
                if let Some(p) = self.desk.snippets.get_mut(self.desk.snippet) {
                    p.1 = self.custom.clone();
                }
            }
            "send-slot" if self.prefs.shortcuts && (1..=9).contains(&i) => {
                if let Some(idx) = self.desk.bindings.iter().position(|&n| n == i) {
                    self.send(self.compose(idx))
                }
            }
            "send" => self.send(self.lines()),
            "cancel" => self.cancel_messages(),
            "gifts" => {
                self.gift_log.clear();
                self.read_gifts()
            }
            "reward" => {
                if !self.claiming
                    && let Some(g) = self.gifts.get_mut(i as usize)
                {
                    self.confirming = false;
                    g.toggle(v.parse().unwrap_or(-1))
                }
            }
            "reward-refresh" if (0..3).contains(&i) => {
                self.gift_log.clear();
                self.read_source(Some(["grants", "missions", "events"][i as usize]))
            }
            "claim" if (0..3).contains(&i) => self.claim(i),
            "stop" => {
                self.confirming = false;
                self.stop_rewards.fetch_add(1, Ordering::AcqRel);
            }
            "quit" => self.quit = true,
            _ => {}
        }
    }
}
