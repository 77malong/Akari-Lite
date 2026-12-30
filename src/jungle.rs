//! Evidence from completed Summoner's Rift games. No live position reads.
use crate::analysis::{Game, Jungle, arr, num, text};
use serde_json::Value as V;

#[path = "clear.rs"]
pub mod clear;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Area {
    Lane(usize),
    Woods(usize),
    River,
    Pit,
    Base,
    Other,
}
pub const CAMPS: [(i64, i64); 8] = [
    (3830, 7880),
    (3800, 6440),
    (7760, 4010),
    (6970, 5460),
    (10990, 7000),
    (11020, 8440),
    (7060, 10870),
    (7850, 9420),
];
fn dist(x: i64, y: i64, c: (i64, i64)) -> i64 {
    (x - c.0).pow(2) + (y - c.1).pow(2)
}
pub fn area(x: i64, y: i64) -> Area {
    use Area::*;
    if !(1..=15000).contains(&x) || !(1..=15000).contains(&y) {
        return Other;
    }
    let s = x + y;
    if s < 5100 || s > 24700 {
        return Base;
    }
    if dist(x, y, (5000, 10450)) < 1050 * 1050 || dist(x, y, (9860, 4400)) < 1050 * 1050 {
        return Pit;
    }
    if (x < 2320 && y > 5100) || (y > 12600 && x < 9750) || (x < 2900 && y > 11900) {
        return Lane(0);
    }
    if (y < 2320 && x > 5100) || (x > 12600 && y < 9750) || (y < 2900 && x > 11900) {
        return Lane(2);
    }
    if (x - y).abs() <= 1350 && (5700..=24100).contains(&s) {
        return Lane(1);
    }
    if (s - 14900).abs() < 1100 {
        return River;
    }
    if (x - y).abs() < 1690 || x.min(y) < 2260 || x.max(y) > 12700 {
        return Other;
    }
    Woods(usize::from(s > 14900))
}
fn coords(v: &V) -> Option<(i64, i64)> {
    let (x, y) = (v["x"].as_i64()?, v["y"].as_i64()?);
    ((1..=15000).contains(&x) && (1..=15000).contains(&y)).then_some((x, y))
}
fn nearest(x: i64, y: i64) -> Option<usize> {
    let (mut first, mut second, mut best) = (i64::MAX, i64::MAX, 0);
    for (i, &c) in CAMPS.iter().enumerate() {
        let d = dist(x, y, c);
        if d < first {
            second = first;
            first = d;
            best = i
        } else if d < second {
            second = d
        }
    }
    (first <= 1100 * 1100 && 3 * first < 2 * second).then_some(best)
}
#[derive(Clone, Copy, Default)]
struct Mark {
    pos: Option<(i64, i64)>,
    farm: i64,
    xp: i64,
    level: i64,
    damage: Option<i64>,
}
impl Mark {
    fn side(self) -> Option<usize> {
        let (x, y) = self.pos?;
        if matches!(area(x, y), Area::Base | Area::Other | Area::Lane(1)) {
            return None;
        }
        Some(usize::from(x > y))
    }
    fn grew(self, prev: Self) -> bool {
        self.farm > prev.farm && (self.xp > prev.xp || self.level > prev.level)
    }
}
fn track(j: &mut Jungle, m: [Mark; 4], side: usize, death: i64) {
    if !j.covers(4) || m.iter().filter(|p| p.pos.is_some()).count() < 3 {
        return;
    }
    j.trackable = 1;
    for (i, p) in m.iter().enumerate() {
        if let Some((x, y)) = p.pos
            && area(x, y) == Area::Woods(1 - side)
            && (i == 0 || p.grew(m[i - 1]) || j.contests != 0)
        {
            j.invade[usize::from(x > y)] = 1;
        }
    }
    let Some((x, y)) = m[0].pos else { return };
    // A lone 1:00 ward or an early death is insufficient to identify the start.
    if !matches!(area(x, y), Area::Woods(_)) || death <= 120 || !m[1].grew(m[0]) {
        return;
    }
    let Some(from) = m[0].side() else { return };
    if m[1].side().is_some_and(|s| s != from) {
        return;
    }
    j.opening = Some(from);
    if let Some(c) = nearest(x, y) {
        j.camp[side + 2 * usize::from(c / 4 != side)][c % 4] = 1
    }
    // Only a sampled direction, never claim a complete camp sequence.
    for i in [2, 3] {
        if death <= (i + 1) as i64 * 60 || m[i].pos.is_some_and(|(x, y)| area(x, y) == Area::Base) {
            break;
        }
        if m[i].grew(m[1])
            && let Some(to) = m[i].side()
        {
            j.routes[from + 2 * usize::from(from == to)] = 1;
            break;
        }
    }
}

fn shared_kill(event: &V, pid: i64, killer: i64) -> Option<bool> {
    let other = |id: i64| (1..=10).contains(&id) && id != pid && (id <= 5) == (pid <= 5);
    let assists = &event["assistingParticipantIds"];
    if other(killer) || arr(assists).iter().any(|a| other(num(a))) {
        return Some(true);
    }
    // An absent or malformed list must not be counted as a solo kill.
    (killer == pid && assists.as_array().is_some_and(Vec::is_empty)).then_some(false)
}

pub fn analyze_time(g: &Game, t: &V) -> Option<Jungle> {
    if !g.valid || !g.jungler || !matches!(g.team, 100 | 200) || !(1..=10).contains(&g.pid) {
        return None;
    }
    let mut j = Jungle {
        n: 1,
        ..Default::default()
    };
    let pid = g.pid.to_string();
    let side = usize::from(g.team == 200);
    let mut m = [Mark::default(); 4];
    let mut farm = [None; 14];
    let mut first_ms = i64::MAX;
    let mut death = i64::MAX;
    let mut first_objective = [false; 4];
    for f in arr(&t["frames"]) {
        let p = &f["participantFrames"][&pid];
        if let Some(ts) = f["timestamp"].as_i64()
            && (45000..=855000).contains(&ts)
            && p.is_object()
        {
            let minute = ((ts + 30000) / 60000) as usize;
            let bit = 1u16 << (minute - 1);
            if (ts - minute as i64 * 60000).abs() <= 15000 && j.coverage & bit == 0 {
                j.coverage |= bit;
                j.observed = j.observed.max(minute);
                farm[minute - 1] = p["jungleMinionsKilled"].as_i64();
                let pos = coords(&p["position"]);
                if let Some((x, y)) = pos {
                    j.points.push((x, y, minute));
                    if let Area::Lane(i) = area(x, y) {
                        j.zones[i] += 1
                    }
                }
                if minute <= 4 {
                    m[minute - 1] = Mark {
                        pos,
                        farm: num(&p["jungleMinionsKilled"]),
                        xp: num(&p["xp"]),
                        level: num(&p["level"]),
                        damage: p["damageStats"]["totalDamageDoneToChampions"].as_i64(),
                    };
                }
            }
        }
        for e in arr(&f["events"]) {
            let Some(ms) = e["timestamp"].as_i64().filter(|t| *t > 0) else {
                continue;
            };
            let sec = ms / 1000;
            let killer = num(&e["killerId"]);
            let assists = arr(&e["assistingParticipantIds"]);
            let involved = killer == g.pid || assists.iter().any(|a| *a == g.pid);
            if e["type"] == "CHAMPION_KILL" && ms <= 840000 {
                if e["victimId"] == g.pid {
                    death = death.min(sec)
                }
                if !involved {
                    continue;
                }
                if ms <= 240000 {
                    j.early[usize::from(ms > 180000)] = 1
                }
                let Some((x, y)) = coords(&e["position"]) else {
                    continue;
                };
                if ms < 90000 {
                    continue;
                }
                match area(x, y) {
                    Area::Lane(i) => {
                        j.ganks[i] += 1;
                        if ms < first_ms {
                            first_ms = ms;
                            j.first_support = shared_kill(e, g.pid, killer);
                        }
                        j.takedowns.push((ms, i, x, y));
                        j.points.push((x, y, 0));
                    }
                    Area::Woods(_) | Area::Pit | Area::River if ms <= 240000 => j.contests = 1,
                    _ => {}
                }
            } else if e["type"] == "ELITE_MONSTER_KILL" {
                let k = match text(&e["monsterType"]) {
                    "DRAGON" => 0,
                    "HORDE" => 1,
                    "RIFTHERALD" => 2,
                    "BARON_NASHOR" => 3,
                    _ => continue,
                };
                let team = match num(&e["killerTeamId"]) {
                    n @ (100 | 200) => n,
                    _ if (1..=10).contains(&killer) => {
                        if killer <= 5 {
                            100
                        } else {
                            200
                        }
                    }
                    _ => continue,
                };
                if k == 0 && !first_objective[k] {
                    j.total = 1;
                    j.first = i64::from(team == g.team)
                }
                first_objective[k] = true;
                if team != g.team {
                    continue;
                }
                if k == 0 && killer == g.pid && assists.is_empty() {
                    j.solo += 1
                }
                j.obj[k] += 1;
                // Count actual participation in the team's first take, not any subsequent one.
                if j.time_n[k] == 0 {
                    j.times[k] = ms as f64 / 1000.;
                    j.time_n[k] = 1;
                    j.joined[k] = i64::from(involved)
                }
            }
        }
    }
    if !j.covers(4) {
        return None;
    }
    j.measured = [1, 1];
    clear::observe(&mut j, farm);
    j.takedowns.sort_unstable_by_key(|e| e.0);
    for e in &mut j.takedowns {
        e.0 /= 1000;
    }
    if let Some(e) = j.takedowns.first() {
        j.first_lane.push(e.0)
    }
    if m[3].damage.is_some_and(|n| n > 0) && j.early == [0, 0] {
        j.contact = 1
    }
    track(&mut j, m, side, death);
    Some(j)
}
