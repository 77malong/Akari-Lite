
use super::*;
#[test]
fn only_current_bench() {
    let mut s = json!({"id":"r","gameId":12,"localPlayerCellId":0,"myTeam":[{"cellId":0,"championId":53}],"benchEnabled":true,"benchChampions":[{"championId":104}],"timer":{"phase":"FINALIZATION"},"allowSubsetChampionPicks":true});
    let req = json!({"target":104,"seat":0,"session":"r","held":53});
    assert!(can_swap(&s, &json!([104]), &req));
    assert!(!can_swap(&s, &json!([]), &req));
    let mut stale = req.clone();
    stale["gameId"] = json!(10);
    assert!(!can_swap(&s, &json!([104]), &stale));
    s["trades"] = json!([{"state":"SENT"}]);
    assert!(!can_swap(&s, &json!([104]), &req));
    s["trades"] = json!([]);
    s["isSpectating"] = json!(false);
    for (path, v) in [
        ("/id", json!("r2")),
        ("/localPlayerCellId", json!(1)),
        ("/myTeam/0/championId", json!(0)),
        ("/timer/phase", json!("BAN_PICK")),
        ("/benchChampions", json!([])),
        ("/isSpectating", json!(true)),
    ] {
        let orig = s.clone();
        *s.pointer_mut(path).unwrap() = v;
        assert!(!can_swap(&s, &json!([104]), &req));
        s = orig;
    }
}
#[test]
fn hidden_players_are_not_queried() {
    let x = players(
        &json!([{"puuid":"hidden","nameVisibilityType":"HIDDEN","obfuscatedPuuid":"other","championId":22}]),
    );
    assert!(x[0]["puuid"].is_null());
    assert!(x[0]["obfuscatedPuuid"].is_null());
}
