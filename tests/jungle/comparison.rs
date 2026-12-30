// Only called explicitly by tests/jungle/backtest.ps1. Model inputs are strictly older.
// Target: first lane takedown participation, never inferred gank attempts.
type Alert = Option<(usize, i64, i64)>;
type Actual = Option<(usize, i64)>;
fn legacy(n: &[Game]) -> (Alert, Option<usize>) {
    let mut lanes = [0; 3];
    let mut times = vec![];
    let mut zone = [0; 3];
    for g in n.iter().filter_map(|x| x.analysis.as_ref()) {
        if g.observed < 3 && g.takedowns.is_empty() {
            continue;
        }
        if let Some(e) = g.takedowns.iter().min_by_key(|e| e.0) {
            lanes[e.1] += 1;
            times.push(e.0)
        }
        if let Some(&(x, y, _)) = g.points.iter().find(|p| p.2 == 3) {
            zone[if (y - x).abs() <= 3500 {
                1
            } else if y > x {
                0
            } else {
                2
            }] += 1;
        }
    }
    let alert =
        baseline::leader(lanes).and_then(|i| baseline::range(&times).map(|(a, b)| (i, a, b)));
    (alert, baseline::leader(zone).map(|i| [0, 2, 1][i]))
}
fn target(v: &V, label: Option<&str>) -> Option<Actual> {
    let pid = num(&v["pid"]);
    let mut events = arr(&v["frames"])
        .iter()
        .flat_map(|f| arr(&f["events"]))
        .filter(|e| {
            e["type"] == "CHAMPION_KILL"
                && (90000..=840000).contains(&num(&e["timestamp"]))
                && (num(&e["killerId"]) == pid
                    || arr(&e["assistingParticipantIds"]).iter().any(|p| p == &pid))
        })
        .collect::<Vec<_>>();
    events.sort_by_key(|e| num(&e["timestamp"]));
    if let Some(code) = label {
        if code == "?" {
            return None;
        }
        if code == "-" {
            return Some(None);
        }
        let lane = "TMB".find(&code[..1]).unwrap();
        let e = events[code[1..].parse::<usize>().unwrap() - 1];
        return Some(Some((lane, num(&e["timestamp"]) / 1000)));
    }
    // Independent conservative proxy for unreviewed cohorts. A wide border
    // is not scored. Do not call production geometry or use predicted labels.
    for e in events {
        let x = e["position"]["x"].as_i64()?;
        let y = e["position"]["y"].as_i64()?;
        let s = x + y;
        if !(5100..=24600).contains(&s) {
            continue;
        }
        let mid = (x - y).abs();
        let top = (x - 1350).abs().min((y - 13600).abs());
        let bot = (x - 13600).abs().min((y - 1350).abs());
        let lane = if top < 820 && y > x + 3500 {
            0
        } else if bot < 820 && x > y + 3500 {
            2
        } else if mid < 1050 && (6400..=23200).contains(&s) {
            1
        } else if top < 1550 || bot < 1550 || mid < 1850 {
            return None;
        } else {
            continue;
        };
        return Some(Some((lane, num(&e["timestamp"]) / 1000)));
    }
    Some(None)
}
#[derive(Default, Debug)]
struct Scores {
    eligible: usize,
    actual: usize,
    alerts: usize,
    lane: usize,
    joint: usize,
    fixed: usize,
    width: i64,
    miss: usize,
    quiet_false: usize,
}
impl Scores {
    fn add(&mut self, pred: Alert, truth: Actual) {
        self.eligible += 1;
        self.actual += usize::from(truth.is_some());
        let Some((i, a, b)) = pred else {
            self.miss += usize::from(truth.is_some());
            return;
        };
        self.alerts += 1;
        self.width += b - a;
        if let Some((lane, t)) = truth {
            self.lane += usize::from(lane == i);
            self.joint += usize::from(lane == i && (a..=b).contains(&t));
            self.fixed += usize::from(lane == i && (2 * t - a - b).abs() <= 180)
        } else {
            self.quiet_false += 1
        }
    }
    fn result(&self) -> V {
        json!({"eligible":self.eligible,"actual":self.actual,"alerts":self.alerts,"lane":self.lane,"joint":self.joint,
            "joint_fixed_180s":self.fixed,"mean_width":self.width as f64/self.alerts.max(1) as f64,"no_alert_positive":self.miss,
            "false_on_quiet":self.quiet_false,"wrong_lane_or_quiet":self.alerts-self.lane})
    }
}
#[test]
#[ignore = "requires a local, anonymized history snapshot"]
fn historical_comparison() {
    let dir = std::path::Path::new(".build/jungle-replay");
    let read_json =
        |n: &str| -> V { serde_json::from_slice(&std::fs::read(dir.join(n)).unwrap()).unwrap() };
    let series = read_json("series.json");
    let review = std::env::var_os("AKARI_JG_REVIEW").is_some();
    let labels = if review {
        read_json("review.json")
    } else {
        V::Null
    };
    let mut index = 0;
    let (mut old, mut new, mut paired0, mut paired1, mut simple) = (
        Scores::default(),
        Scores::default(),
        Scores::default(),
        Scores::default(),
        Scores::default(),
    );
    let (mut unknown, mut short, mut cold) = (0, 0, 0);
    let mut position = [[0usize; 3]; 2]; // available, issued, hit
    let mut paired_position = [0usize; 3];
    let mut binary_position = [0usize; 3];
    let mut extracted = [0usize; 3];
    let mut target_mix = [0usize; 4];
    let mut bottom = [0usize; 3];
    let mut matches = std::collections::HashSet::new();
    let mut unique = std::collections::HashSet::new();
    let mut subjects = vec![];
    for group in arr(&series) {
        let (mut previous, mut legacy_data) = (Vec::<Game>::new(), Vec::<Game>::new());
        let (mut a, mut b) = (Scores::default(), Scores::default());
        for (k, v) in arr(group).iter().enumerate().rev() {
            let rank = num(&v["rank"]);
            let ident = num(&v["match"]);
            unique.insert(ident);
            assert!(previous.iter().all(|g| g.id != ident && g.created > rank));
            let mut g = Game {
                hero: num(&v["hero"]),
                team: num(&v["team"]),
                queue: num(&v["queueId"]),
                pid: num(&v["pid"]),
                valid: true,
                jungler: true,
                id: ident,
                created: rank,
                version: text(&v["gameVersion"]).into(),
                ..Default::default()
            };
            let mut legacy_game = g.clone();
            // rank is ordinal in the original 50 games, including non-jungle matches.
            let limit = legacy_data.partition_point(|g| g.created <= rank + 20);
            let (before, old3) = legacy(&legacy_data[..limit]);
            // Put non-jungle and missing games back as empty rows, so recency
            // weights have the same ordinal offsets as in the live client.
            let empty = Game::default();
            let history =
                (rank + 1..50).map(|r| previous.iter().find(|g| g.created == r).unwrap_or(&empty));
            let scout = Scout::context(history, 0, g.hero, g.team);
            let after = scout.forecast();
            let new3 = scout.third_minute();
            let majority = baseline::leader(scout.openings)
                .and_then(|i| baseline::range(&scout.first).map(|(a, b)| (i, a, b)));
            let code = review.then(|| labels["labels"][index + k].as_str().unwrap());
            let truth = target(v, code);
            let mut covered = [false; 14];
            for f in arr(&v["frames"]) {
                let ts = num(&f["timestamp"]);
                let m = (ts + 30000) / 60000;
                if (1..=14).contains(&m)
                    && (ts - m * 60000).abs() <= 15000
                    && f["participantFrames"][g.pid.to_string()].is_object()
                {
                    covered[m as usize - 1] = true
                }
            }
            if covered.contains(&false) {
                short += 1
            } else if previous
                .iter()
                .filter(|r| r.analysis.as_ref().is_some_and(|j| j.covers(14)))
                .count()
                < 5
            {
                cold += 1
            } else {
                let pf = arr(&v["frames"])
                    .iter()
                    .find(|f| (num(&f["timestamp"]) - 180000).abs() <= 15000)
                    .unwrap();
                let pos = &pf["participantFrames"][g.pid.to_string()]["position"];
                let (x, y) = (num(&pos["x"]), num(&pos["y"]));
                if (x - y).abs() > 2000 && (5100..=24600).contains(&(x + y)) {
                    let truth = usize::from(x > y);
                    for (i, p) in [old3, new3].into_iter().enumerate() {
                        position[i][0] += 1;
                        position[i][1] += usize::from(p.is_some());
                        position[i][2] += usize::from(p == Some(truth))
                    }
                    if let (Some(l), Some(r)) = (old3, new3) {
                        paired_position[0] += 1;
                        paired_position[1] += usize::from(l == truth);
                        paired_position[2] += usize::from(r == truth);
                        if l != 2 {
                            binary_position[0] += 1;
                            binary_position[1] += usize::from(l == truth);
                            binary_position[2] += usize::from(r == truth);
                        }
                    }
                }
                if let Some(truth) = truth {
                    target_mix[truth.map_or(3, |e| e.0)] += 1;
                    if truth.is_some_and(|e| e.0 == 2) {
                        bottom[0] += usize::from(before.is_some());
                        bottom[1] += usize::from(after.is_some());
                        bottom[2] += usize::from(before.is_some() && after.is_some());
                    }
                    matches.insert(ident);
                    old.add(before, truth);
                    new.add(after, truth);
                    simple.add(majority, truth);
                    a.add(before, truth);
                    b.add(after, truth);
                    if before.is_some() && after.is_some() {
                        paired0.add(before, truth);
                        paired1.add(after, truth)
                    }
                } else {
                    unknown += 1
                }
            }
            g.analysis = analyze_time(&g, v);
            legacy_game.analysis = baseline::analyze_time(&legacy_game, v);
            // Separate retrospective check, never fed into prediction.
            if let Some(expected) = truth
                && !covered.contains(&false)
            {
                extracted[0] += 1;
                for (i, row) in [&legacy_game, &g].iter().enumerate() {
                    let found = row
                        .analysis
                        .as_ref()
                        .and_then(|j| j.takedowns.iter().min_by_key(|e| e.0))
                        .map(|e| (e.1, e.0));
                    extracted[i + 1] += usize::from(found == expected);
                }
            }
            previous.insert(0, g);
            legacy_data.insert(0, legacy_game);
        }
        subjects.push(json!([a.result(), b.result()]));
        index += arr(group).len()
    }
    if review {
        assert_eq!(index, arr(&labels["labels"]).len())
    }
    let summary = json!({"review":review,"records":index,"games":unique.len(),"actors":subjects.len(),"missing_14":short,"warmup":cold,"ambiguous":unknown,"scored_games":matches.len(),
        "old":old.result(),"new":new.result(),"simple":simple.result(),"paired_old":paired0.result(),"paired_new":paired1.result(),
        "extraction":extracted,"truth_distribution":target_mix,"bottom_hits_old_new_both":bottom,
        "pos3":position,"paired_pos3":paired_position,"paired_binary_pos3":binary_position});
    println!("COMPARISON {summary}");
    let name = if review {
        "review-report.json"
    } else {
        "coordinates-report.json"
    };
    std::fs::write(
        dir.join(name),
        serde_json::to_vec_pretty(&json!({"summary":summary,"per_subject":subjects})).unwrap(),
    )
    .unwrap();
    assert_eq!(old.eligible + short + cold + unknown, index);
    assert!(
        old.eligible > 0,
        "Need at least one subject with sufficient earlier games"
    );
}
