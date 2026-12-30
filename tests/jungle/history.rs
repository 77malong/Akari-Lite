//! Explicitly invoked local backtest importer. Never linked into the app.
use lcu::Lcu;
use serde_json::{Value as V, json};
mod expanded;
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

async fn get(c: &Lcu, path: &str) -> Option<V> {
    tokio::time::sleep(Duration::from_millis(350)).await;
    let response = tokio::time::timeout(Duration::from_secs(6), c.get::<V>(path))
        .await
        .ok()?;
    match response {
        Ok(v) => Some(v),
        Err(err) => {
            if err.status() == Some(429) {
                panic!("Rate limit. Ending import.")
            }
            None
        }
    }
}
fn arr(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn id(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
async fn recent(c: &Lcu, key: &str) -> Vec<V> {
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
    {
        return vec![];
    }
    let Some(v) = get(
        c,
        &format!("/lol-match-history/v1/products/lol/{key}/matches?begIndex=0&endIndex=49"),
    )
    .await
    else {
        return vec![];
    };
    let mut games = arr(&v["games"]["games"]).to_vec();
    games.sort_by_key(|g| std::cmp::Reverse(g["gameCreation"].as_i64()));
    games.truncate(50);
    games
}
fn classic(g: &V) -> bool {
    g["gameMode"] == "CLASSIC"
        && g["mapId"] == 11
        && g["gameType"] == "MATCHED_GAME"
        && matches!(g["queueId"].as_i64(), Some(400 | 420 | 430 | 440 | 490))
        && !id(&g["endOfGameResult"]).starts_with("Abort_")
}
fn jg(p: &V) -> bool {
    p["spell1Id"] == 11 || p["spell2Id"] == 11
}
fn fields(v: &V, names: &[&str]) -> V {
    let mut out = json!({});
    for k in names {
        if !v[*k].is_null() {
            out[*k] = v[*k].clone()
        }
    }
    out
}
// No account IDs, match IDs, absolute dates, player names, chat, paths or raw responses.
fn reduce(t: &V, pid: u64) -> Vec<V> {
    let mut frames = vec![];
    for f in arr(&t["frames"]) {
        let ts = f["timestamp"].as_i64().unwrap_or(-1);
        if ts > 905000 {
            break;
        }
        let pf = &f["participantFrames"][pid.to_string()];
        let mut a = fields(
            pf,
            &[
                "position",
                "level",
                "minionsKilled",
                "jungleMinionsKilled",
                "xp",
            ],
        );
        if pf["damageStats"]["totalDamageDoneToChampions"].is_number() {
            a["damageStats"] = fields(&pf["damageStats"], &["totalDamageDoneToChampions"])
        }
        let events: Vec<_> = arr(&f["events"])
            .iter()
            .filter(|e| {
                matches!(
                    id(&e["type"]),
                    "CHAMPION_KILL" | "ELITE_MONSTER_KILL" | "LEVEL_UP"
                )
            })
            .map(|e| {
                fields(
                    e,
                    &[
                        "timestamp",
                        "type",
                        "position",
                        "killerId",
                        "assistingParticipantIds",
                        "killerTeamId",
                        "monsterType",
                        "victimId",
                        "level",
                        "participantId",
                    ],
                )
            })
            .collect();
        frames.push(json!({"timestamp":ts,"participantFrames":{(pid.to_string()):if pf.is_null(){V::Null}else{a}},"events":events}));
    }
    frames
}
fn player<'a>(g: &'a V, key: &str) -> Option<&'a V> {
    let who = arr(&g["participantIdentities"])
        .iter()
        .find(|t| t["player"]["puuid"] == key)?;
    arr(&g["participants"])
        .iter()
        .find(|p| p["participantId"] == who["participantId"])
}
#[ignore = "reads finished match history from a signed-in local League client, only on explicit request"]
#[tokio::test(flavor = "current_thread")]
async fn read_finished() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let Ok(local) = lcu::discover() else {
        panic!("No local client available through the project client adapter")
    };
    let Ok(c) = Lcu::new(&local) else {
        panic!("Client unavailable")
    };
    let Some(me) = get(&c, "/lol-summoner/v1/current-summoner").await else {
        panic!("No signed-in local account")
    };
    let owner = id(&me["puuid"]);
    let games = recent(&c, owner).await;
    println!(
        "Returned {} summaries. {} classic; {} classic with smite.",
        games.len(),
        games.iter().filter(|g| classic(g)).count(),
        games
            .iter()
            .filter(|g| classic(g) && arr(&g["participants"]).iter().any(jg))
            .count()
    );
    assert!(!games.is_empty(), "No history in current client");
    let mut players = vec![];
    let mut base: Vec<u64> = games
        .iter()
        .filter(|g| classic(g))
        .filter_map(|g| g["gameId"].as_u64())
        .collect();
    if let Ok(s) = std::env::var("AKARI_PAST_MATCHES") {
        for v in s.split(',').filter_map(|s| s.parse::<u64>().ok()) {
            if !base.contains(&v) {
                base.push(v)
            }
        }
    }
    for gid in base.into_iter().take(12) {
        let Some(full) = get(&c, &format!("/lol-match-history/v1/games/{gid}")).await else {
            continue;
        };
        if !classic(&full) || player(&full, owner).is_none() {
            continue;
        }
        for p in arr(&full["participants"]).iter().filter(|p| jg(p)) {
            if let Some(row) = arr(&full["participantIdentities"])
                .iter()
                .find(|a| a["participantId"] == p["participantId"])
            {
                let k = id(&row["player"]["puuid"]);
                if !k.is_empty()
                    && !players.iter().any(|a| a == k)
                    && row["player"]["nameVisibilityType"] != "HIDDEN"
                {
                    players.push(k.to_owned())
                }
            }
        }
        if players.len() >= 10 {
            break;
        }
    }
    let root = std::path::Path::new(".build/jungle-replay");
    std::fs::create_dir_all(root).unwrap();
    let mut labels = HashMap::new();
    let mut total = 0;
    let mut requests = 0;
    let mut out = vec![];
    println!("Eligible players from completed games: {}", players.len());
    for (subject, k) in players.iter().enumerate() {
        let list = recent(&c, k).await;
        let mut seen = HashSet::new();
        let mut group = vec![];
        for (rank, g) in list.iter().enumerate() {
            if !classic(g) {
                continue;
            }
            let Some(p) = player(g, k) else { continue };
            if !jg(p) || p["stats"]["gameEndedInEarlySurrender"] == true {
                continue;
            }
            let (Some(gid), Some(pid)) = (g["gameId"].as_u64(), p["participantId"].as_u64()) else {
                continue;
            };
            if !seen.insert(gid) || !(1..=10).contains(&pid) {
                continue;
            }
            if requests >= 300 {
                break;
            }
            requests += 1;
            let Some(t) = get(&c, &format!("/lol-match-history/v1/game-timelines/{gid}")).await
            else {
                continue;
            };
            let frames = reduce(&t, pid);
            if frames.len() < 2 {
                continue;
            }
            let next = labels.len() + 1;
            let label = *labels.entry(gid).or_insert(next);
            let mut row = fields(g, &["gameVersion", "queueId", "gameDuration"]);
            row["pid"] = json!(pid);
            row["hero"] = p["championId"].clone();
            row["team"] = p["teamId"].clone();
            row["rank"] = json!(rank);
            row["match"] = json!(label);
            row["frames"] = json!(frames);
            group.push(row);
        }
        println!(
            "Series {}: {} classic jungle histories from {} games",
            subject + 1,
            group.len(),
            list.len()
        );
        total += group.len();
        out.push(group);
        if requests >= 300 {
            break;
        }
    }
    println!(
        "Retained {} records / {} distinct games",
        total,
        labels.len()
    );
    assert!(total > 0, "No available timelines");
    std::fs::write(root.join("series.json"), serde_json::to_vec(&out).unwrap()).unwrap()
}
