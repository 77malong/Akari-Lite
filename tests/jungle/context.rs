use super::*;

fn at(start: i64) -> Input {
    Input {
        now: start - 15,
        start,
        team: 100,
        lane: Some(2),
        alternative: None,
        probability: 0.20,
        intent: Some(0.4),
    }
}
fn quiet() -> Signals {
    Signals {
        kills: Some(0),
        assists: Some(0),
        deaths: Some(0),
        ..Default::default()
    }
}

#[test]
fn unknowns_do_not_imply_a_quiet_map() {
    let x = at(180);
    for s in [
        Signals::default(),
        Signals {
            items: Some(3),
            cs: Some(22),
            level: Some(4),
            death: Some(x.now + 2),
            ka: Some(x.now + 1),
            fight: Some(x.now + 2),
            ..Default::default()
        },
    ] {
        let p = estimate(x, s);
        assert_eq!(p.probability, x.probability);
        assert_eq!(p.intent, x.intent);
        assert_eq!(p.lane, x.lane);
    }
    let pre = Input { now: 61, ..at(120) };
    assert_eq!(estimate(pre, quiet()).intent, pre.intent);
}
#[test]
fn announced_participation_is_not_proof_of_a_lane_kill() {
    let x = at(180);
    let early = estimate(
        x,
        Signals {
            ka: Some(150),
            ..quiet()
        },
    );
    assert!(early.probability > 0. && early.probability < x.probability);
    assert!(early.intent.unwrap() < estimate(x, quiet()).intent.unwrap());
    assert!(estimate(x, quiet()).probability > x.probability);
    let s = Signals {
        ka: Some(150),
        assists: Some(1),
        ..quiet()
    };
    let late = at(480);
    assert_eq!(estimate(late, s).probability, late.probability);
    assert!(estimate(late, s).intent.is_none());
}
#[test]
fn respawn_clips_unavailable_period_and_does_not_select_another_lane() {
    let x = Input {
        alternative: Some(0),
        ..at(480)
    };
    let sig = Signals {
        dead: Some(true),
        respawn: Some(80),
        fight: Some(465),
        ..quiet()
    };
    assert_eq!(estimate(x, sig).probability, 0.);
    assert_eq!(estimate(x, sig).lane, Some(2));
    let again = Signals {
        respawn: Some(30),
        ..sig
    };
    assert!((estimate(x, again).probability - 0.0975).abs() < 1e-6);
    let alive = Signals {
        dead: Some(false),
        ..sig
    };
    assert_eq!(estimate(x, alive).lane, Some(0));
    assert_eq!(
        estimate(
            x,
            Signals {
                fight: Some(434),
                ..alive
            }
        )
        .lane,
        Some(2)
    );
    assert_eq!(estimate(at(480), alive).lane, Some(2));
}
#[test]
fn early_progress_requires_both_fields_within_the_observation_window() {
    let x = at(180);
    let mut s = Signals {
        cs: Some(8),
        level: Some(2),
        ..quiet()
    };
    s.observe_progress(120);
    assert!(!s.early_progress);
    s.level = Some(3);
    s.observe_progress(126);
    assert!(!s.early_progress);
    s.observe_progress(125);
    assert!(s.early_progress);
    assert!(estimate(x, s).probability > estimate(x, quiet()).probability);
    assert_eq!(estimate(at(240), s), estimate(at(240), quiet()));
    let p = Signals { ka: Some(130), ..s };
    assert_eq!(
        estimate(x, p),
        estimate(
            x,
            Signals {
                early_progress: false,
                ..p
            }
        )
    );
}
#[test]
fn recent_dragon_only_affects_late_time_estimates() {
    let late = at(600);
    let s = Signals {
        dragon: Some(525),
        ..quiet()
    };
    let y = estimate(late, s);
    assert!(y.probability > late.probability);
    assert_eq!(y.lane, late.lane);
    assert_eq!(
        estimate(
            late,
            Signals {
                dragon: Some(524),
                ..s
            }
        ),
        estimate(late, quiet())
    );
    assert_eq!(estimate(at(540), s), estimate(at(540), quiet()));
}
#[test]
fn legacy_preferences_keep_context_disabled() {
    let p: crate::state::Prefs = serde_json::from_str(r#"{"all_jungle":true}"#).unwrap();
    assert!(p.all_jungle);
    assert!(!p.live_context);
}
