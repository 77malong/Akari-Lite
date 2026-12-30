use super::*;

fn row(t: i64, lane: usize) -> Jungle {
    Jungle {
        n: 1,
        observed: 14,
        clear: Some((180, 240)),
        points: vec![(9000, 3400, 2), (2700, 9900, 3), (7000, 7000, 4)],
        takedowns: if t > 0 { vec![(t, lane, 0, 0)] } else { vec![] },
        first_support: Some(true),
        ..Default::default()
    }
}

#[test]
fn early_direction_mirrors_once_and_changes_at_three() {
    let mut p = Plan::default();
    for _ in 0..4 {
        p.record(&row(150, 2), false, 100, 200);
    }
    assert_eq!(p.pick(60), None);
    assert_eq!(p.pick(180), None);
    p.record(&row(0, 0), false, 100, 200);
    assert_eq!(p.pick(60), Some((0, 120)));
    assert_eq!(p.phase(89), None);
    assert_eq!(p.phase(179), Some(0));
    assert_eq!(p.phase(180), Some(2));
    assert_eq!(p.phase(240), Some(2));
    assert_eq!(p.phase(841), None);
    assert_eq!(p.pick(180), Some((0, 120)));
    assert_eq!(p.count(120, 60, Some(0)), 4);
    assert_eq!(p.traced, 5);
    assert_eq!(p.moved, 5);
    assert_eq!(p.early_visit, 5);
    assert_eq!(p.shared, 4);
    assert_eq!(p.sequence, [4, 0, 0]);
}
#[test]
fn mid_and_late_visits_do_not_mirror_or_count_twice() {
    let mut p = Plan::default();
    for (t, l) in [
        (145, 1),
        (179, 1),
        (180, 1),
        (225, 1),
        (240, 0),
        (310, 0),
        (330, 0),
    ] {
        let mut j = row(t, l);
        j.takedowns.push((355, 2, 0, 0));
        if t == 145 {
            j.first_support = None
        }
        p.record(&j, true, 200, 100);
    }
    assert_eq!(p.count(120, 60, Some(1)), 2);
    assert_eq!(p.count(240, 120, Some(0)), 3);
    assert_eq!(p.count(240, 120, Some(2)), 0);
    assert_eq!(p.sequence, [2, 3, 2]);
    assert_eq!((p.early, p.known, p.shared), (4, 3, 3));
    assert_eq!(p.phase(179), Some(0));
    assert_eq!(p.pick(180), Some((1, 120)));
    assert_eq!(p.later(165), Some((0, 180)));
    assert_eq!(p.later(225), None);
    assert_eq!(p.later(646), None);
    assert_eq!(p.steps().len(), 7);
}
#[test]
fn later_windows_exclude_earlier_fights_and_retain_quiet_games() {
    let mut p = Plan::default();
    for (t, l) in [
        (139, 2),
        (150, 2),
        (160, 2),
        (233, 1),
        (399, 0),
        (427, 0),
        (471, 0),
        (0, 0),
        (0, 0),
    ] {
        p.record(&row(t, l), false, 100, 100);
    }
    assert_eq!(p.pick(180), Some((2, 120)));
    assert_eq!(p.remaining(165), 6);
    assert_eq!(p.remaining(345), 5);
    assert_eq!(p.later(345), Some((0, 360)));
    assert!(p.steps()[4].sub.contains("3/5"));
    assert!(p.steps()[4].sub.contains("协同 3"));
    assert!(p.later(465).is_none());
    assert_eq!(p.pick(61), None);
}
#[test]
fn no_target_team_or_no_coordinates_never_invent_an_opening() {
    for team in [0, 100] {
        let mut p = Plan::default();
        let mut j = row(0, 1);
        if team == 100 {
            j.points.clear()
        }
        for _ in 0..6 {
            p.record(&j, false, 100, team)
        }
        assert_eq!(p.pick(60), None);
        assert_eq!(p.pick(180), None);
        assert_eq!(p.sequence, [0; 3]);
        assert_eq!(p.early, 0);
        assert_eq!(p.clear(), Some((180, 240)));
        assert!(p.steps()[0].mid.contains("0/6"));
    }
}

#[test]
fn observed_third_minute_can_disagree_with_a_crossing_and_mirrors_once() {
    let mut p = Plan::default();
    let mut g = row(195, 2);
    g.points[1] = (9200, 4000, 3);
    for _ in 0..5 {
        p.record(&g, true, 100, 200);
    }
    assert_eq!(p.phase(180), Some(2)); // 0.3.4 assumes a crossing
    assert_eq!(p.timed(120), Some(0));
    assert_eq!(p.timed(180), Some(0));
    assert!(p.focus(180));
    let slots = p.bands();
    assert_eq!(slots.len(), 12);
    assert!(slots[1].mid.contains("上 5"));
    assert_eq!(slots[11].mark, "13:00–14:00");
    for t in [90, 121, 840] {
        assert_eq!(p.chance(t), None);
        assert_eq!(p.timed(t), None);
        assert!(!p.focus(t));
    }
}

#[test]
fn shared_probability_omits_unknown_assists_and_retains_quiet_games() {
    let mut p = Plan::default();
    let mut unknown = row(138, 0);
    unknown.first_support = None;
    p.record(&unknown, true, 100, 100);
    assert!(p.bands()[0].hot.contains("不足"));
    assert!(p.chance(120).is_none());
    for _ in 0..4 {
        p.record(&row(0, 0), false, 100, 100);
    }
    assert_eq!(p.intent(), None);
    p.record(&row(239, 2), true, 100, 100);
    p.record(&row(240, 2), false, 100, 100);
    assert_eq!(p.intent(), Some(10. / 27.));
    assert_eq!(p.chance(180), Some(6. / 29.));
    assert!(!p.focus(180));
}

#[test]
fn chain_crossing_five_minutes_is_not_a_new_fight_and_keeps_absolute_lanes() {
    let mut p = Plan::default();
    let mut g = row(295, 1);
    for t in [310, 335, 360, 390, 395, 425, 455, 840] {
        g.takedowns.push((t, 0, 0, 0));
    }
    for _ in 0..5 {
        p.record(&g, false, 100, 200);
    }
    let slots = p.bands();
    assert!(slots[3].mid.contains("未记录 5"));
    assert!(slots[4].mid.contains("上 5"));
    assert!(slots[5].mid.contains("上 5"));
    assert!(slots[11].mid.contains("未记录 5"));
    assert_eq!(p.timed(300), Some(0));
    assert!(p.focus(300));
    assert_eq!(p.chance(300), Some(28. / 115.));
    assert_eq!(p.timed(480), Some(2));
    assert!(!p.focus(480));
}

#[test]
fn late_direction_needs_support_in_both_halves_of_the_history() {
    for (order, expected) in [
        ([1, 1, 1, 1, 1, 2, 3, 3, 3, 3], 2),
        ([3, 3, 3, 3, 2, 1, 1, 1, 1, 1], 2),
        ([1, 1, 3, 3, 2, 1, 1, 1, 3, 3], 1),
    ] {
        let mut plan = Plan::default();
        for lane in order {
            plan.record(&row(if lane == 3 { 0 } else { 492 }, lane), false, 100, 100);
        }
        assert_eq!(plan.timed(480), Some(expected));
        assert_eq!(plan.timed(540), Some(expected));
        assert_eq!(plan.timed(600), Some(2));
    }
}
