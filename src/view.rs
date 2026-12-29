use crate::{Data, Row, analysis::*, gameplay::*, state::State};
use slint::{Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;

pub(crate) fn model<T: Clone + 'static + PartialEq>(
    old: ModelRc<T>,
    new: Vec<T>,
    set: impl FnOnce(ModelRc<T>),
) {
    if old.row_count() != new.len() || !old.iter().eq(new.iter().cloned()) {
        set(ModelRc::new(VecModel::from(new)))
    }
}
#[derive(Default)]
pub struct Images {
    key: u32,
    cache: RefCell<HashMap<i64, Image>>,
}
impl Images {
    pub fn sync(&mut self, s: &State) {
        if self.key != s.api.key || self.cache.borrow().len() > s.icons.len() {
            self.key = s.api.key;
            self.cache.get_mut().clear()
        }
    }
    pub(crate) fn get(&self, s: &State, id: i64) -> Image {
        if let Some(buf) = s.icons.get(&id) {
            self.cache
                .borrow_mut()
                .entry(id)
                .or_insert_with(|| {
                    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                        buf, 52, 52,
                    ))
                })
                .clone()
        } else {
            Image::default()
        }
    }
}
pub(crate) fn tier(rank: &str) -> i32 {
    [
        "黑铁", "青铜", "白银", "黄金", "铂金", "翡翠", "钻石", "大师", "宗师", "王者",
    ]
    .iter()
    .position(|v| rank.starts_with(v))
    .map_or(0, |i| i as i32 + 1)
}
pub(crate) fn mark(s: &State, i: i64) -> slint::SharedString {
    if i == 0 {
        "?".into()
    } else {
        s.champion(i).chars().take(1).collect::<String>().into()
    }
}
pub fn main(d: &Data<'_>, s: &State, imgs: &Images) {
    d.set_tool_messages(
        s.page == 2 && (d.get_page() == 3 || (d.get_page() == 2 && d.get_tool_messages())),
    );
    d.set_page(s.page);
    crate::workspace::render(d, s, imgs);
    crate::dossier::live_detail(d, s, imgs);
    model(d.get_tag_options(), crate::tags::options(s), |v| {
        d.set_tag_options(v)
    });
    d.set_connected(s.connected());
    let (user_id, name) = if s.is_demo() {
        (300029, "风过河谷#2100".to_string())
    } else {
        (
            num(&s.snap["me"]["profileIconId"]) + 300000,
            label(&s.snap["me"]),
        )
    };
    d.set_account(Row {
        title: name.into(),
        pic: imgs.get(s, user_id),
        mark: "我".into(),
        ..Default::default()
    });
    #[cfg(test)]
    d.set_demo(s.is_demo() && !s.people.is_empty());
    d.set_notice(s.toast.clone().into());
    let name = label(&s.snap["me"]);
    d.set_user(if s.is_demo() && !s.people.is_empty() {
        "演示玩家".into()
    } else if name.is_empty() {
        "等待登录".into()
    } else {
        name.into()
    });
    d.set_stage(phase_name(s.phase()).into());
    d.set_mode(mode(&s.snap).into());
    d.set_accept(s.prefs.auto);
    d.set_popup(s.prefs.popup);
    d.set_route(s.prefs.route);
    let denied = yes(&s.snap["denied"]);
    d.set_headline(
        if denied {
            "客户端访问受限"
        } else if !s.connected() {
            "等待英雄联盟客户端"
        } else {
            phase_name(s.phase())
        }
        .into(),
    );
    d.set_intro(
        if denied {
            "请确认游戏和本程序使用同一 Windows 账户与相同权限。"
        } else if !s.connected() {
            "登录英雄联盟后自动连接。选人时查询可见队友的战绩，进入加载后再补查对手。"
        } else {
            "客户端提供玩家名单后，近期战绩和打野分析会显示在这里。"
        }
        .into(),
    );
    if s.page == 0 || s.page == 2 {
        crate::live::render(d, s, imgs);
    }
    match s.page {
        1 => crate::dossier::render(d, s, imgs),
        2 => {
            crate::messaging::render(d, s);
            d.set_preset(s.preset);
            d.set_side(s.side);
            d.set_sending(s.sending);
            d.set_interval(format!("{} ms", s.prefs.interval).into());
            if d.get_custom().as_str() != s.custom {
                d.set_custom(s.custom.clone().into())
            }
            let lines = s.lines();
            d.set_preview(if lines.is_empty() {
                "暂时没有可发送的内容".into()
            } else {
                lines.join("\n").into()
            });
        }
        3 => {
            let mut panels = vec![];
            for group in 0..3 {
                let mut rows = vec![];
                let mut count = 0;
                for (i, g) in s
                    .gifts
                    .iter()
                    .enumerate()
                    .filter(|(_, g)| crate::messaging::group(&g.source) == group)
                {
                    if g.enabled {
                        count += 1
                    }
                    let sub = if g.max > 0 {
                        format!("已选 {} / {}", g.selected.len(), g.max)
                    } else {
                        if group == 2 {
                            "领取本活动全部奖励".into()
                        } else {
                            "领取任务奖励".into()
                        }
                    };
                    rows.push(Row {
                        key: "-1".into(),
                        id: i as i32,
                        title: g.title.clone().into(),
                        on: g.enabled,
                        sub: sub.into(),
                        ..Default::default()
                    });
                    if g.enabled {
                        for (k, (id, name)) in g.choices.iter().enumerate() {
                            rows.push(Row {
                                key: k.to_string().into(),
                                id: i as i32,
                                title: name.clone().into(),
                                on: g.selected.contains(id),
                                side: true,
                                ..Default::default()
                            });
                        }
                    }
                }
                let row = Row {
                    id: group,
                    slot: count,
                    on: s.confirming && s.desk.reward_group == group,
                    title: ["奖励", "任务", "事件中心"][group as usize].into(),
                    sub: [
                        "找回尚未领取的物品，展开后按指定数量选择。",
                        "任务进度可能延迟，请确认后领取。",
                        "部分活动与普通奖励重复，选择其中一处领取即可。",
                    ][group as usize]
                        .into(),
                    ..Default::default()
                };
                let mut b = crate::Battle::default();
                b.r = row;
                b.list = ModelRc::new(VecModel::from(rows));
                panels.push(b);
            }
            model(d.get_reward_panels(), panels, |v| d.set_reward_panels(v));
            d.set_busy(s.claiming || s.reading);
            d.set_gift_log(s.gift_log.clone().into());
            d.set_gift_button(
                if s.confirming {
                    "再次确认领取"
                } else if s.claiming {
                    "提交中…"
                } else {
                    "领取所选"
                }
                .into(),
            )
        }
        4 => {
            let p = &s.prefs;
            let mut rows: Vec<_> = [
                ("自动接受对局", "auto", p.auto),
                ("组队阶段也查询可见玩家", "lobby", p.lobby),
                ("选人时切换到当前对局页", "route", p.route),
                ("选人时打开推荐与备战席", "popup", p.popup),
                ("联网查询英雄推荐 · OP.GG 和腾讯游戏", "online", p.online),
                ("启用全局快捷键", "hotkeys", p.shortcuts),
            ]
            .into_iter()
            .map(|(name, key, on)| Row {
                title: name.into(),
                key: key.into(),
                on,
                ..Default::default()
            })
            .collect();
            rows.insert(
                1,
                Row {
                    title: "接受延迟 · 点击切换 0 至 10 秒".into(),
                    sub: format!("{} 秒   ›", p.delay).into(),
                    ..Default::default()
                },
            );
            model(d.get_prefs(), rows, |v| d.set_prefs(v))
        }
        _ => {}
    }
}
pub fn selection(d: &Data<'_>, s: &State, imgs: &Images) {
    let b = &s.board;
    let w = &s.watch;
    let live = s.phase() == "ChampSelect" || s.is_demo() && b.enabled;
    let pool = b.enabled || !live;
    d.set_mode(if s.is_demo() {
        "离线演示".into()
    } else {
        mode(&s.snap).into()
    });
    d.set_live(live);
    d.set_public_pool(pool);
    let held = if live { b.held } else { 53 };
    d.set_held(held as i32);
    d.set_hand(s.champion(held).into());
    d.set_target(if !pool {
        "仅查看".into()
    } else if w.target > 0 {
        s.champion(w.target).into()
    } else {
        "未指定".into()
    });
    d.set_note(
        if !live {
            "离线预览 · 示例英雄，不会换人"
        } else if s.is_demo() && w.note.is_empty() && !w.paused {
            "点「抢」模拟换人，不会操作游戏"
        } else if !pool {
            "无公共备战席，仅提供英雄推荐"
        } else if w.paused {
            "已暂停本局换人"
        } else if !b.confirmed {
            "正在等候客户端返回本人席位，可重新读取"
        } else if b.held == 0 {
            "开局请自行选择英雄，可先设置目标"
        } else if !w.note.is_empty() {
            &w.note
        } else if s.prefs.wish_on {
            "按收藏顺序候抢，本局手选优先"
        } else {
            "点「抢」尝试换人，搜索可提前指定目标"
        }
        .into(),
    );
    d.set_paused(w.paused);
    d.set_list_on(s.prefs.wish_on);
    if d.get_search().as_str() != s.search_hero {
        d.set_search(s.search_hero.clone().into())
    }
    d.set_wishes(if pool && live {
        s.prefs
            .wishes
            .iter()
            .map(|&i| s.champion(i))
            .collect::<Vec<_>>()
            .join(" · ")
            .into()
    } else {
        "".into()
    });
    d.set_quick(s.prefs.quick);
    d.set_guide_id(s.build_id as i32);
    d.set_guide(if s.build_id > 0 {
        format!("{}   ·   英雄资料", s.champion(s.build_id)).into()
    } else {
        "".into()
    });
    let mut blocks = vec![];
    for text in s.build.lines() {
        let (name, value) = text.split_once('　').unwrap_or(("说明", text));
        let mut block = crate::Battle::default();
        block.r.title = name.into();
        block.r.sub = value.into();
        if let Some((_, ids)) = s.desk.guide_icons.iter().find(|g| g.0 == name) {
            let rows: Vec<Row> = ids
                .iter()
                .enumerate()
                .map(|(idx, &id)| Row {
                    pic: imgs.get(s, id),
                    mark: value
                        .split(" · ")
                        .nth(idx)
                        .unwrap_or("")
                        .chars()
                        .take(1)
                        .collect::<String>()
                        .into(),
                    ..Default::default()
                })
                .collect();
            block.kit = ModelRc::new(VecModel::from(rows));
        }
        blocks.push(block)
    }
    model(d.get_guide_blocks(), blocks, |v| d.set_guide_blocks(v));
    let q = &s.search_hero;
    let mut ids = if !live {
        vec![104, 112, 222, 22, 99, 16, 86, 1]
    } else if !q.is_empty() {
        s.champs
            .iter()
            .filter(|(i, (name, alias))| {
                name.to_lowercase().contains(q) || alias.contains(q) || i.to_string() == *q
            })
            .map(|(id, _)| *id)
            .collect()
    } else if pool {
        b.entries.clone()
    } else {
        let mut a = b.picks.clone();
        a.sort_by_key(|id| s.tiers.get(id).map_or(999, |x| x.0));
        a.truncate(28);
        a
    };
    if !q.is_empty() && !live {
        ids.retain(|&i| s.champion(i).contains(q) || i.to_string() == *q)
    }
    let rows = ids
        .into_iter()
        .take(60)
        .map(|i| {
            let mut hints = vec![];
            if live {
                if let Some((_, t)) = s.tiers.get(&i)
                    && !t.is_empty()
                {
                    hints.push(t.clone())
                }
                if let Some((_, n, w)) = s
                    .profiles
                    .get(&s.api.owner)
                    .and_then(|p| p.summary.popular.iter().find(|e| e.0 == i))
                {
                    hints.push(format!("我 {n} 场 {}", percent(*w as f64 / *n as f64)))
                }
            }
            Row {
                id: i as i32,
                title: s.champion(i).into(),
                mid: if w.pending == i {
                    "…"
                } else if held == i {
                    "持"
                } else if b.available(i) {
                    "抢"
                } else {
                    "等"
                }
                .into(),
                sub: if hints.is_empty() {
                    if live { "查看攻略" } else { "预览" }.into()
                } else {
                    hints.join(" · ").into()
                },
                ok: live && pool && held != i && w.pending == 0,
                on: i == w.target,
                side: s.prefs.wishes.contains(&i),
                mark: mark(s, i),
                pic: imgs.get(s, i),
                ..Default::default()
            }
        })
        .collect();
    model(d.get_picks(), rows, |v| d.set_picks(v))
}
