//! Context for an existing one-minute estimate. The optional observations
//! contain no coordinates, vision flags, economic secrets, or player IDs.
//! The very same estimator is used by the walk-forward tests.
use crate::{
    Band, Data,
    analysis::{duration, percent},
    game_clock,
    gameplay::{active_jungler, team_for},
    scouting::LANES,
    state::State,
};
use slint::Model;

#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub struct Signals {
    pub cs: Option<i64>,
    pub level: Option<i64>,
    pub kills: Option<i64>,
    pub deaths: Option<i64>,
    pub assists: Option<i64>,
    pub items: Option<i64>,
    pub early_progress: bool,
    pub dead: Option<bool>,
    pub respawn: Option<i64>,
    // In-game seconds at observation / announcement. Never a sighting.
    pub cs_change: Option<i64>,
    pub death: Option<i64>,
    pub ka: Option<i64>,
    pub fight: Option<i64>,
    pub objective: Option<i64>,
    pub dragon: Option<i64>,
    pub last_team: Option<i64>,
}

impl Signals {
    // Only positive evidence. No observation at all carries no penalty.
    pub fn observe_progress(&mut self, stamp: i64) {
        self.early_progress |=
            (90..=125).contains(&stamp) && self.cs >= Some(8) && self.level >= Some(3);
    }
}

#[derive(Copy, Clone)]
pub struct Input {
    pub now: i64,
    pub start: i64,
    pub team: i64,
    pub lane: Option<usize>,
    pub alternative: Option<usize>,
    pub probability: f64,
    pub intent: Option<f64>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub lane: Option<usize>,
    pub probability: f64,
    pub intent: Option<f64>,
}
fn recent(t: Option<i64>, now: i64) -> bool {
    t.is_some_and(|v| (0..=now).contains(&v) && now - v <= 30)
}
pub fn estimate(x: Input, s: Signals) -> Estimate {
    let mut out = Estimate {
        lane: x.lane,
        probability: x.probability,
        intent: x.intent,
    };
    let now = x.now;
    let last = s.ka.filter(|t| (0..=now).contains(t));
    let played = last.is_some() || s.kills > Some(0) || s.assists > Some(0);
    let quiet = !played && s.kills == Some(0) && s.assists == Some(0);
    let death = recent(s.death, now) || s.dead == Some(true);
    let fight = recent(s.fight, now);
    if now < 90 || now >= x.start + 60 || !(played || quiet || death || fight) {
        return out;
    }
    // No observation of the actual lane. A participation may have been
    // in the river or in the jungle, so never force the first event to zero.
    let mut factor = match x.start {
        120 => {
            if recent(last, now) {
                0.55
            } else {
                1.0
            }
        }
        180 | 240 if played => {
            if x.start == 180 {
                0.32
            } else {
                0.42
            }
        }
        180 if quiet => {
            if x.team == 200 {
                1.45
            } else {
                1.10
            }
        }
        240 if quiet => 1.55,
        _ => 1.0,
    };
    if death {
        factor *= if x.start < 300 { 0.55 } else { 0.65 };
    } else if x.start >= 300 && recent(last, now) {
        factor *= 0.8;
    } else if fight {
        factor *= 0.93;
    } else if s.fight.is_some_and(|t| (0..=now).contains(&t)) && x.start >= 300 {
        factor *= 1.08;
    }
    if !death && !recent(last, now) {
        if x.start == 180 && quiet && s.early_progress {
            factor *= 1.10;
        }
        if x.start >= 600 && s.dragon.is_some_and(|t| (now - 60..=now).contains(&t)) {
            factor *= 1.12;
        }
    }
    // Only relax the fallback when there is independent historical support
    // for another lane in the 8–10 minute distribution.
    if fight
        && !death
        && let Some(lane) = x.alternative
    {
        out.lane = Some(lane);
    }
    let return_at = if s.dead == Some(true) {
        now + s.respawn.unwrap_or(0).clamp(0, 180)
    } else {
        now
    };
    if s.dead == Some(true) && return_at > x.start.max(now) {
        factor *=
            ((x.start + 60 - return_at).max(0) as f64) / (x.start + 60 - x.start.max(now)) as f64;
    }
    out.probability = (x.probability * factor).clamp(0., 1.);
    // Conditional on the early joint event still being outstanding. Do
    // not label a generic K/A as a successful gank or a failed attempt.
    out.intent = x.intent.filter(|_| now < 240).map(|initial| {
        let remaining = if now <= 120 {
            1.
        } else if now <= 180 {
            1. - (now - 120) as f64 / 180.
        } else {
            (240 - now) as f64 / 90.
        };
        let state = if return_at >= 240 {
            0.
        } else if death {
            0.5
        } else if played {
            0.75
        } else if fight {
            0.94
        } else {
            1.
        };
        ((initial * 0.7 + 0.12) * remaining * state).clamp(0., 1.)
    });
    out
}

fn summary(s: Signals) -> String {
    let mut pieces = Vec::new();
    if let Some(v) = s.level {
        pieces.push(format!("{v} 级"));
    }
    if let Some(v) = s.cs {
        pieces.push(format!("{v} 补刀"));
    }
    if let (Some(k), Some(d), Some(a)) = (s.kills, s.deaths, s.assists) {
        pieces.push(format!("{k}/{d}/{a}"));
    }
    if let Some(v) = s.items {
        pieces.push(format!("装备栏 {v} 项"))
    }
    if s.dead == Some(true) {
        pieces.push(
            s.respawn
                .map_or_else(|| "阵亡".into(), |v| format!("复活 {v} 秒")),
        );
    } else if let Some(v) = s.cs_change {
        pieces.push(format!("补刀更新 {}", duration(v)))
    }
    if let Some(t) = s.ka {
        pieces.push(format!("参杀 {}", duration(t)))
    }
    if let Some(t) = s.death {
        pieces.push(format!("阵亡 {}", duration(t)))
    }
    pieces.join("  ·  ")
}

fn adjusted(mut b: Band, key: &str, now: i64, team: i64, s: Signals) -> Band {
    if b.probability < 0. {
        return Band::default();
    }
    let x = Input {
        start: b.start.into(),
        now,
        team,
        lane: usize::try_from(b.lane).ok(),
        alternative: usize::try_from(b.alternative).ok(),
        probability: b.probability.into(),
        intent: (b.intent >= 0.).then_some(b.intent.into()),
    };
    let y = estimate(x, s);
    let name = if x.start < 300 {
        "首参杀"
    } else {
        "新交战"
    };
    let lane = y.lane.map_or("未定", |l| LANES[l]);
    let estimate = percent(y.probability);
    let status = if s.dead == Some(true) {
        "阵亡"
    } else if recent(s.death, now) {
        "刚阵亡"
    } else if y.lane != x.lane {
        "分路调整"
    } else if recent(s.ka, now) {
        "刚参杀"
    } else if !b.strong {
        "弱参考"
    } else {
        "本局参考"
    };
    b.key = key.into();
    b.title = format!("{}  ·  {lane}", b.mark).into();
    b.sub = format!("{name} {estimate}  ·  {status}").into();
    b.hot = format!("{name}约 {estimate}  ·  {lane}  ·  {status}").into();
    b.mid = summary(s).into();
    let mut note = vec![format!("历史 {}", percent(x.probability))];
    if x.start == 180 && s.early_progress {
        note.push("早期已到 3 级 / 8 刀".into());
    }
    if let Some(t) = s.fight {
        let who = match s.last_team {
            Some(100) => "蓝方",
            Some(200) => "红方",
            _ => "",
        };
        note.push(format!("上次击杀 {who} {}", duration(t)));
    }
    if let Some(t) = s.dragon {
        note.push(format!("小龙 {}", duration(t)));
    }
    if let Some(t) = s.objective
        && Some(t) != s.dragon
    {
        note.push(format!("资源 / 推塔 {}", duration(t)));
    }
    if now < 240
        && let Some(p) = y.intent
    {
        note.push(format!("若尚未发生，4 分前协同首参杀约 {}", percent(p)));
    }
    b.end = note.join("  ·  ").into();
    b
}

#[cfg(test)]
#[path = "../tests/jungle/context.rs"]
mod tests;

// Only touch the active bands. Do not rebuild profiles, lists or history
// charts when the clock moves. Every page change also clears stale rows.
pub fn refresh(d: &Data<'_>, s: &State, stamp: Option<i64>) {
    let mut blue = Band::default();
    let mut red = Band::default();
    let mut profile = Band::default();
    if s.prefs.live_context
        && let Some(now @ 0..840) = stamp
    {
        let slot = game_clock::slot(Some(now)) as usize;
        for seat in s.people.iter().filter(|p| active_jungler(&s.snap, p)) {
            let Some(sig) = game_clock::context(s, seat) else {
                continue;
            };
            let team = team_for(&s.snap, &seat.id);
            let band = match s.page {
                0 => d
                    .get_cards()
                    .iter()
                    .find(|p| p.info.key == seat.id.as_str())
                    .and_then(|p| p.bands.row_data(slot)),
                1 if s.focus == seat.id && d.get_j_follows() => d.get_outlook().row_data(slot),
                _ => None,
            };
            let Some(band) = band else { continue };
            let panel = adjusted(band, &seat.id, now, team, sig);
            if s.page == 1 {
                profile = panel
            } else if team == 100 {
                blue = panel
            } else {
                red = panel
            }
        }
    }
    if d.get_blue_band() != blue {
        d.set_blue_band(blue)
    }
    if d.get_red_band() != red {
        d.set_red_band(red)
    }
    if d.get_profile_band() != profile {
        d.set_profile_band(profile)
    }
}
