//! Bounded, disposable cache of derived game statistics. No raw player ID,
//! login material, profile or network response is included in the file.
use crate::analysis::{Game, Jungle};
use std::{
    collections::{VecDeque, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

const LIMIT: usize = 512;
#[cfg(test)]
#[path = "../tests/jungle/cache.rs"]
mod tests;
const BYTES: u64 = 2 * 1024 * 1024;
#[derive(Default)]
struct Store {
    entries: VecDeque<(u64, Jungle)>,
    dirty: bool,
    paused: bool,
}
impl Store {
    fn load(path: &Path) -> Self {
        let entries = std::fs::metadata(path)
            .ok()
            .filter(|m| m.is_file() && m.len() <= BYTES)
            .and_then(|_| std::fs::read(path).ok())
            .and_then(|b| serde_json::from_slice::<VecDeque<(u64, Jungle)>>(&b).ok())
            .filter(|v| v.len() <= LIMIT)
            .unwrap_or_default();
        Self {
            entries,
            ..Self::default()
        }
    }
    fn find(&self, key: u64) -> Option<Jungle> {
        let j = &self.entries.iter().rev().find(|(k, _)| *k == key)?.1;
        // The cache can be edited or stale. Never trust indices from disk.
        (j.n == 1
            && j.covers(4)
            && j.opening.is_none_or(|v| v < 2)
            && crate::jungle::clear::valid(j)
            && j.points
                .iter()
                .all(|&(x, y, m)| m <= 14 && (0..=16000).contains(&x) && (0..=16000).contains(&y))
            && j.takedowns.windows(2).all(|pair| pair[0].0 <= pair[1].0)
            && j.takedowns
                .iter()
                .all(|&(t, i, _, _)| i < 3 && (90..=840).contains(&t)))
        .then(|| j.clone())
    }
    fn insert(&mut self, key: u64, j: &Jungle) {
        if self.paused {
            return;
        }
        self.entries.retain(|(k, _)| *k != key);
        if self.entries.len() >= LIMIT {
            self.entries.pop_front();
        }
        self.entries.push_back((key, j.clone()));
        self.dirty = true;
    }
    fn save(&mut self, path: &Path) -> std::io::Result<()> {
        if !self.dirty || self.paused {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&self.entries)?;
        if bytes.len() as u64 > BYTES {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&temp, bytes)?;
        if let Err(e) = std::fs::rename(&temp, path) {
            let _ = std::fs::remove_file(&temp);
            return Err(e);
        }
        self.dirty = false;
        Ok(())
    }
}
fn path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    dir.is_absolute()
        .then(|| dir.join("Akari-Lite").join("jungle-v1.json"))
}
fn store() -> &'static Mutex<Store> {
    static CACHE: OnceLock<Mutex<Store>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(path().map_or_else(Store::default, |p| Store::load(&p))))
}
pub fn key(platform: &str, g: &Game) -> Option<u64> {
    if platform.is_empty() || g.id <= 0 || g.created <= 0 || !(1..=10).contains(&g.pid) {
        return None;
    }
    let mut h = DefaultHasher::new();
    // v1 rows have no jungle-CS or first-takedown participation evidence.
    (2u8, platform, g.id, g.created, g.pid, g.team, g.hero).hash(&mut h);
    Some(h.finish())
}
pub fn get(key: u64) -> Option<Jungle> {
    store().lock().ok()?.find(key)
}
pub fn put(key: u64, j: &Jungle) {
    if let Ok(mut s) = store().lock() {
        s.insert(key, j)
    }
}
pub fn flush() {
    if let Some(p) = path()
        && let Ok(mut s) = store().lock()
    {
        let _ = s.save(&p);
    }
}
pub fn clear() -> bool {
    let Ok(mut s) = store().lock() else {
        return false;
    };
    *s = Store {
        paused: true,
        ..Store::default()
    };
    path().is_none_or(|p| match std::fs::remove_file(p) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    })
}
