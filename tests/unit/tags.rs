
use super::*;
fn names(m: &Metrics, wr: f64, score: f64, jungle: bool) -> Vec<String> {
    let mut strip = Strip {
        mask: ALL,
        ..Default::default()
    };
    let a = Summary {
        n: m.n,
        score,
        wr,
        ..Default::default()
    };
    perf(&mut strip, m, &a, jungle);
    assert!(strip.rows.iter().all(|c| c.left + c.wide <= 222));
    assert!(strip.rows.windows(2).all(|p| p[0].kind < p[1].kind));
    strip.rows.iter().map(|c| c.title.to_string()).collect()
}
#[test]
fn tags_obey_v6_thresholds_and_missing_values() {
    assert_eq!(DEFAULT.count_ones(), 13);
    assert_eq!(ALL.count_ones(), 21);
    let mut m = Metrics {
        n: 8,
        flash: [2, 6],
        streak: 3,
        ..Default::default()
    };
    let has = |s: &[String], t: &str| s.iter().any(|v| v == t);
    for (value, want) in [
        (0.99, "难抓"),
        (1.0, ""),
        (1.49, ""),
        (1.5, "好抓"),
        (2., "好抓"),
        (2.01, "非常好抓"),
    ] {
        m.early = Some(value);
        m.early_n = 8;
        let n = names(&m, 0.6, 8., false);
        assert_eq!(
            n.iter()
                .find(|v| v.ends_with("抓"))
                .map(String::as_str)
                .unwrap_or_default(),
            want
        );
        assert!(!names(&m, 0.6, 8., true).iter().any(|v| v.ends_with("抓")));
        assert!(has(&n, "闪现异位") && has(&n, "3 连胜") && has(&n, "通天代"));
        assert!(
            !n.iter()
                .any(|v| v.contains("问号") || v.contains("单杀") || v.contains("视野分"))
        );
    }
    m.flash = [8, 0];
    m.streak = -3;
    m.n = 5;
    m.pings = Some(0.);
    m.solo = Some(1.5);
    for (eff, want) in [(0.64, "打工"), (0.65, ""), (1.35, ""), (1.36, "K 头")] {
        m.efficiency = Some(eff);
        let n = names(&m, 0.4, 6.5, false);
        assert_eq!(
            n.iter()
                .find(|v| v.as_str() == "K 头" || v.as_str() == "打工")
                .map(String::as_str)
                .unwrap_or_default(),
            want
        );
        assert!(
            has(&n, "优异") && has(&n, "3 连败") && has(&n, "问号 0 次") && has(&n, "1.5 单杀")
        );
        assert!(!has(&n, "闪现异位"));
    }
}
#[test]
fn no_gank_label_without_evidence() {
    let mut g = Game {
        pid: 5,
        ..Default::default()
    };
    g.facts.lanes = true;
    let v = serde_json::json!({"frames":[{"events":[{"type":"CHAMPION_KILL","victimId":5,"timestamp":900000,"assistingParticipantIds":[9]},{"type":"CHAMPION_KILL","victimId":5,"timestamp":900001,"killerId":9}]}]});
    crate::facts::timeline(&mut g, &v);
    assert_eq!(g.facts.early, None);
    g.facts.enemy_jg.push(9);
    crate::facts::timeline(&mut g, &v);
    assert_eq!(g.facts.early, Some(1));
}
