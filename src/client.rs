//! A single connection to the local League client. No renderer gets the port,
//! the lockfile, chat secrets, or an arbitrary URL/method proxy.
use base64::{Engine, engine::general_purpose::STANDARD};
use lcu::{Credentials, Lcu, Method};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::RwLock;
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

pub type Reply = Result<Value, String>;
const FLOW: &str = "/lol-gameflow/v1/session";
const PHASE: &str = "/lol-gameflow/v1/gameflow-phase";
const SELECT: &str = "/lol-champ-select/v1/session";
const ME: &str = "/lol-summoner/v1/current-summoner";
const LOBBY: &str = "/lol-lobby/v2/lobby";
const PICKS: &str = "/lol-champ-select/v1/pickable-champion-ids";
const READY: &str = "/lol-matchmaking/v1/ready-check";
const TOPICS: &[&str] = &[FLOW, PHASE, SELECT, ME, LOBBY, PICKS, READY];
#[derive(Default)]
pub struct Link(RwLock<(u32, Option<Lcu>, bool)>);
impl Link {
    pub(crate) fn active(&self, key: u32) -> bool {
        let state = self.0.read().unwrap();
        state.0 == key && state.1.is_some()
    }
    #[cfg(test)]
    pub fn local_test(c: Lcu) -> Self {
        Self(RwLock::new((1, Some(c), false)))
    }
    pub async fn archive(&self, key: u32, platform: &str) -> Option<crate::archive::Archive> {
        let client = self.client(key).ok()?;
        let archive = crate::archive::Archive::open(&client, platform)
            .await
            .ok()?;
        self.client(key).ok()?;
        Some(archive)
    }
    fn client(&self, key: u32) -> Result<Lcu, String> {
        let lock = self.0.read().unwrap();
        if key == lock.0
            && let Some(cli) = &lock.1
        {
            return Ok(cli.clone());
        }
        Err("客户端连接已变化".into())
    }
}
pub async fn supervise(link: Arc<Link>, notify: Arc<Notify>) {
    let mut last: Option<Credentials> = None;
    let mut was_denied = false;
    let mut watcher: Option<tokio::task::JoinHandle<()>> = None;
    loop {
        let discovery = tokio::task::spawn_blocking(lcu::discover).await;
        let denied = matches!(discovery, Ok(Err(lcu::DiscoverError::AccessDenied)));
        let next = discovery.ok().and_then(Result::ok);
        if next != last || denied != was_denied {
            was_denied = denied;
            if let Some(task) = watcher.take() {
                task.abort()
            }
            let conn = next.as_ref().and_then(|c| Lcu::new(c).ok());

            {
                let mut active = link.0.write().unwrap();
                active.0 = active.0.wrapping_add(1);
                active.1 = conn;
                active.2 = denied;
            }
            notify.notify_one();
            if let Some(cred) = next.clone() {
                let handle = notify.clone();
                watcher = Some(tokio::spawn(async move {
                    loop {
                        if let Ok(Ok(mut stream)) =
                            timeout(Duration::from_secs(4), lcu::subscribe(&cred, TOPICS)).await
                        {
                            handle.notify_one();
                            while let Some(Ok(_event)) = stream.next().await {
                                // Only invalidate data. Read current state instead of applying stale deltas.
                                handle.notify_one();
                            }
                        }
                        sleep(Duration::from_secs(3)).await;
                    }
                }));
            }
            last = next;
        }
        sleep(Duration::from_secs(2)).await;
    }
}
fn err(e: lcu::Error) -> String {
    match e.status() {
        Some(code) => format!("客户端返回 {code}"),
        None => "客户端暂未响应".into(),
    }
}
fn select_fields(obj: &Value, names: &[&str]) -> Value {
    let mut out = json!({});
    for k in names {
        if let Some(v) = obj.get(*k) {
            out[*k] = v.clone()
        }
    }
    out
}
fn players(arr: &Value) -> Value {
    Value::Array(
        arr.as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                let mut v = select_fields(
                    p,
                    &[
                        "puuid",
                        "cellId",
                        "team",
                        "teamId",
                        "championId",
                        "championPickIntent",
                        "spell1Id",
                        "spell2Id",
                        "assignedPosition",
                        "selectedPosition",
                        "gameName",
                        "tagLine",
                        "teamParticipantId",
                        "summonerId",
                        "nameVisibilityType",
                    ],
                );
                if p["nameVisibilityType"] == "HIDDEN" {
                    for k in ["puuid", "gameName", "tagLine", "summonerId"] {
                        v[k] = Value::Null
                    }
                }
                v
            })
            .collect(),
    )
}
fn account(p: &Value) -> Value {
    select_fields(
        p,
        &[
            "puuid",
            "gameName",
            "tagLine",
            "displayName",
            "summonerLevel",
            "profileIconId",
            "summonerId",
            "region",
            "privacy",
        ],
    )
}
async fn fast(c: &Lcu, path: &str, yes: bool) -> Value {
    if !yes {
        return Value::Null;
    }
    timeout(Duration::from_millis(1550), c.get::<Value>(path))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default()
}
pub async fn snapshot(link: &Link) -> Reply {
    let (key, opt, denied) = link.0.read().unwrap().clone();
    let Some(c) = opt else {
        return Ok(json!({"key":key,"phase":"Offline","denied":denied}));
    };
    let (p, me) = tokio::join!(fast(&c, PHASE, true), fast(&c, ME, true));
    let phase = p.as_str().unwrap_or("Connecting");
    let cs = phase == "ChampSelect";
    let (flow, session, picks, lobby, ready) = tokio::join!(
        fast(&c, FLOW, !matches!(phase, "None" | "Connecting")),
        fast(&c, SELECT, cs),
        fast(&c, PICKS, cs),
        fast(&c, LOBBY, phase == "Lobby"),
        fast(&c, READY, phase == "ReadyCheck")
    );
    link.client(key)?;
    let d = &flow["gameData"];
    let mut draft = select_fields(
        &session,
        &[
            "id",
            "gameId",
            "queueId",
            "localPlayerCellId",
            "benchEnabled",
            "benchChampions",
            "allowSubsetChampionPicks",
            "isCustomGame",
            "isSpectating",
            "timer",
            "trades",
        ],
    );
    draft["myTeam"] = players(&session["myTeam"]);
    draft["theirTeam"] = players(&session["theirTeam"]);
    Ok(json!({"key":key,"me":account(&me),"phase":phase,
        "gameId":d["gameId"],"queueId":d["queue"]["id"],"mode":d["queue"]["gameMode"],
        "custom":d["isCustomGame"],"teamOne":players(&d["teamOne"]),"teamTwo":players(&d["teamTwo"]),
        "selections":players(&d["playerChampionSelections"]),"members":players(&lobby["members"]),
        "draft":draft,"picks":picks,"ready":select_fields(&ready,&["state","playerResponse","declinerIds","timer"])
    }))
}

fn encode(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}
pub fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 160
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
pub async fn read_lcu(link: &Link, key: u32, kind: String, id: String) -> Reply {
    let c = link.client(key)?;
    if kind == "search" {
        let name = id.trim();
        if name.is_empty() || name.chars().count() > 70 {
            return Err("请输入玩家名或游戏名#标签".to_owned());
        }
        if let Some((a, b)) = name.rsplit_once('#') {
            let aliases: Value = c
                .call(
                    Method::POST,
                    "/lol-summoner/v1/summoners/aliases",
                    &json!([{"gameName":a.trim(),"tagLine":b.trim()}]),
                )
                .await
                .map_err(err)?;
            return Ok(account(&aliases[0]));
        }
        let info: Value = c
            .get(&format!("/lol-summoner/v1/summoners?name={}", encode(name)))
            .await
            .map_err(err)?;
        return Ok(account(&info));
    }
    if kind == "icon" && crate::query::asset_path(&id) {
        let (_, data) = c.bytes(&id).await.map_err(err)?;
        if data.len() > 400000 {
            return Err("图标过大".into());
        }
        return Ok(Value::String(format!(
            "data:image/png;base64,{}",
            STANDARD.encode(data)
        )));
    }
    if !id.is_empty() && !valid(&id) {
        return Err("无效的查询编号".into());
    }
    let path = match kind.as_str() {
        "friends" => "/lol-chat/v1/friends".into(),
        "profile" => format!("/lol-summoner/v2/summoners/puuid/{id}"),
        "mastery" => format!("/lol-champion-mastery/v1/{id}/champion-mastery"),
        "rank" => format!("/lol-ranked/v1/ranked-stats/{id}"),
        "history" => {
            format!("/lol-match-history/v1/products/lol/{id}/matches?begIndex=0&endIndex=49")
        }
        "timeline" => format!("/lol-match-history/v1/game-timelines/{id}"),
        "game" => format!("/lol-match-history/v1/games/{id}"),
        "champions" => "/lol-game-data/assets/v1/champion-summary.json".into(),
        "spells" => "/lol-game-data/assets/v1/summoner-spells.json".into(),
        "items" => "/lol-game-data/assets/v1/items.json".into(),
        "perks" => "/lol-game-data/assets/v1/perks.json".into(),
        "styles" => "/lol-game-data/assets/v1/perkstyles.json".into(),
        "grants" => "/lol-rewards/v1/grants?status=PENDING_SELECTION".into(),
        "missions" => "/lol-missions/v1/missions".into(),
        "events" => "/lol-event-hub/v1/events".into(),
        "icon" if id.parse::<u32>().is_ok() => {
            let (_, data) = c
                .bytes(&format!("/lol-game-data/assets/v1/champion-icons/{id}.png"))
                .await
                .map_err(err)?;
            if data.len() > 300000 {
                return Err("图标过大".into());
            }
            return Ok(Value::String(format!(
                "data:image/png;base64,{}",
                STANDARD.encode(data)
            )));
        }
        _ => return Err("无效查询".into()),
    };
    let response: Value = c.get(&path).await.map_err(err)?;
    link.client(key)?;
    if kind == "profile" {
        Ok(account(&response))
    } else {
        Ok(response)
    }
}

fn can_swap(s: &Value, picks: &Value, order: &Value) -> bool {
    let id = order["target"].as_i64().unwrap_or_default();
    let seat = s["localPlayerCellId"].as_i64().unwrap_or(-1);
    let player = s["myTeam"]
        .as_array()
        .and_then(|team| team.iter().find(|p| p["cellId"].as_i64() == Some(seat)));
    let held = player
        .and_then(|p| p["championId"].as_i64())
        .unwrap_or_default();
    let same = if order["session"].as_str().is_some_and(|v| !v.is_empty()) {
        s["id"] == order["session"]
            && (order["gameId"].as_i64().unwrap_or_default() <= 0
                || s["gameId"].as_i64().unwrap_or_default() <= 0
                || s["gameId"] == order["gameId"])
    } else {
        s["gameId"].as_i64().unwrap_or_default() > 0 && s["gameId"] == order["gameId"]
    };
    same && seat >= 0
        && !s["trades"]
            .as_array()
            .is_some_and(|items| items.iter().any(|x| x["state"] == "SENT"))
        && order["seat"] == seat
        && held > 0
        && held != id
        && order["held"] == held
        && id > 0
        && s["isCustomGame"] != true
        && s["isSpectating"] != true
        && s["benchEnabled"] == true
        && (s["timer"]["phase"] == "FINALIZATION"
            || (s["allowSubsetChampionPicks"] != true && s["timer"]["phase"] == "BAN_PICK"))
        && s["benchChampions"]
            .as_array()
            .is_some_and(|arr| arr.iter().any(|b| b["championId"] == id))
        && picks
            .as_array()
            .is_some_and(|arr| arr.iter().any(|v| *v == id))
}
pub async fn act(
    link: &Link,
    key: u32,
    owner: String,
    kind: String,
    data: Value,
    still_current: impl Fn() -> bool,
) -> Reply {
    if !still_current() {
        return Err("操作已取消".into());
    }
    let c = link.client(key)?;
    let started = std::time::Instant::now();
    let (me, phase) = tokio::join!(fast(&c, ME, true), fast(&c, PHASE, true));
    if owner.is_empty() || me["puuid"] != owner {
        return Err("账号已变化，请刷新".into());
    }
    link.client(key)?;
    if !still_current() {
        return Err("操作已取消".into());
    }
    let result = match kind.as_str() {
        "accept" if phase == "ReadyCheck" => {
            let ready = fast(&c, READY, true).await;
            if ready["playerResponse"] != "None" || ready["state"] != "InProgress" {
                return Err("确认阶段已更新".into());
            }
            link.client(key)?;
            c.post("/lol-matchmaking/v1/ready-check/accept", &()).await
        }
        "swap" if phase == "ChampSelect" => {
            let (session, ids) = tokio::join!(fast(&c, SELECT, true), fast(&c, PICKS, true));
            if !still_current()
                || started.elapsed() >= Duration::from_millis(1800)
                || !can_swap(&session, &ids, &data)
            {
                return Err("选人状态已变化，请重新读取".into());
            }
            let id = data["target"].as_i64().unwrap();
            link.client(key)?;
            c.post(&format!("{SELECT}/bench/swap/{id}"), &()).await
        }
        "claim" => return crate::rewards::claim(&c, &data).await,
        "message" if phase == data["phase"] => {
            let text = data["message"].as_str().unwrap_or("").trim();
            if text.is_empty()
                || text.chars().count() > 150
                || text.starts_with('/')
                || text.chars().any(char::is_control)
            {
                return Err("消息需为 1 至 150 字的普通文本".into());
            }
            if phase == "InProgress" {
                return crate::input::send(text).await.map(|()| Value::Null);
            }
            let channel = match phase.as_str() {
                Some("ChampSelect") => "championSelect",
                Some("Lobby") => "customGame",
                _ => return Err("当前阶段无法发送".into()),
            };
            let chats = fast(&c, "/lol-chat/v1/conversations", true).await;
            let conv = chats
                .as_array()
                .and_then(|items| items.iter().find(|x| x["type"] == channel))
                .and_then(|x| x["id"].as_str())
                .ok_or("尚未进入聊天频道")?;
            c.post(
                &format!("/lol-chat/v1/conversations/{}/messages", encode(conv)),
                &json!({"type":"chat","body":text,"id":conv,"isHistorical":false}),
            )
            .await
        }
        _ => return Err("当前阶段已改变".into()),
    };
    result.map(|()| Value::Null).map_err(err)
}
#[cfg(test)]
#[path = "../tests/unit/client.rs"]
mod tests;
