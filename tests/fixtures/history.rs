use super::*;
pub(super) fn board(s: &State, g: &Game, owner: &str) -> Vec<Line> {
    let mut group = vec![];
    for (i, seat) in s.people.iter().enumerate() {
        if let Some(person) = s.profiles.get(&seat.id) {
            let Some(other) = person.games.first() else {
                continue;
            };
            let mine = seat.id == owner;
            let mut row = Line::new(&seat.id, if mine { g } else { other });
            row.team = if (i < 5) == s.people.iter().take(5).any(|m| owner == m.id) {
                g.team
            } else {
                300 - g.team
            };
            row.win = (row.team == g.team) == g.win;
            row.pid = i as i64 + 1;
            row.objectives = if row.team == 100 {
                "塔 4    龙 2    男爵 0"
            } else {
                "塔 7    龙 3    男爵 1"
            }
            .into();
            if !mine {
                row.hero = seat.hero;
            }
            group.push(row);
        }
    }
    group.sort_by_key(|r| (r.team, r.role));
    group
}
pub(super) fn review(g: &Game, group: &[Line]) -> Review {
    let mut r = Review::default();
    r.events = vec![
        (173, 1, 8, "击杀".into()),
        (215, 3, 7, "击杀".into()),
        (397, 6, 0, "击杀小龙".into()),
        (513, 1, 0, "击杀巢虫".into()),
        (630, 5, 0, "摧毁防御塔".into()),
    ];
    r.logs = vec![
        (Some((3400, 9450)), "物理 319    魔法 204    真实 35".into()),
        (Some((12000, 3050)), "物理 460    魔法 58    真实 0".into()),
        (Some((9830, 4410)), String::new()),
        (Some((5090, 10520)), String::new()),
        (Some((6500, 7220)), String::new()),
    ];
    for p in group {
        for (i, skill) in ["Q", "E", "W", "Q", "Q", "R"].iter().enumerate() {
            r.skills
                .push((38 + i as i64 * 59, p.pid, skill.to_string()))
        }
    }
    for t in 1..=g.seconds / 60 {
        for p in group {
            let n = p.pid;
            let factor = t * (n + 14);
            r.samples.push((
                t * 60,
                n,
                [
                    Some(
                        480 + t * 300
                            + (t * (n + 8) % 7) * 29
                            + t * (n % 3) * 9
                            + if p.team == 100 {
                                (t * 37) % 310
                            } else {
                                (t * 43) % 280
                            },
                    ),
                    Some(factor * 19),
                    Some(t * 4 + t * n / 4),
                    Some(factor * 41),
                    Some(factor * 33),
                ],
            ));
        }
        let mut totals = [t * 60, 0, 0, 0, 0];
        for (_, pid, values) in r.samples.iter().rev().take(group.len()) {
            let side = if group.iter().any(|p| p.pid == *pid && p.team == 100) {
                1
            } else {
                2
            };
            totals[side] += values[0].unwrap_or_default();
            totals[side + 2] += values[1].unwrap_or_default()
        }
        r.chart.push(totals);
    }
    r
}
