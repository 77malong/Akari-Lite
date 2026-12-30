//! Offline research only. Do not save account information or raw match IDs.
use super::*;
#[path = "../../src/archive.rs"]
mod archive;

#[ignore = "Uses the local session's own match-history service"]
#[tokio::test(flavor = "current_thread")]
async fn extended_pages() {
    let c = client();
    let me = get(&c, "/lol-summoner/v1/current-summoner")
        .await
        .expect("Not signed in");
    let owner = id(&me["puuid"]);
    let r = recent(&c, owner).await;
    let platform = id(&r[0]["platformId"]);
    let api = archive::Archive::open(&c, platform)
        .await
        .expect("No regional server");
    let mut seen = HashSet::new();
    let mut last = i64::MAX;
    for start in (0..200).step_by(50) {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let games = api.page(owner, start).await.expect("History service");
        let mut older = true;
        let mut matched = 0;
        let mut overlap = 0;
        for g in &games {
            let time = g["gameCreation"].as_i64().unwrap_or(0);
            older &= last > time && time > 0;
            last = time;
            seen.insert(g["gameId"].as_i64().unwrap());
            matched += usize::from(arr(&g["participants"]).iter().any(|p| p["puuid"] == owner));
            overlap += usize::from(r.iter().any(|o| o["gameId"] == g["gameId"]));
        }
        println!(
            "SGP start {start} returned {} distinct {} descending {older} matches player {matched}, in LCU {overlap}",
            games.len(),
            seen.len()
        );
        if games.len() < 50 {
            break;
        }
    }
}

fn client() -> Lcu {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let local = lcu::discover().ok().expect("No local client");
    Lcu::new(&local).ok().expect("Client unavailable")
}

#[ignore = "Bounded offline import of finished games; never run by app"]
#[tokio::test(flavor = "current_thread")]
async fn collect() {
    let c = client();
    let me = get(&c, "/lol-summoner/v1/current-summoner")
        .await
        .expect("Not signed in");
    let owner = id(&me["puuid"]);
    let r = recent(&c, owner).await;
    let platform = id(&r[0]["platformId"]);
    let api = archive::Archive::open(&c, platform)
        .await
        .expect("No regional server");
    let mut people = vec![];
    let mut owners = Vec::new();
    for start in (0..200).step_by(50) {
        tokio::time::sleep(Duration::from_millis(420)).await;
        let list = api.page(owner, start).await.expect("Owner history");
        for g in list.iter().filter(|g| classic(g)) {
            if !arr(&g["participants"]).iter().any(|p| p["puuid"] == owner) {
                continue;
            }
            let Some(gid) = g["gameId"].as_u64() else {
                continue;
            };
            if owners.contains(&gid) {
                continue;
            }
            owners.push(gid);
            let Some(full) = get(&c, &format!("/lol-match-history/v1/games/{gid}")).await else {
                continue;
            };
            if !classic(&full) || player(&full, owner).is_none() {
                continue;
            }
            for row in arr(&full["participantIdentities"]) {
                let a = &row["player"];
                let k = id(&a["puuid"]);
                if !k.is_empty()
                    && !people.iter().any(|x| x == k)
                    && a["nameVisibilityType"] != "HIDDEN"
                    && player(&full, k).is_some_and(jg)
                {
                    people.push(k.to_owned())
                }
            }
            if people.len() >= 12 {
                break;
            }
        }
        if people.len() >= 12 || list.len() < 50 {
            break;
        }
    }
    println!(
        "Selected {} visible players in {} owner games.",
        people.len().min(12),
        owners.len()
    );
    let subject = std::env::var("AKARI_WINDOW_SUBJECT")
        .ok()
        .map(|v| v.parse::<usize>().unwrap());
    let mut root = std::path::PathBuf::from(".build/jungle-200");
    if let Some(i) = subject {
        root.push(format!("retry-{i}"))
    }
    std::fs::create_dir_all(&root).unwrap();
    let mut matches = HashMap::new();
    let mut out = vec![];
    for (i, key) in people.iter().take(12).enumerate() {
        if subject.is_some_and(|j| j != i) {
            continue;
        }
        let lcu = recent(&c, key).await;
        if lcu.is_empty() {
            continue;
        }
        let mut total = 0;
        let mut pages = vec![];
        let mut last = i64::MAX;
        let mut seen = HashSet::new();
        let mut candidates = Vec::new();
        for start in (0..250).step_by(50) {
            tokio::time::sleep(Duration::from_millis(420)).await;
            let list = match api.page(key, start).await {
                Ok(v) => v,
                Err(code) => {
                    assert_ne!(code, 429);
                    println!("page {start} unavailable ({code})");
                    break;
                }
            };
            let count = list.len();
            if start == 0 {
                let common = list
                    .iter()
                    .zip(&lcu)
                    .filter(|(a, b)| a["gameId"] == b["gameId"])
                    .count();
                println!(
                    "Player {i} matches LCU positions {common}/{}, same game IDs",
                    lcu.len()
                );
                if common != lcu.len() {
                    break;
                }
            }
            let prior = total;
            for g in list {
                let Some(gid) = g["gameId"].as_u64().filter(|&id| id > 0 && seen.insert(id)) else {
                    continue;
                };
                let time = g["gameCreation"].as_i64().unwrap();
                assert!(time < last && time > 0);
                last = time;
                let rank = total;
                total += 1;
                if let Some(p) = archive::jungler(&g, key) {
                    let pid = p["participantId"].as_u64().unwrap();
                    let mut row = fields(&g, &["gameVersion", "gameDuration", "queueId"]);
                    row["rank"] = json!(rank);
                    row["team"] = p["teamId"].clone();
                    row["hero"] = p["championId"].clone();
                    row["pid"] = json!(pid);
                    candidates.push((gid, pid, row));
                }
            }
            pages.push(total - prior);
            if count < 50 || total == prior {
                break;
            }
        }
        let expected = lcu
            .iter()
            .filter(|g| classic(g) && player(g, key).is_some_and(jg))
            .count();
        println!(
            "Player {i} unique per page {:?}, eligible {}, recent {} (LCU with smite {expected})",
            pages,
            candidates.len(),
            candidates
                .iter()
                .filter(|(_, _, r)| r["rank"].as_u64().unwrap() < 50)
                .count()
        );
        if total == 0 {
            continue;
        }
        let mut games = vec![];
        let mut counts = [0usize; 5];
        let mut failed = 0;
        for (gid, pid, mut row) in candidates {
            let Some(t) = get(&c, &format!("/lol-match-history/v1/game-timelines/{gid}")).await
            else {
                failed += 1;
                if failed >= 6 {
                    println!("Six consecutive unavailable timelines, stopping player");
                    break;
                }
                continue;
            };
            failed = 0;
            let f = reduce(&t, pid);
            if f.len() < 2 {
                continue;
            }
            let n = matches.len() + 1;
            row["match"] = json!(*matches.entry(gid).or_insert(n));
            counts[row["rank"].as_u64().unwrap() as usize / 50] += 1;
            row["frames"] = V::Array(f);
            games.push(row);
            if games.len() % 50 == 0 {
                println!("Player {i} timelines so far {:?}", counts);
            }
        }
        println!(
            "Player {i} timelines {:?}, distinct matches {}",
            counts,
            matches.len()
        );
        out.push(json!({"subject":i,"total":total,"pages":pages,"games":games}));
        let temp = root.join("sample.tmp");
        std::fs::write(&temp, serde_json::to_vec(&out).unwrap()).unwrap();
        std::fs::rename(temp, root.join("sample.json")).unwrap();
    }
    assert!(!out.is_empty() && !matches.is_empty());
}

async fn pages(c: &Lcu, key: &str) -> Vec<V> {
    assert!(
        !key.is_empty()
            && key
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b"-_".contains(&ch))
    );
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for start in (0..200).step_by(50) {
        let end = start + 49;
        let Some(v) = get(
            c,
            &format!(
                "/lol-match-history/v1/products/lol/{key}/matches?begIndex={start}&endIndex={end}"
            ),
        )
        .await
        else {
            println!("Page {start}..{end} unavailable");
            break;
        };
        let records = v["games"]["games"]
            .as_array()
            .or_else(|| v["games"].as_array())
            .expect("No list");
        let before = rows.len();
        for row in records.iter().take(50) {
            if row["gameId"]
                .as_u64()
                .is_some_and(|id| id > 0 && seen.insert(id))
            {
                rows.push(row.clone())
            }
        }
        println!(
            "Page {start}..{end} raw {}, unique added {}, total {}",
            records.len(),
            rows.len() - before,
            rows.len()
        );
        if rows.len() == before || records.len() < 50 {
            break;
        }
    }
    println!(
        "Newest first: {}, classic: {}",
        rows.windows(2)
            .all(|p| p[0]["gameCreation"].as_i64() > p[1]["gameCreation"].as_i64()),
        rows.iter().filter(|r| classic(r)).count()
    );
    rows.sort_by_key(|g| std::cmp::Reverse(g["gameCreation"].as_i64()));
    rows
}

#[ignore = "Reads only the signed-in player's finished match list"]
#[tokio::test(flavor = "current_thread")]
async fn probe_pages() {
    let c = client();
    let me = get(&c, "/lol-summoner/v1/current-summoner")
        .await
        .expect("Not signed in");
    let rows = pages(&c, id(&me["puuid"])).await;
    assert!(!rows.is_empty());
    let owner = id(&me["puuid"]);
    for (a, b) in [(0, 19), (20, 39), (50, 69), (100, 149), (0, 199)] {
        if let Some(v) = get(
            &c,
            &format!(
                "/lol-match-history/v1/products/lol/{owner}/matches?begIndex={a}&endIndex={b}"
            ),
        )
        .await
        {
            let r = &v["games"];
            let games = arr(&r["games"]);
            println!(
                "{a}..{b} raw {} start {} end {} head {:?} new {}",
                games.len(),
                r["gameIndexBegin"],
                r["gameIndexEnd"],
                games
                    .first()
                    .and_then(|g| rows.iter().position(|o| o["gameId"] == g["gameId"])),
                games
                    .iter()
                    .filter(|g| !rows.iter().any(|o| o["gameId"] == g["gameId"]))
                    .count()
            );
        } else {
            println!("{a}..{b} unavailable")
        }
    }
    for g in rows.iter().filter(|g| classic(g)).take(2) {
        let Some(full) = get(&c, &format!("/lol-match-history/v1/games/{}", g["gameId"])).await
        else {
            continue;
        };
        if player(&full, owner).is_none() {
            continue;
        }
        let Some(other) = arr(&full["participantIdentities"])
            .iter()
            .map(|a| &a["player"])
            .find(|a| {
                let key = id(&a["puuid"]);
                key != owner
                    && !key.is_empty()
                    && a["nameVisibilityType"] != "HIDDEN"
                    && player(&full, key).is_some_and(jg)
            })
        else {
            continue;
        };
        pages(&c, id(&other["puuid"])).await;
    }
}
