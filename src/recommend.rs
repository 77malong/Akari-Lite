use crate::{analysis::*, gameplay::qid, guide::guide, state::State};
use serde_json::Value as V;
use std::collections::HashMap;
fn mode(s: &V) -> (&'static str, bool) {
    if matches!(qid(s), 2400 | 3270) || s["mode"] == "KIWI" {
        ("aram", true)
    } else if qid(s) == 450 || s["mode"] == "ARAM" {
        ("aram", false)
    } else if matches!(qid(s), 900 | 1900) || matches!(text(&s["mode"]), "ARURF" | "URF") {
        ("urf", false)
    } else if s["mode"] == "CHERRY" {
        ("arena", false)
    } else {
        ("ranked", false)
    }
}
fn names(data: &V) -> HashMap<i64, String> {
    arr(data)
        .iter()
        .map(|v| {
            let id = v["id"]
                .as_i64()
                .or_else(|| v["augmentID"].as_i64())
                .unwrap_or_default();
            let name = v["name"]
                .as_str()
                .or_else(|| v["name_cn"].as_str())
                .unwrap_or_default();
            (id, name.into())
        })
        .collect()
}
fn list(data: &V, defs: &HashMap<i64, String>) -> String {
    arr(data)
        .iter()
        .filter_map(|v| v.as_i64().or_else(|| v["id"].as_i64()))
        .take(7)
        .map(|k| defs.get(&k).cloned().unwrap_or_else(|| format!("#{k}")))
        .collect::<Vec<_>>()
        .join(" · ")
}
fn asset_ids(data: &V, base: i64) -> Vec<i64> {
    arr(data)
        .iter()
        .filter_map(|v| v.as_i64().or_else(|| v["id"].as_i64()))
        .filter(|id| (1..100000).contains(id))
        .take(7)
        .map(|id| base + id)
        .collect()
}
impl State {
    pub fn guide_images(&mut self) {
        let ids = self
            .desk
            .guide_icons
            .iter()
            .flat_map(|(_, v)| v.iter())
            .copied()
            .collect::<Vec<_>>();
        for id in ids {
            self.icon(id)
        }
    }

    pub fn read_tiers(&mut self) {
        self.rank_seq += 1;
        self.tiers.clear();
        if !self.connected() || !self.prefs.online || self.phase() != "ChampSelect" {
            return;
        }
        let bus = self.bus.clone();
        let (m, kiwi) = mode(&self.snap);
        let key = self.rank_seq;
        tokio::spawn(async move {
            if let Ok(rows) = guide(
                if kiwi { "mayhem" } else { "list" }.into(),
                m.into(),
                0,
                "none".into(),
            )
            .await
            {
                let mut out = HashMap::new();
                for r in arr(&rows) {
                    let stats = if r["average_stats"].is_object() {
                        &r["average_stats"]
                    } else {
                        r
                    };
                    let id = r["champion_id"]
                        .as_i64()
                        .or_else(|| r["id"].as_i64())
                        .unwrap_or_default();
                    let mut text = vec![];
                    if let Some(t) = stats["tier"].as_i64() {
                        text.push(format!("T{t}"))
                    }
                    if let Some(rate) = stats["win_rate"].as_f64() {
                        text.push(percent(rate))
                    }
                    if id > 0 {
                        out.insert(
                            id,
                            (stats["rank"].as_i64().unwrap_or(999), text.join(" · ")),
                        );
                    }
                }
                bus.post(move |s| {
                    if key == s.rank_seq {
                        s.tiers = out
                    }
                })
            }
        });
    }
    pub fn guide(&mut self, id: i64) {
        self.guide_seq += 1;
        self.build_id = id;
        self.build.clear();
        self.desk.guide_icons.clear();
        if id == 0 {
            return;
        }
        #[cfg(test)]
        if self.is_demo() {
            self.build="核心装备　幻影之舞 · 无尽之刃 · 饮血剑\n符文　黑暗收割 · 猛然冲击 · 传说 · 凯旋\n技能　闪现 · 点燃\n加点　Q → W → E → Q → Q → R → Q → W → Q\n克制　寒冰射手 · 光辉女郎\n说明　离线样例，实际以客户端模式和返回数据为准。".into();
            self.desk.guide_icons = vec![
                ("核心装备".into(), vec![103046, 103031, 103072]),
                ("符文".into(), vec![408128, 408143, 409104, 409111]),
                ("技能".into(), vec![200004, 200014]),
                ("克制".into(), vec![22, 99]),
            ];
            return;
        }
        if !self.connected() || self.phase() != "ChampSelect" {
            self.build = "预览模式 · 对局中可查看推荐出装、加点和符文".into();
            return;
        }
        if !self.prefs.online {
            self.build = "在线英雄资料已关闭".into();
            return;
        }
        self.build = "正在读取攻略…".into();
        self.request_assets();
        let api = self.api.clone();
        let bus = self.bus.clone();
        let key = self.guide_seq;
        let (m, kiwi) = mode(&self.snap);
        let position = if m == "ranked" {
            match self
                .people
                .iter()
                .find(|x| x.id == api.owner)
                .map(|x| x.lane.as_str())
                .unwrap_or("")
            {
                "TOP" => "top",
                "JUNGLE" => "jungle",
                "BOTTOM" => "adc",
                "UTILITY" => "support",
                _ => "mid",
            }
        } else {
            "none"
        };
        tokio::spawn(async move {
            let extra = async {
                if !kiwi {
                    return (V::Null, V::Null);
                }
                let (a, b) = tokio::join!(
                    guide("augments".into(), "aram".into(), id as u32, "none".into()),
                    guide("labels".into(), "aram".into(), 0, "none".into())
                );
                (a.unwrap_or_default(), b.unwrap_or_default())
            };
            let (hero, items, perks, spells, (aug, labels)) = tokio::join!(
                guide("build".into(), m.into(), id as u32, position.into()),
                api.read("items", ""),
                api.read("perks", ""),
                api.read("spells", ""),
                extra
            );
            let h = hero.unwrap_or_default();
            let rune = &h["runes"][0];
            let mut ids = arr(&rune["primary_rune_ids"]).to_vec();
            ids.extend_from_slice(arr(&rune["secondary_rune_ids"]));
            let mut out = vec![];
            let mut groups = vec![];
            let item_names = names(&items.unwrap_or_default());
            let runes = V::Array(ids);
            for (name, kind) in [
                ("出门装", "starter_items"),
                ("鞋子", "boots"),
                ("核心装备", "core_items"),
                ("后期装备", "last_items"),
            ] {
                let data = &h[kind][0]["ids"];
                let line = list(data, &item_names);
                if !line.is_empty() {
                    out.push(format!("{name}　{line}"));
                    groups.push((name.to_owned(), asset_ids(data, 100000)))
                }
            }
            groups.push(("符文".to_owned(), asset_ids(&runes, 400000)));
            groups.push((
                "技能".to_owned(),
                asset_ids(&h["summoner_spells"][0]["ids"], 200000),
            ));
            for (title, line) in [
                ("符文", list(&runes, &names(&perks.unwrap_or_default()))),
                (
                    "技能",
                    list(
                        &h["summoner_spells"][0]["ids"],
                        &names(&spells.unwrap_or_default()),
                    ),
                ),
                (
                    "加点",
                    arr(&h["skills"][0]["order"])
                        .iter()
                        .take(9)
                        .map(text)
                        .collect::<Vec<_>>()
                        .join(" → "),
                ),
                ("强化", list(&aug, &names(&labels))),
            ] {
                if !line.is_empty() {
                    out.push(format!("{title}　{line}"))
                }
            }
            bus.post(move |s| {
                if api.ok() && key == s.guide_seq {
                    let counters = arr(&h["counters"])
                        .iter()
                        .take(4)
                        .filter_map(|a| a["champion_id"].as_i64().or_else(|| a["id"].as_i64()))
                        .map(|id| s.champion(id))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    if !counters.is_empty() {
                        groups.push((
                            "克制".into(),
                            arr(&h["counters"])
                                .iter()
                                .take(4)
                                .filter_map(|a| {
                                    a["champion_id"].as_i64().or_else(|| a["id"].as_i64())
                                })
                                .filter(|id| *id > 0 && *id < 100000)
                                .collect(),
                        ));
                        out.push(format!("克制　{counters}"))
                    }
                    if out.is_empty() {
                        out.push("暂无推荐，可点击英雄重试".into())
                    } else if kiwi {
                        out.push("出装参考普通大乱斗，强化取自海克斯模式".into())
                    } else if m == "ranked" {
                        out.push(format!("OP.GG 排位 · {position}"))
                    }
                    s.desk.guide_icons = groups;
                    s.guide_images();
                    s.build = out.join("\n");
                }
            })
        });
    }
}
