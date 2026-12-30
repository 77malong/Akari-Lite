use super::*;
#[test]
fn bounded_and_isolated() {
    let mut cache = Store::default();
    let j = Jungle {
        n: 1,
        observed: 14,
        ..Default::default()
    };
    for n in 0..514 {
        cache.insert(n, &j)
    }
    assert_eq!(cache.entries.len(), 512);
    assert!(cache.find(1).is_none());
    let g = Game {
        pid: 2,
        id: 10,
        created: 1000,
        hero: 104,
        team: 100,
        ..Default::default()
    };
    let k = key("HN1", &g).unwrap();
    assert_ne!(Some(k), key("HN10", &g));
    assert_ne!(
        Some(k),
        key(
            "HN1",
            &Game {
                pid: 3,
                ..g.clone()
            }
        )
    );
    cache.insert(k, &j);
    let file = std::env::temp_dir().join(format!(
        "akari-jungle-cache-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    cache.save(&file).unwrap();
    let mut loaded = Store::load(&file);
    assert!(loaded.find(k).unwrap().covers(14));
    loaded.insert(
        k,
        &Jungle {
            opening: Some(99),
            ..j
        },
    );
    loaded.save(&file).unwrap();
    assert!(Store::load(&file).find(k).is_none());
    std::fs::write(&file, b"[").unwrap();
    assert!(Store::load(&file).entries.is_empty());
    std::fs::remove_file(file).unwrap();
}
