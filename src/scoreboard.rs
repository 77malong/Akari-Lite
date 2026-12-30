//! Only ephemeral scoreboard counts and announced event times. No raw
//! responses, identifiers or names leave this polling pass.
use super::{END, seconds};
use crate::{
    analysis::{arr, text},
    context::Signals,
    gameplay::{Seat, active_jungler, team_for},
    state::State,
};
use serde_json::Value as V;

#[derive(Clone, Copy)]
pub(super) struct Line {
    hero: i64,
    data: Signals,
}

fn team(p: &V) -> Option<i64> {
    match text(&p["team"]) {
        "ORDER" => Some(100),
        "CHAOS" => Some(200),
        _ => None,
    }
}

fn side(team: i64) -> Option<usize> {
    match team {
        100 => Some(0),
        200 => Some(1),
        _ => None,
    }
}

fn jungler(s: &State, team: i64) -> Option<&Seat> {
    let mut rows = s
        .people
        .iter()
        .filter(|p| active_jungler(&s.snap, p) && team_for(&s.snap, &p.id) == team);
    let first = rows.next()?;
    (first.hero > 0 && rows.next().is_none()).then_some(first)
}

pub fn context(s: &State, seat: &Seat) -> Option<Signals> {
    if !s.prefs.live_context || seconds(s)? >= END || !active_jungler(&s.snap, seat) {
        return None;
    }
    let team = team_for(&s.snap, &seat.id);
    let line = s.clock.scores[side(team)?]?;
    (line.hero == seat.hero && jungler(s, team)?.id == seat.id).then_some(line.data)
}

#[cfg(test)]
pub fn inject_context(s: &mut State, team: i64, sig: Signals) {
    assert!(s.is_demo());
    let hero = jungler(s, team)
        .expect("one demo jungler on this team")
        .hero;
    s.clock.scores[side(team).unwrap()] = Some(Line { hero, data: sig });
}

// The scoreboard's position is an assigned role, never a map coordinate.
// Resolve a unique champion on the correct side, falling back to a full
// Riot ID or a unique JUNGLE assignment only if metadata is unavailable.
fn resolve<'a>(s: &State, roster: &'a [V], side: i64, seat: &Seat) -> Option<&'a V> {
    let meta = s.champs.get(&seat.hero);
    let mut result = None;
    let mut best = 0;
    for p in roster.iter().filter(|p| team(p) == Some(side)) {
        let name = text(&p["riotId"]);
        let tagged = seat.name.contains('#') && name.contains('#');
        let alias = text(&p["rawChampionName"]).strip_prefix("game_character_displayname_");
        let hero = if let Some(id) = p["championId"].as_i64().filter(|n| *n > 0) {
            Some(id == seat.hero)
        } else if let (Some((_, expected)), Some(actual)) = (meta, alias)
            && !actual.is_empty()
            && !expected.is_empty()
        {
            Some(actual.eq_ignore_ascii_case(expected))
        } else {
            meta.and_then(|(label, _)| {
                (!label.is_empty() && text(&p["championName"]) == label).then_some(true)
            })
        };
        let same = tagged && name.eq_ignore_ascii_case(&seat.name);
        if hero == Some(false) && same || hero == Some(true) && tagged && !same {
            return None;
        }
        if hero == Some(false) || tagged && !same {
            continue;
        }
        let rank = if hero == Some(true) {
            3
        } else if same {
            2
        } else if p["position"] == "JUNGLE" {
            1
        } else {
            continue;
        };
        if rank == best {
            result = None
        }
        if rank > best {
            best = rank;
            result = Some(p)
        }
    }
    result
}

// Unqualified event names are usable only when unambiguous across both teams.
fn player<'a>(roster: &'a [V], value: &V) -> Option<&'a V> {
    let name = value.as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    let mut found = roster.iter().filter(|p| {
        let riot = text(&p["riotId"]);
        name.eq_ignore_ascii_case(riot)
            || name.eq_ignore_ascii_case(text(&p["summonerName"]))
            || name.eq_ignore_ascii_case(text(&p["riotIdGameName"]))
            || riot
                .split_once('#')
                .is_some_and(|(n, _)| name.eq_ignore_ascii_case(n))
    });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn count(v: &V, max: i64) -> Option<i64> {
    v.as_i64().filter(|x| (0..=max).contains(x))
}

fn decode(now: i64, p: &V, roster: &[V], events: &[V], previous: Option<Signals>) -> Signals {
    let stats = &p["scores"];
    let cs = count(&stats["creepScore"], 1000);
    let dead = p["isDead"].as_bool();
    let mut sig = Signals {
        cs,
        level: count(&p["level"], 18).filter(|n| *n > 0),
        kills: count(&stats["kills"], 255),
        deaths: count(&stats["deaths"], 255),
        assists: count(&stats["assists"], 255),
        items: p["items"]
            .as_array()
            .map(|a| a.len() as i64)
            .filter(|&n| n <= 10),
        dead,
        respawn: p["respawnTimer"]
            .as_f64()
            .filter(|t| dead == Some(true) && (0.0..=180.0).contains(t))
            .map(|t| t.ceil() as i64),
        ..Default::default()
    };
    // CS changes are observation times, not inferred camp kills or sightings.
    sig.early_progress = previous.is_some_and(|p| p.early_progress);
    sig.observe_progress(now);
    if let (Some(new), Some(old)) = (cs, previous)
        && let Some(last) = old.cs
    {
        sig.cs_change = if new > last {
            Some(now)
        } else if new == last {
            old.cs_change
        } else {
            None
        };
    }
    let mine = |v: &V| player(roster, v).is_some_and(|who| std::ptr::eq(who, p));
    let mut last_kill = -1.0;
    for e in events {
        let Some(t) = e["EventTime"]
            .as_f64()
            .filter(|t| *t >= 0.0 && *t < (now + 1) as f64)
        else {
            continue;
        };
        let sec = Some(t as i64);
        match text(&e["EventName"]) {
            "ChampionKill" => {
                let killer = &e["KillerName"];
                if t >= last_kill {
                    last_kill = t;
                    sig.fight = sec;
                    sig.last_team = player(roster, killer).and_then(team);
                }
                if sec > sig.death && mine(&e["VictimName"]) {
                    sig.death = sec
                }
                if sec > sig.ka && (mine(killer) || arr(&e["Assisters"]).iter().any(mine)) {
                    sig.ka = sec
                }
            }
            "DragonKill" | "HeraldKill" | "BaronKill" | "TurretKilled" | "InhibKilled" => {
                sig.objective = sig.objective.max(sec);
                if e["EventName"] == "DragonKill" {
                    sig.dragon = sig.dragon.max(sec)
                }
            }
            _ => {}
        }
    }
    sig
}

pub(super) fn scores(s: &State, now: i64, players: &V, events: &V) -> [Option<Line>; 2] {
    let roster = arr(players);
    if roster.is_empty() || roster.len() > 10 {
        return [None; 2];
    }
    let continuous = seconds(s).is_some_and(|t| (0..=3).contains(&(now - t)));
    [100, 200].map(|team| {
        let seat = jungler(s, team)?;
        let p = resolve(s, roster, team, seat)?;
        let previous = continuous.then(|| context(s, seat)).flatten();
        let data = decode(now, p, roster, arr(&events["Events"]), previous);
        (data != Signals::default()).then_some(Line {
            hero: seat.hero,
            data,
        })
    })
}

#[cfg(test)]
#[path = "../tests/jungle/scoreboard.rs"]
mod tests;
