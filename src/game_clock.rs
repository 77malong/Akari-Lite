//! The displayed Rift clock drives all snapshots. Local time expires a stale
//! sample, never advances it. Optional public scores are scoped to one poll.
use crate::{
    analysis::num,
    gameplay::qid,
    state::{Shared, State},
};
use std::time::{Duration, Instant};

#[path = "scoreboard.rs"]
mod scoreboard;
pub use scoreboard::context;
#[cfg(test)]
pub use scoreboard::inject_context;

const END: i64 = 14 * 60;
// The precomputed schedule starts at 2:00. Each following minute is
// selected 15 seconds ahead. Index 12 means the schedule has expired.
pub fn slot(stamp: Option<i64>) -> i32 {
    match stamp {
        Some(t) if t >= END => 12,
        Some(t) if t >= 0 => ((t + 15) / 60 - 2).clamp(0, 11) as i32,
        _ => -1,
    }
}
const URL: &str = "https://127.0.0.1:2999/liveclientdata/gamestats";
const PLAYERS: &str = "https://127.0.0.1:2999/liveclientdata/playerlist";
const EVENTS: &str = "https://127.0.0.1:2999/liveclientdata/eventdata";

#[derive(Default)]
pub struct Clock {
    session: Option<(u64, i64)>, // LCU round and positive game ID
    epoch: u64,                  // also changes on a reconnect to the same game
    sample: Option<(i64, Instant)>,
    scores: [Option<scoreboard::Line>; 2],
}

fn current(s: &State) -> Option<(u64, i64)> {
    if s.quit || s.failed != 0 || s.phase() != "InProgress" {
        return None;
    }
    let id = num(&s.snap["gameId"]);
    let queue = qid(&s.snap);
    if id <= 0
        || s.snap["custom"] == true
        || !(matches!(queue, 400 | 420 | 430 | 440 | 490)
            || queue == 0 && s.snap["mode"] == "CLASSIC")
    {
        return None;
    }
    if !s.is_demo()
        && (!s.connected()
            || !s.api.ok()
            || num(&s.snap["key"]) != i64::from(s.api.key)
            || !s.link.active(s.api.key))
    {
        return None;
    }
    Some((s.api.round, id))
}

// Called on each LCU snapshot as well as before and after a clock request.
// Even a short InProgress -> Reconnect -> InProgress invalidates the old token.
pub fn sync(s: &mut State) {
    let session = current(s);
    if s.clock.session != session {
        s.clock.session = session;
        s.clock.epoch = s.clock.epoch.wrapping_add(1);
        s.clock.sample = None;
    }
    if !s.prefs.live_context || s.clock.sample.is_none() {
        s.clock.scores = [None; 2];
    }
}

/// 840 means the early forecast period has ended. None means unsynchronised.
pub fn seconds(s: &State) -> Option<i64> {
    let (value, at) = s.clock.sample?;
    if Some(current(s)?) != s.clock.session
        || (value < END && at.elapsed() > Duration::from_secs(3))
    {
        return None;
    }
    Some(value)
}

fn ticket(s: &mut State) -> Option<u64> {
    sync(s);
    s.clock.session?;
    (!matches!(s.clock.sample, Some((END, _)))).then_some(s.clock.epoch)
}

fn publish(
    s: &mut State,
    token: u64,
    value: Option<i64>,
    board: Option<(serde_json::Value, serde_json::Value)>,
) {
    sync(s);
    if s.clock.session.is_some() && token == s.clock.epoch {
        s.clock.scores = match (value, board) {
            (Some(now @ 0..END), Some((players, events))) if s.prefs.live_context => {
                scoreboard::scores(s, now, &players, &events)
            }
            _ => [None; 2],
        };
        s.clock.sample = value
            .filter(|&v| v >= 0)
            .map(|v| (v.min(END), Instant::now()));
    }
}

#[cfg(test)]
fn accept(s: &mut State, token: u64, value: Option<i64>) {
    publish(s, token, value, None)
}

fn decode(bytes: &[u8]) -> Option<i64> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Time {
        game_time: f64,
        map_number: u32,
    }
    let Time {
        game_time,
        map_number,
    } = serde_json::from_slice(bytes).ok()?;
    (map_number == 11 && game_time.is_finite() && game_time >= 0.).then_some(game_time as i64)
}

async fn read(client: &reqwest::Client, url: &'static str, limit: usize) -> Option<Vec<u8>> {
    let mut response = client.get(url).send().await.ok()?;
    if response.status() != reqwest::StatusCode::OK {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > limit {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

async fn extra(
    client: &reqwest::Client,
    url: &'static str,
    enabled: bool,
) -> Option<serde_json::Value> {
    if !enabled {
        return None;
    }
    let bytes = read(client, url, 128 * 1024).await?;
    serde_json::from_slice(&bytes).ok()
}

pub async fn watch(shared: Shared) {
    let mut transport = None;
    loop {
        let begin = Instant::now();
        let (token, enabled) = {
            let mut s = shared.lock().unwrap();
            if s.quit || s.is_demo() {
                return;
            }
            (ticket(&mut s), s.prefs.live_context)
        };
        if let Some(epoch) = token {
            if !matches!(transport, Some((id, _)) if id == epoch) {
                transport = lcu::game_clock_client().ok().map(|c| (epoch, c));
            }
            // Independent errors: a missing roster drops the extra context;
            // a missing event list still leaves valid scoreboard fields.
            let (value, board) = match &transport {
                Some((_, client)) => {
                    let (clock, players, events) = tokio::join!(
                        read(client, URL, 2048),
                        extra(client, PLAYERS, enabled),
                        extra(client, EVENTS, enabled),
                    );
                    (
                        clock.as_deref().and_then(decode),
                        players.map(|p| (p, events.unwrap_or_default())),
                    )
                }
                None => (None, None),
            };
            publish(&mut shared.lock().unwrap(), epoch, value, board);
        } else {
            transport = None;
        }
        tokio::time::sleep(Duration::from_secs(1).saturating_sub(begin.elapsed())).await;
    }
}

#[cfg(test)]
pub fn inject(s: &mut State, value: i64) {
    assert!(s.is_demo());
    sync(s);
    let epoch = s.clock.epoch;
    accept(s, epoch, Some(value));
}

#[cfg(test)]
#[path = "../tests/jungle/game_clock.rs"]
mod tests;
