// Test-only snapshot of 20c328b, src/analysis.rs and src/scouting.rs.
// League Akari / Hanxven (MIT, vendor/AKARI-LICENSE).
use crate::analysis::*;
use serde_json::Value as V;
fn zone(x: i64, y: i64, lane: bool) -> Option<usize> {
    if x < 5000 && y > 9000 {
        return Some(0);
    }
    if x > 9000 && y < 5000 {
        return Some(2);
    }
    let diff = (y - x).abs();
    if lane {
        return (diff < 4000 && x + y > 6000 && x + y < 24000).then_some(1);
    }
    Some(if diff <= 3500 {
        1
    } else if y > x {
        0
    } else {
        2
    })
}
fn start(x: i64, y: i64) -> usize {
    [
        (3830, 7880),
        (3800, 6440),
        (7760, 4010),
        (6970, 5460),
        (10990, 7000),
        (11020, 8440),
        (7060, 10870),
        (7850, 9420),
    ]
    .iter()
    .enumerate()
    .min_by_key(|(_, (a, b))| (x - a).pow(2) + (y - b).pow(2))
    .unwrap()
    .0
}
pub fn analyze_time(g: &Game, t: &V) -> Option<Jungle> {
    let frames = arr(&t["frames"]);
    if !g.valid || !g.jungler || frames.is_empty() {
        return None;
    }
    let mut j = Jungle {
        n: 1,
        ..Default::default()
    };
    let pid = g.pid.to_string();
    let player = |i: usize| &t["frames"][i]["participantFrames"][&pid];
    let mut early = [false; 2];
    for (i, f) in frames.iter().enumerate() {
        if i <= 14 && player(i).is_object() {
            j.observed = i;
        }
        if (1..=14).contains(&i) && player(i)["position"].is_object() {
            let pos = &player(i)["position"];
            let (x, y) = (num(&pos["x"]), num(&pos["y"]));
            j.points.push((x, y, i));
            j.zones[zone(x, y, false).unwrap()] += 1;
            if i == 1 {
                let c = start(x, y);
                let side = usize::from(g.team == 200);
                let invade = usize::from(c / 4 != side);
                j.camp[side + 2 * invade][c % 4] += 1
            }
        }
        for e in arr(&f["events"]) {
            let stamp = num(&e["timestamp"]);
            let killer = num(&e["killerId"]);
            let assists = arr(&e["assistingParticipantIds"]);
            if e["type"] == "CHAMPION_KILL"
                && stamp <= 840000
                && (killer == g.pid || assists.iter().any(|id| *id == g.pid))
            {
                let x = num(&e["position"]["x"]);
                let y = num(&e["position"]["y"]);
                j.zones[zone(x, y, false).unwrap()] += 5;
                if let Some(lane) = zone(x, y, true) {
                    j.ganks[lane] += 1;
                    j.points.push((x, y, 0));
                    if stamp >= 90000 {
                        j.takedowns.push((stamp / 1000, lane, x, y));
                    }
                    if stamp >= 90000 && j.first_lane.is_empty() {
                        j.first_lane.push(stamp / 1000)
                    }
                }
                if stamp <= 240000 {
                    early[usize::from(stamp > 180000)] = true
                }
            }
            if e["type"] == "ELITE_MONSTER_KILL" {
                let our = e["killerTeamId"]
                    .as_i64()
                    .unwrap_or(if (1..=5).contains(&killer) { 100 } else { 200 })
                    == g.team;
                let k = match text(&e["monsterType"]) {
                    "DRAGON" => 0,
                    "HORDE" => 1,
                    "RIFTHERALD" => 2,
                    "BARON_NASHOR" => 3,
                    _ => continue,
                };
                if k == 0 && j.total == 0 {
                    j.total = 1;
                    j.first = i64::from(our)
                }
                if our {
                    if k == 0 && killer == g.pid && assists.is_empty() {
                        j.solo += 1
                    }
                    j.obj[k] += 1;
                    if j.time_n[k] == 0 {
                        j.times[k] = stamp as f64 / 1000.;
                        j.time_n[k] = 1
                    }
                }
            }
        }
    }
    if !player(3).is_null() {
        let a = player(3);
        let b = player(4);
        let cs = num(&a["minionsKilled"]) + num(&a["jungleMinionsKilled"]);
        let at3 = a["damageStats"]["totalDamageDoneToChampions"].as_i64();
        let at4 = b["damageStats"]["totalDamageDoneToChampions"].as_i64();
        j.early[0] = i64::from(
            (12..20).contains(&cs) && a["level"] == 3 && at3.map(|v| v > 0).unwrap_or(early[0]),
        );
        j.early[1] = i64::from(!b.is_null() && (early[1] || at4.unwrap_or(0) > at3.unwrap_or(0)));
    }
    Some(j)
}
pub fn range(t: &[i64]) -> Option<(i64, i64)> {
    if t.len() < 3 {
        return None;
    }
    let mut times = t.to_vec();
    times.sort_unstable();
    Some((
        times[(times.len() - 1) / 4],
        times[(3 * (times.len() - 1)).div_ceil(4)],
    ))
}
#[allow(dead_code)]
pub(crate) fn window(v: &[i64]) -> String {
    range(v)
        .map(|(a, b)| format!("{}–{}", duration(a), duration(b)))
        .unwrap_or_else(|| "不足 3 场".into())
}
pub fn leader(n: [usize; 3]) -> Option<usize> {
    let max = *n.iter().max()?;
    if max < 3 || n.iter().filter(|&&k| k == max).count() != 1 {
        return None;
    }
    n.iter().position(|&k| k == max)
}
