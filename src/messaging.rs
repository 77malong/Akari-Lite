use crate::{
    Data, Row,
    analysis::*,
    profile::parties,
    state::{State, prefs_path},
    view::model,
};
pub fn group(source: &str) -> i32 {
    match source {
        "grants" => 0,
        "missions" => 1,
        "events" => 2,
        _ => -1,
    }
}
fn path() -> std::path::PathBuf {
    prefs_path().with_file_name("akari-native.messages.json")
}
pub fn load() -> Vec<(String, String)> {
    let Ok(file) = std::fs::read(path()) else {
        return vec![];
    };
    let mut phrases: Vec<(String, String)> = serde_json::from_slice(&file).unwrap_or_default();
    phrases.truncate(9);
    phrases
}
impl State {
    pub fn active_slot(&self) -> usize {
        if self.preset == 3 {
            3 + self.desk.snippet
        } else {
            self.preset as usize
        }
    }
    pub fn hotkey_mask(&self) -> u32 {
        self.desk
            .bindings
            .iter()
            .filter(|&&i| i > 0)
            .fold(0u32, |m, &k| m | (1 << k))
    }
    pub fn compose(&self, slot: usize) -> Vec<String> {
        if slot >= 3 {
            return self
                .desk
                .snippets
                .get(slot - 3)
                .into_iter()
                .flat_map(|p| p.1.lines())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
        }
        let scope = self
            .people
            .iter()
            .filter(|p| {
                (self.side == 0 || (self.side == 1) != p.enemy)
                    && (self.selected.is_empty() || self.selected.contains(&p.id))
            })
            .cloned()
            .collect::<Vec<_>>();
        let name = |seat: &crate::gameplay::Seat| {
            let title = if seat.hero > 0 {
                self.champion(seat.hero)
            } else {
                seat.name.clone()
            };
            match self.prefs.title_mode {
                1 => seat.name.clone(),
                2 if seat.hero > 0 => format!("{}({title})", seat.name),
                _ => title,
            }
        };
        if slot == 2 {
            let people = scope
                .iter()
                .map(|p| {
                    let mut v = p.clone();
                    v.name = name(p);
                    v
                })
                .collect::<Vec<_>>();
            return parties(&people, &self.profiles);
        }
        let mut lines = vec![];
        for seat in &scope {
            let Some(p) = self.profiles.get(&seat.id) else {
                continue;
            };
            let who = name(seat);
            let only = self.prefs.hero_only;
            if only && seat.hero <= 0 {
                continue;
            }
            if slot == 1 {
                let j = p.jungle(if only { seat.hero } else { 0 });
                if j.n > 0 {
                    let stats = crate::scouting::Scout::context(
                        p.scouting().filter(|g| !only || g.hero == seat.hero),
                        0,
                        seat.hero,
                        crate::gameplay::team_for(&self.snap, &seat.id),
                    );
                    let (lead, span) = stats.short();
                    lines.push(format!(
                        "{who} 历史{}场 {lead} {span} · {} · 首龙 {}",
                        stats.n,
                        stats.route_text(),
                        if j.total > 0 {
                            percent(j.first as f64 / j.total as f64)
                        } else {
                            "暂无".into()
                        }
                    ))
                }
            } else {
                let filtered;
                let a = if only {
                    filtered = summary(p.games.iter().filter(|g| g.hero == seat.hero));
                    &filtered
                } else {
                    &p.summary
                };
                if a.n == 0 {
                    continue;
                }
                let mut parts = vec![format!("{who} 近{}局", a.n)];
                for (i, txt) in [
                    percent(a.wr),
                    format!("KDA {:.2}", a.kda),
                    format!("评分 {:.1}", a.score),
                    if a.full {
                        format!("参团 {}", percent(a.kp))
                    } else {
                        String::new()
                    },
                    a.popular
                        .first()
                        .map(|(h, _, _)| format!("常玩 {}", self.champion(*h)))
                        .unwrap_or_default(),
                    p.rank.clone(),
                ]
                .into_iter()
                .enumerate()
                {
                    if self.prefs.send_flags & (1 << i) != 0 && !txt.is_empty() {
                        parts.push(txt)
                    }
                }
                if parts.len() > 1 {
                    lines.push(parts.join(" "))
                }
            }
        }
        lines
    }
    pub fn edit_snippets(&mut self, i: i32, v: &str) {
        let idx = self.desk.snippet;
        let demo = self.is_demo();
        let a = &mut self.desk.snippets;
        match v {
            "new" if a.len() < 9 => {
                a.push((format!("常用文案 {}", a.len() + 1), String::new()));
                self.desk.snippet = a.len() - 1;
            }
            "delete" if idx < a.len() => {
                a.remove(idx);
                if a.is_empty() {
                    a.push(("常用文案 1".into(), String::new()))
                }
                self.desk.bindings.copy_within(4 + idx.., 3 + idx);
                self.desk.bindings[11] = 0;
                self.desk.snippet = idx.min(a.len() - 1);
            }
            "switch" if (i as usize) < a.len() => self.desk.snippet = i as usize,
            "move" if (i as usize) < a.len() => {
                a.swap(idx, i as usize);
                self.desk.bindings.swap(idx + 3, i as usize + 3);
                self.desk.snippet = i as usize;
            }
            "save" => {
                if demo {
                    self.tip("演示不会保存文案")
                } else if std::fs::write(path(), serde_json::to_vec_pretty(a).unwrap()).is_ok() {
                    self.tip("已单独保存到 akari-native.messages.json")
                } else {
                    self.tip("写入失败，文案仅本次有效")
                }
                return;
            }
            val if val.starts_with("name:") => {
                a[idx].0 = val[5..].chars().take(24).collect();
                return;
            }
            _ => return,
        }
        self.custom = a[self.desk.snippet].1.clone();
    }
}
pub fn render(d: &Data<'_>, s: &State) {
    d.set_fields(s.prefs.send_flags as i32);
    d.set_hero_only(s.prefs.hero_only);
    d.set_address(s.prefs.title_mode);
    d.set_snippet(s.desk.snippet as i32);
    d.set_shortcut(*s.desk.bindings.get(s.active_slot()).unwrap_or(&0));
    let names = s
        .desk
        .snippets
        .iter()
        .enumerate()
        .map(|(i, (name, _))| Row {
            title: name.as_str().into(),
            on: i == s.desk.snippet,
            id: s.desk.bindings[3 + i],
            ..Default::default()
        })
        .collect();
    model(d.get_snippets(), names, |v| d.set_snippets(v));
    d.set_send_delay(s.prefs.interval as i32);
}
