//! Additional live-card inputs. Missing optional LCU fields are distinct from zero.
use crate::analysis::*;
use serde_json::Value as V;

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub created: i64,
    pub flash: [bool; 2],
    pub position: i32,
    pub shares: Option<[f64; 4]>, // champion damage, damage taken, gold and CS
    pub conversion: f64,
    pub kill_ratio: Option<f64>,
    pub pings: Option<f64>,
    pub solo: Option<f64>,
    pub lanes: bool,
    pub enemy_jg: Vec<i64>,
    pub early: Option<i64>,
    pub score: [f64; 7],
    pub placement: i64,
}
pub fn position(s: &str) -> i32 {
    match s.to_ascii_uppercase().as_str() {
        "TOP" => 1,
        "JUNGLE" => 2,
        "MID" | "MIDDLE" => 3,
        "BOT" | "BOTTOM" | "ADC" => 4,
        "SUPPORT" | "UTILITY" => 5,
        _ => 0,
    }
}
pub const POSITIONS: [&str; 6] = ["全部分路", "上路", "打野", "中路", "下路", "辅助"];
fn role(p: &V) -> i32 {
    let line = &p["timeline"];
    if line["role"] == "DUO_SUPPORT" || line["role"] == "SUPPORT" {
        return 5;
    }
    [&p["teamPosition"], &p["individualPosition"], &line["lane"]]
        .iter()
        .map(|v| position(text(v)))
        .find(|&i| i > 0)
        .unwrap_or(0)
}
fn smite(p: &V) -> bool {
    p["spell1Id"] == 11 || p["spell2Id"] == 11
}
pub fn read(g: &V, p: &V, total: impl Fn(&str) -> f64, full: bool, score: [f64; 7]) -> Facts {
    let s = &p["stats"];
    let value = |k: &str| s[k].as_f64().unwrap_or(0.);
    let divide = |n: f64, d: f64| if d == 0. { n } else { n / d };
    let dmg = "totalDamageDealtToChampions";
    let cs = ["totalMinionsKilled", "neutralMinionsKilled"];
    let share = |k: &str| divide(value(k), total(k));
    let shares = full.then(|| {
        [
            share(dmg),
            share("totalDamageTaken"),
            share("goldEarned"),
            divide(value(cs[0]) + value(cs[1]), total(cs[0]) + total(cs[1])),
        ]
    });
    let kill_ratio = if !full {
        None
    } else if total("kills") == 0. || total(dmg) == 0. {
        Some(1.)
    } else if value(dmg) > 0. {
        Some(share("kills") / share(dmg))
    } else {
        None
    };
    let position = role(p);
    let lanes = g["mapId"] == 11
        && g["gameType"] == "MATCHED_GAME"
        && g["gameMode"] == "CLASSIC"
        // An LCU timeline can label several roamers as JUNGLE. Only use a real
        // team assignment or Smite, as in the V6 LCU adapter.
        && p["teamPosition"]!="JUNGLE"
        && !smite(p);
    let mut enemy_jg = vec![];
    if lanes {
        let enemies = || {
            arr(&g["participants"])
                .iter()
                .filter(|x| x["teamId"] != p["teamId"])
        };
        enemy_jg = enemies()
            .filter(|x| x["teamPosition"] == "JUNGLE")
            .map(|x| num(&x["participantId"]))
            .filter(|&i| i > 0)
            .collect();
        if enemy_jg.is_empty() {
            enemy_jg = enemies()
                .filter(|x| smite(x))
                .map(|x| num(&x["participantId"]))
                .filter(|&i| i > 0)
                .collect()
        }
    }
    Facts {
        created: num(&g["gameCreation"]),
        flash: [p["spell1Id"] == 4, p["spell2Id"] == 4],
        position,
        shares,
        conversion: divide(value(dmg), value("goldEarned")),
        kill_ratio,
        pings: [
            &p["enemyMissingPings"],
            &s["enemyMissingPings"],
            &s["pings"]["enemyMissingPings"],
        ]
        .iter()
        .find_map(|v| v.as_f64()),
        solo: [
            &p["challenges"]["soloKills"],
            &s["challenges"]["soloKills"],
            &s["soloKills"],
        ]
        .iter()
        .find_map(|v| v.as_f64()),
        lanes,
        enemy_jg,
        early: None,
        score,
        placement: num(&s["subteamPlacement"]).max(num(&s["placement"])),
    }
}

pub fn timeline(g: &mut Game, t: &V) {
    let frames = arr(&t["frames"]);
    if frames.is_empty() {
        return;
    }
    let enemies = &g.facts.enemy_jg;
    if !g.facts.lanes || enemies.is_empty() {
        return;
    }
    g.facts.early = Some(
        frames
            .iter()
            .flat_map(|f| arr(&f["events"]))
            .filter(|e| {
                e["type"] == "CHAMPION_KILL"
                    && num(&e["victimId"]) == g.pid
                    && e["timestamp"]
                        .as_i64()
                        .is_some_and(|t| (0..=900000).contains(&t))
                    && (enemies.contains(&num(&e["killerId"]))
                        || arr(&e["assistingParticipantIds"])
                            .iter()
                            .any(|a| enemies.contains(&num(a))))
            })
            .count() as i64,
    );
}

#[derive(Default, Debug)]
pub struct Metrics {
    pub n: usize,
    pub streak: i32,
    pub flash: [usize; 2],
    pub positions: [usize; 6],
    pub shares: [f64; 4],
    pub teams: usize,
    pub cs: f64,
    pub conversion: f64,
    pub solo: Option<f64>,
    pub pings: Option<f64>,
    pub vision: Option<f64>,
    pub efficiency: Option<f64>,
    pub early: Option<f64>,
    pub early_n: usize,
    pub kda: [f64; 3],
    pub score: [f64; 9],
    pub arena: [usize; 3],
}
impl Metrics {
    pub fn calculate(games: &[Game], a: &Summary) -> Self {
        let mut m = Metrics::default();
        let mut pings = Some(0.);
        let mut solo = Some(0.);
        let mut vn = 0;
        let mut kn = 0;
        for g in games.iter().filter(|g| g.valid) {
            let f = &g.facts;
            if m.streak.unsigned_abs() as usize == m.n && (m.n == 0 || (m.streak > 0) == g.win) {
                m.streak += if g.win { 1 } else { -1 };
            }
            m.n += 1;
            if matches!(g.queue, 1700 | 1750) {
                m.arena[0] += 1;
                m.arena[1] += usize::from(g.win);
                m.arena[2] += usize::from(f.placement == 1)
            }
            for i in 0..2 {
                m.flash[i] += usize::from(f.flash[i])
            }
            m.positions[f.position.clamp(0, 5) as usize] += 1;
            if let Some(values) = f.shares {
                m.teams += 1;
                for (total, v) in m.shares.iter_mut().zip(values) {
                    *total += v
                }
            }
            m.cs += g.cs_per_min;
            m.conversion += f.conversion;
            solo = solo.zip(f.solo).map(|(a, b)| a + b);
            pings = pings.zip(f.pings).map(|(a, b)| a + b);
            if let Some(v) = g.vision {
                vn += 1;
                *m.vision.get_or_insert(0.) += v
            }
            if let Some(v) = f.kill_ratio {
                kn += 1;
                *m.efficiency.get_or_insert(0.) += v
            }
            if let Some(v) = f.early {
                m.early_n += 1;
                *m.early.get_or_insert(0.) += v as f64
            }
            for (k, v) in m.kda.iter_mut().zip([g.kills, g.deaths, g.assists]) {
                *k += v as f64
            }
            for (k, v) in m.score[2..].iter_mut().zip(f.score) {
                *k += v
            }
        }
        if m.n > 0 {
            let n = m.n as f64;
            m.cs /= n;
            m.conversion /= n;
            m.pings = pings.map(|v| v / n);
            m.solo = solo.map(|v| v / n);
            m.vision = m.vision.map(|v| v / vn as f64);
            m.efficiency = m.efficiency.map(|v| v / kn as f64);
            m.early = m.early.map(|v| v / m.early_n as f64);
            m.shares = m.shares.map(|v| v / m.teams.max(1) as f64);
            m.kda = m.kda.map(|v| v / n);
            m.score = m.score.map(|v| v / n);
            m.score[0] = ((a.kda - 2.).max(0.).sqrt() * 3. / 7.).min(1.);
            m.score[1] = ((a.wr - 0.5) * 2.).clamp(0., 1.);
        }
        m
    }
}
