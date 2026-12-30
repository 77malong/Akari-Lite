//! Read-only match summaries for the logged-in region, using the same SGP
//! interface as V6. Only this module handles the short-lived authorization.
use lcu::Lcu;
use serde_json::Value as V;
use std::time::Duration;

pub fn region(platform: &str) -> Option<&'static str> {
    // V6 built-in Tencent server table. Never accept a URL from a response.
    Some(match platform {
        "HN1" => "hn1-k8s",
        "HN10" => "hn10-k8s",
        "BGP2" => "bgp2-k8s",
        "TJ100" => "tj100",
        "TJ101" => "tj101",
        "NJ100" => "nj100",
        "GZ100" => "gz100",
        "CQ100" => "cq100",
        _ => return None,
    })
}
pub struct Archive {
    http: reqwest::Client,
    host: &'static str,
    access: String,
}
impl Archive {
    pub async fn open(c: &Lcu, platform: &str) -> Result<Self, u16> {
        let host = region(platform).ok_or(1u16)?;
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| 2u16)?;
        let auth: V = c.get("/entitlements/v1/token").await.map_err(|_| 3u16)?;
        let access = auth["accessToken"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or(3u16)?
            .to_owned();
        Ok(Self { http, host, access })
    }
    pub async fn page(&self, key: &str, start: usize) -> Result<Vec<V>, u16> {
        let page = self.read_page(key, start).await;
        if matches!(page, Err(502..=504)) {
            tokio::time::sleep(Duration::from_millis(850)).await;
            return self.read_page(key, start).await;
        }
        page
    }
    async fn read_page(&self, key: &str, start: usize) -> Result<Vec<V>, u16> {
        // The offline replay reserves an extra page for 50 test targets.
        if key.is_empty()
            || key.len() >= 160
            || !key
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b"-_".contains(&ch))
            || start >= if cfg!(test) { 250 } else { 200 }
        {
            return Err(4);
        }
        let url = format!(
            "https://{}-sgp.lol.qq.com:21019/match-history-query/v1/products/lol/player/{key}/SUMMARY?startIndex={start}&count=50",
            self.host
        );
        let r = self
            .http
            .get(url)
            .bearer_auth(&self.access)
            .send()
            .await
            .map_err(|e| if e.is_timeout() { 5u16 } else { 6 })?;
        if !r.status().is_success() {
            return Err(r.status().as_u16());
        }
        let bytes = r.bytes().await.map_err(|_| 7u16)?;
        let mut d: V = serde_json::from_slice(&bytes).map_err(|_| 8u16)?;
        let Some(V::Array(a)) = d.get_mut("games").map(V::take) else {
            return Err(9);
        };
        Ok(a.into_iter()
            .take(50)
            .map(|mut v| v.get_mut("json").map(V::take).unwrap_or_default())
            .collect())
    }
}

pub fn jungler<'a>(g: &'a V, key: &str) -> Option<&'a V> {
    if g["gameType"] != "MATCHED_GAME"
        || g["mapId"] != 11
        || g["gameMode"] != "CLASSIC"
        || !matches!(g["queueId"].as_i64(), Some(400 | 420 | 430 | 440 | 490))
        || g["endOfGameResult"]
            .as_str()
            .is_some_and(|s| s.starts_with("Abort_"))
    {
        return None;
    }
    let ps = g["participants"].as_array()?;
    let p = ps.iter().find(|p| p["puuid"] == key)?;
    let smite = |a: &V| a["spell1Id"] == 11 || a["spell2Id"] == 11;
    if p["gameEndedInEarlySurrender"] == true
        || !smite(p)
        || ps
            .iter()
            .filter(|a| a["teamId"] == p["teamId"] && smite(a))
            .count()
            != 1
        || !matches!(p["teamId"].as_i64(), Some(100 | 200))
        || !matches!(p["participantId"].as_i64(), Some(1..=10))
        || p["championId"].as_i64()? <= 0
    {
        return None;
    }
    Some(p)
}
