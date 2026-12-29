use crate::client::Reply;
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;
// Public champion statistics only. No account data or LCU headers are sent.
pub async fn guide(kind: String, mode: String, id: u32, position: String) -> Reply {
    static HTTP: OnceLock<reqwest::Client> = OnceLock::new();
    if !matches!(mode.as_str(), "ranked" | "aram" | "urf" | "arena")
        || !matches!(
            position.as_str(),
            "none" | "top" | "jungle" | "mid" | "adc" | "support"
        )
    {
        return Err("模式不支持".into());
    }
    let base = "https://lol-api-champion.op.gg/api";
    let url = match kind.as_str() {
        "list" => format!("{base}/global/champions/{mode}"),
        "mayhem" => format!("{base}/contents/tiers?type=aram_mayhem"),
        "augments" => format!("{base}/contents/stats/champions/{id}/aram-augments"),
        "labels" => "https://game.gtimg.cn/images/lol/act/img/js/kiwi/kiwi_augments.json".into(),
        "build" if mode == "arena" => format!("{base}/global/champions/arena/{id}"),
        "build" => format!("{base}/global/champions/{mode}/{id}/{position}"),
        _ => return Err("无此推荐类型".into()),
    };
    let http = HTTP.get_or_init(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(9))
            .build()
            .expect("HTTPS client")
    });
    let body = http
        .get(&url)
        .send()
        .await
        .and_then(|x| x.error_for_status())
        .map_err(|_| "推荐服务不可用")?
        .bytes()
        .await
        .map_err(|_| "未能读取推荐")?;
    let mut data: Value = serde_json::from_slice(&body).map_err(|_| "推荐格式有变化")?;
    if kind == "labels" {
        Ok(data)
    } else {
        Ok(data["data"].take())
    }
}
