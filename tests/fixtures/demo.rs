//! Synthetic information for the offline demo. Never start the client in this mode.
use crate::{
    analysis::{Game, Jungle, summary},
    gameplay::Seat,
    profile::Profile,
    state::State,
};
pub fn populate(s: &mut State) {
    assert!(s.demo);
    s.page = 0;
    s.gifts = ["grants", "missions", "events"]
        .iter()
        .enumerate()
        .map(|(idx, src)| crate::profile::Reward {
            source: src.to_string(),
            id: format!("demo-{idx}"),
            title: [
                "可选奖励  ·  三选一",
                "每周任务  ·  参与对局",
                "活动中心  ·  阶段奖励",
            ][idx]
                .into(),
            choices: if idx == 0 {
                vec![
                    ("1".into(), "蓝色精萃".into()),
                    ("2".into(), "橙色精萃".into()),
                    ("3".into(), "英雄碎片".into()),
                ]
            } else {
                vec![]
            },
            max: usize::from(idx == 0),
            ..Default::default()
        })
        .collect();
    s.prefs.card_tags = crate::tags::ALL;
    s.notes
        .entry("sample0".into())
        .or_default()
        .insert("sample7".into(), "擅长中单，游走积极。".into());
    s.snap = serde_json::json!({"phase":"GameStart","mode":"CLASSIC","queueId":420});
    for (i, (name, h)) in [
        ("风过河谷", 104),
        ("星港", 86),
        ("向北行", 112),
        ("晨雾", 222),
        ("银河漫游", 16),
        ("半夏微凉", 64),
        ("薄荷海", 1),
        ("林间来信", 99),
        ("破晓", 22),
        ("海盐汽水", 53),
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("sample{i}");
        let jungle = i % 5 == 0;
        let mut p = Profile::new(format!("{name}#{}", 2100 + i * 7), i as u64);
        p.icon = 29;
        p.mastery = Some(vec![
            (h, 31, 357250),
            (51, 16, 188043),
            (21, 14, 107923),
            (22, 12, 91275),
            (99, 9, 70010),
        ]);
        p.records = [
            ("87 胜  63 负  ·  58%".into(), "翡翠 IV".into()),
            ("21 胜  19 负  ·  53%".into(), "铂金 II".into()),
        ];
        p.level = [317, 192, 506, 288, 137, 474, 233, 165, 399, 342][i];
        p.flex = [
            "黄金 I",
            "铂金 IV",
            "白银 II",
            "翡翠 IV",
            "钻石 IV",
            "翡翠 I",
            "黄金 III",
            "铂金 I",
            "黄金 II",
            "铂金 III",
        ][i]
            .to_string()
            + &format!(" · {} LP", 12 + i * 6);
        p.rank = format!(
            "{} · {} LP",
            [
                "铂金 II",
                "翡翠 III",
                "黄金 I",
                "钻石 IV",
                "翡翠 I",
                "钻石 III",
                "铂金 I",
                "翡翠 II",
                "黄金 I",
                "铂金 III"
            ][i],
            13 + i * 5
        );
        p.games = (0..50i64)
            .map(|k| {
                let t = k * 7 + i as i64 * 13;
                let mut a = Jungle {
                    n: 1,
                    first: 1,
                    total: 2,
                    obj: [1, 0, 0, 1],
                    times: [430., 0., 0., 1250.],
                    time_n: [1, 0, 0, 1],
                    ..Default::default()
                };
                a.total = 1;
                a.first = (k % 3 != 1) as i64;
                a.observed = 14;
                a.measured = [1, 1];
                a.trackable = 1;
                let start = if k % 3 == 0 { 240 } else { 180 };
                a.clear = Some((start, start + 60));
                a.opening = Some(usize::from(k % 4 == 0));
                a.routes[usize::from(k % 4 == 0)] = 1;
                a.invade = [(k % 6 == 0) as i64, (k % 5 == 1) as i64];
                a.contests = (k % 4 == 1) as i64;
                a.joined[0] = (k % 6 != 2) as i64;
                a.times[0] = 351. + (t % 96) as f64;
                a.time_n[1] = (k % 4 != 0) as i64;
                a.times[1] = a.time_n[1] as f64 * (480. + (t % 61) as f64);
                a.obj[1] = a.time_n[1] * 2;
                let lane = [2, 1, 2, 0, 2, 2, 1, 0, 2, 1][(k % 10) as usize];
                if k % 10 != 9 {
                    let time = 156 + ((k * 17) % 104);
                    let (x, y) = [(1800, 11000), (7350, 7100), (11500, 1900)][lane];
                    a.first_lane.push(time);
                    a.first_support = Some(k%5 != 2);
                    a.takedowns.push((time, lane, x + t * 9, y + t * 4));
                    a.points.push((x + t * 9, y + t * 4, 0));
                    a.ganks[lane] = 1;
                }
                a.camp[(k % 2) as usize][if k % 3 == 0 { 1 } else { 0 }] = 1;
                a.zones[(t % 3) as usize] = 1;

                a.early = [(t % 4 == 0) as i64, (t % 2 == 0) as i64];
                for j in 1..=14i64 {
                    a.points.push((
                        (j * 1751 + t * 871 + 61 * j * t) % 13700 + 720,
                        (j * 1171 + t * 313 + 31 * t * t) % 13100 + 690,
                        j as usize,
                    ))
                }
                Game {
                    history_rank:0,
                    id: if i == 1 && k == 6 {
                        10006
                    } else if i == 9 && k < 5 {
                        10400 + k
                    } else {
                        10000 + i as i64 * 50 + k
                    },
                    facts: crate::facts::Facts {
                        created: 1798356600000
                            - (k * 617 + ((i as i64 * 47 + k * 23) % 190)) * 60000,
                        flash: if (i == 1 || i == 7) && k < 9 {
                            [false, true]
                        } else {
                            [true, false]
                        },
                        position: if k % 6 == 1 {
                            [1, 2, 4, 3, 4][i % 5]
                        } else {
                            [2, 1, 3, 4, 5][i % 5]
                        },
                        shares: Some(
                            [
                                [0.19, 0.25, 0.21, 0.20],
                                [0.24, 0.28, 0.23, 0.22],
                                [0.27, 0.13, 0.22, 0.24],
                                [0.23, 0.15, 0.22, 0.28],
                                [0.07, 0.19, 0.12, 0.06],
                            ][i % 5],
                        ),
                        pings: Some(((t + 5 * i as i64) % 7) as f64 + (i % 3) as f64 * 0.4),
                        solo: Some(if i % 5 == 4 {
                            0.
                        } else {
                            ((k + i as i64) % (2 + (i % 4) as i64)) as f64
                        }),
                        conversion: 1.5 + i as f64 * 0.109 + (k % 5) as f64 * 0.05,
                        kill_ratio: Some(if i == 4 {
                            0.42
                        } else if i == 8 {
                            1.48
                        } else {
                            1.
                        }),
                        early: if !jungle && k < 20 {
                            Some(if i == 1 {
                                (k % 2) as i64
                            } else if i == 6 {
                                1 + k % 3
                            } else {
                                1
                            })
                        } else {
                            None
                        },
                        score: [
                            0.45,
                            0.25,
                            0.15,
                            0.3,
                            0.4,
                            0.45,
                            0.05 + (i % 5) as f64 * 0.32,
                        ],
                        ..Default::default()
                    },
                    bans: if i < 5 {
                        vec![16, 86, 21]
                    } else {
                        vec![53, 112, 104]
                    },
                    map: 11,
                    version: "离线样例".into(),
                    objectives: "塔 7    龙 3    男爵 1".into(),
                    extras: [
                        Some(t * 230),
                        Some(t * 24),
                        Some(300 + t),
                        Some(t * 68),
                        Some(t * 4),
                        Some(k % 4),
                        Some(1),
                        Some(6),
                        Some(9),
                    ],
                    created: crate::workspace::now_ms() - k * 3_600_000 * 5,
                    played: crate::analysis::local_match_time(
                        1798356600000 - (k * 617 + ((i as i64 * 47 + k * 23) % 190)) * 60000,
                    ),
                    cs_per_min: if i % 5 == 4 {
                        0.8 + (k % 5) as f64 * 0.14
                    } else {
                        5.6 + (t % 21) as f64 * 0.14
                    },
                    vision: Some(
                        (if i % 5 == 4 { 54 } else { 12 } + (t * 7) % 19 + ((i * 7) % 11) as i64)
                            as f64,
                    ),
                    neutral: false,
                    queue: if k % 5 == 2 { 440 } else { 420 },
                    hero: if k % 5 == 0 {
                        h
                    } else if jungle {
                        [64, 104, 112, 86, 64, 104, 1, 21, 64, 53, 86, 16]
                            [(k + i as i64) as usize % 12]
                    } else {
                        [1, 22, 112, 21, 51, 222, 86, 99, 53, 16]
                            [((k * 3 + i as i64) % 10) as usize]
                    },
                    kit: crate::query::Kit {
                        name: p.name.clone(),
                        level: 13 + k % 6,
                        taken: 12522 + t * 78,
                        multi: if k % 5 == 1 { 3 } else { 0 },
                        items: match i % 5 {
                            2 | 4 => [3020, 3089, 3157, 3135, 0, 0, 3340],
                            _ if k % 3 == 0 => [3006, 3142, 3071, 3036, 0, 0, 3364],
                            _ => [3006, 3031, 3046, 3036, 3072, 0, 3340],
                        },
                        spells: [4, if jungle { 11 } else { 14 }],
                        runes: [8128, 8000],
                        runepage: [8100, 8000, 8128, 8143, 8137, 8135, 9111, 9104],
                        ..Default::default()
                    },
                    roster: Vec::new(),
                    team: if k % 2 == 0 { 100 } else { 200 },
                    pid: 1,
                    win: if k < 4 && i == 2 {
                        true
                    } else if k < 3 && i == 8 {
                        false
                    } else {
                        (k * 5 + i as i64 * 19 + k * k * 7) % 31 < 14 + (i % 5) as i64
                    },
                    valid: true,
                    kills: 1 + (t * 13 + k) % 15,
                    deaths: 1 + (t * 3 + k * k) % 11,
                    assists: 2 + (k * 5 + t) % 16,
                    seconds: 1250 + (t * 37) % 1080,
                    kp: 0.41 + ((i * 7) % 19) as f64 * 0.011 + (t % 11) as f64 * 0.016,
                    full: true,
                    base: 2.05 + (i % 5) as f64 * 0.32,
                    jungler: jungle && k < 20,
                    detailed: jungle && k < 20,
                    damage: 14716 + (t * 777) % 24000,
                    gold: 10007 + (t * 289) % 6200,
                    analysis: (jungle && k < 20).then_some(a),
                }
            })
            .collect();
        p.summary = summary(p.games.iter());
        p.loading = false;
        s.profiles.insert(id.clone(), p);
        s.people.push(Seat {
            id,
            name: name.into(),
            lane: ["JUNGLE", "TOP", "MIDDLE", "BOTTOM", "UTILITY"][i % 5].into(),
            hero: h,
            enemy: i >= 5,
            spells: [4, if jungle { 11 } else { 14 }],
        });
    }
    s.focus = "sample0".into();
    let mut ids = vec![104, 112, 222, 22, 99, 16, 86, 1];
    s.board.entries = ids.clone();
    ids.push(53);
    s.board.picks = ids.clone();
    s.board.enabled = true;
    s.board.open = true;
    s.board.confirmed = true;
    s.board.held = 53;
    for id in ids {
        let name = s.champion(id);
        s.champs.insert(id, (name, String::new()));
    }
}
