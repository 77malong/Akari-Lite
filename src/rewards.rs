use crate::client::{Reply, valid};
use lcu::Lcu;
use serde_json::{Value, json};
use std::collections::BTreeSet;
const GRANTS: &str = "/lol-rewards/v1/grants?status=PENDING_SELECTION";
const MISSIONS: &str = "/lol-missions/v1/missions";
const EVENTS: &str = "/lol-event-hub/v1/events";
fn check(opts: &Value, field: &str, selected: &Value, max: &Value) -> Result<(), String> {
    let selected = selected.as_array().ok_or("未选择奖励")?;
    let allowed = opts.as_array().ok_or("暂无奖励")?;
    let choices: BTreeSet<_> = selected.iter().filter_map(|s| s.as_str()).collect();
    let count = (max.as_u64().unwrap_or(1).max(1) as usize).min(allowed.len());
    if count == 0
        || count != selected.len()
        || count != choices.len()
        || choices
            .iter()
            .any(|id| id.is_empty() || !allowed.iter().any(|x| x[field] == *id))
    {
        return Err("奖励内容或可选数量已变化，请刷新".into());
    }
    Ok(())
}
pub async fn claim(c: &Lcu, data: &Value) -> Reply {
    // Always re-read the list. Never replay a previous account's selections.
    let kind = data["source"].as_str().unwrap_or("");
    let id = data["id"]
        .as_str()
        .filter(|v| valid(v))
        .ok_or("无效的奖励编号")?;
    let resource = match kind {
        "grants" => GRANTS,
        "missions" => MISSIONS,
        "events" => EVENTS,
        _ => return Err("无效奖励类型".into()),
    };
    let all: Value = c.get(resource).await.map_err(|_| "无法确认领取状态")?;
    let row = all
        .as_array()
        .and_then(|items| {
            items.iter().find(|v| match kind {
                "grants" => v["info"]["id"] == id && v["info"]["status"] == "PENDING_SELECTION",
                "missions" => v["id"] == id && v["status"] == "SELECT_REWARDS",
                _ => {
                    v["eventId"] == id
                        && v["eventInfo"]["unclaimedRewardCount"].as_u64().unwrap_or(0) > 0
                }
            })
        })
        .ok_or("项目已变化，请重新读取")?;
    let choices = &data["choices"];
    let result = match kind {
        "grants" => {
            let group = &row["rewardGroup"];
            check(
                &group["rewards"],
                "id",
                choices,
                &group["selectionStrategyConfig"]["maxSelectionsAllowed"],
            )?;
            c.post(
                &format!("/lol-rewards/v1/grants/{id}/select"),
                &json!({"grantId":id,"rewardGroupId":group["id"],"selections":choices}),
            )
            .await
        }
        "missions" => {
            check(
                &row["rewards"],
                "rewardGroup",
                choices,
                &row["rewardStrategy"]["selectMaxGroupCount"],
            )?;
            c.put(
                &format!("/lol-missions/v1/player/{id}"),
                &json!({"rewardGroups":choices}),
            )
            .await
        }
        _ => {
            c.post(
                &format!("/lol-event-hub/v1/events/{id}/reward-track/claim-all"),
                &(),
            )
            .await
        }
    };
    result.map_err(|_| "领取未确认，请先刷新核对")?;
    Ok(Value::Null)
}
#[cfg(test)]
#[path = "../tests/unit/rewards.rs"]
mod tests;
