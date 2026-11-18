//! The shop's saved builds (1.7.5-dev3, the My builds tab): up to six per
//! champion, shown numbered 1 to 6 in the order saved, and the items the
//! champion held at the end of its last match. Kept in `builds.json` next to
//! controls.json.
//!
//! Items are the game's item keys, never catalogue positions, so a build
//! survives an item mod being switched off and on (the shop skips what the
//! game does not have). Each saved build keeps an `id` and its `wins` and
//! `losses` (1.7.5-dev4): a match's result goes to the build last loaded in
//! it, and to the last-match record (`won`). A file that cannot be read is
//! never overwritten: saving is refused until it is fixed or removed.
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Mutex, OnceLock,
    },
};

/// Saved builds per champion.
pub const MAX: usize = 6;
const FILE: &str = "builds.json";
/// A larger file is not read (and so never overwritten).
const LIMIT: usize = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Build {
    pub id: u64,
    pub items: Vec<String>,
    pub wins: u64,
    pub losses: u64,
}
/// What the champion held in one match (the latest sample of it).
#[derive(Clone, Debug, PartialEq)]
pub struct Played {
    /// The match: seed, match id and set, as `native_timing::MatchKey`.
    pub key: String,
    pub items: Vec<String>,
    /// The result, once the result screen showed it.
    pub won: Option<bool>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Champion {
    /// Oldest first: shown as builds 1 to 6.
    pub saved: Vec<Build>,
    /// The latest match with this champion, and the one before it.
    pub last: Option<Played>,
    pub previous: Option<Played>,
}
impl Champion {
    /// The match the last-match card shows: never the one being played.
    pub fn last_match(&self, current: Option<&str>) -> Option<&Played> {
        match &self.last {
            Some(last) if Some(last.key.as_str()) == current => self.previous.as_ref(),
            last => last.as_ref(),
        }
    }
    /// The saved build (1 to 6) holding exactly these items.
    pub fn number_of(&self, items: &[String]) -> Option<usize> {
        self.saved
            .iter()
            .position(|b| b.items == items)
            .map(|i| i + 1)
    }
}
/// The match key as stored.
pub fn match_key(key: crate::native_timing::MatchKey) -> String {
    format!("{}-{}-{}", key.0, key.1, key.2)
}

/// What a save did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    /// Saved as this build number.
    Added(usize),
    /// The same items are already this build number.
    Already(usize),
    /// Six builds saved already.
    Full,
    /// No items to save.
    Empty,
}

#[derive(Debug, Default, PartialEq)]
pub struct Store {
    champions: BTreeMap<String, Champion>,
    next_id: u64,
}
impl Store {
    /// None when the file is not a builds file this version can read.
    fn parse(bytes: &[u8]) -> Option<Store> {
        let value: Value = serde_json::from_slice(bytes).ok()?;
        let keys = |v: &Value| -> Option<Vec<String>> {
            v.as_array()?
                .iter()
                .map(|k| k.as_str().map(str::to_owned))
                .collect()
        };
        let played = |v: Option<&Value>| -> Option<Option<Played>> {
            match v {
                None | Some(Value::Null) => Some(None),
                Some(v) => Some(Some(Played {
                    key: v.get("match")?.as_str()?.to_owned(),
                    items: keys(v.get("items")?)?,
                    won: v.get("won").and_then(Value::as_bool),
                })),
            }
        };
        let mut store = Store {
            next_id: value.get("next_id").and_then(Value::as_u64).unwrap_or(1),
            ..Store::default()
        };
        for (name, c) in value.get("champions")?.as_object()? {
            let saved = c
                .get("saved")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .map(|b| {
                            Some(Build {
                                id: b.get("id")?.as_u64()?,
                                items: keys(b.get("items")?)?,
                                wins: b.get("wins").and_then(Value::as_u64).unwrap_or(0),
                                losses: b.get("losses").and_then(Value::as_u64).unwrap_or(0),
                            })
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .unwrap_or(Some(Vec::new()))?;
            let champion = Champion {
                saved,
                last: played(c.get("last"))?,
                previous: played(c.get("previous"))?,
            };
            store.next_id = champion
                .saved
                .iter()
                .map(|b| b.id + 1)
                .fold(store.next_id, u64::max);
            store.champions.insert(name.clone(), champion);
        }
        Some(store)
    }
    fn to_json(&self) -> Value {
        let played = |p: &Option<Played>| {
            p.as_ref().map_or(
                Value::Null,
                |p| json!({ "match": p.key, "items": p.items, "won": p.won }),
            )
        };
        let champions: serde_json::Map<String, Value> = self
            .champions
            .iter()
            .map(|(name, c)| {
                (
                    name.clone(),
                    json!({
                        "saved": c.saved.iter().map(|b| json!({
                            "id": b.id, "items": b.items, "wins": b.wins, "losses": b.losses,
                        })).collect::<Vec<_>>(),
                        "last": played(&c.last),
                        "previous": played(&c.previous),
                    }),
                )
            })
            .collect();
        json!({ "version": 1, "next_id": self.next_id, "champions": champions })
    }
    pub fn champion(&self, name: &str) -> Champion {
        self.champions.get(name).cloned().unwrap_or_default()
    }
    /// Save `items` as the champion's next build, unless already saved; a
    /// kept last match starts with its own result.
    pub fn save(&mut self, name: &str, items: Vec<String>, won: Option<bool>) -> Saved {
        if items.is_empty() {
            return Saved::Empty;
        }
        let id = self.next_id.max(1);
        let c = self.champions.entry(name.to_owned()).or_default();
        if let Some(n) = c.number_of(&items) {
            return Saved::Already(n);
        }
        if c.saved.len() >= MAX {
            return Saved::Full;
        }
        c.saved.push(Build {
            id,
            items,
            wins: u64::from(won == Some(true)),
            losses: u64::from(won == Some(false)),
        });
        let number = c.saved.len();
        self.next_id = id + 1;
        Saved::Added(number)
    }
    /// Delete build `index` (0-based); the list before it, for Undo.
    pub fn delete(&mut self, name: &str, index: usize) -> Option<Vec<Build>> {
        let c = self.champions.get_mut(name)?;
        if index >= c.saved.len() {
            return None;
        }
        let before = c.saved.clone();
        c.saved.remove(index);
        Some(before)
    }
    /// Undo of a delete: the champion's list as it was.
    pub fn set_saved(&mut self, name: &str, saved: Vec<Build>) {
        self.champions.entry(name.to_owned()).or_default().saved = saved;
    }
    /// The champion holds `items` in match `key`. False when nothing changed.
    pub fn record(&mut self, name: &str, key: &str, items: Vec<String>) -> bool {
        let c = self.champions.entry(name.to_owned()).or_default();
        match &mut c.last {
            Some(last) if last.key == key => {
                if last.items == items {
                    return false;
                }
                last.items = items;
            }
            last => {
                c.previous = last.take();
                *last = Some(Played {
                    key: key.to_owned(),
                    items,
                    won: None,
                });
            }
        }
        true
    }
    /// The result of match `key`: on the champion's record of that match,
    /// and on saved build `build` (its id) while it exists. The caller
    /// credits each match once.
    pub fn result(&mut self, name: &str, key: &str, build: Option<u64>, won: bool) -> bool {
        let c = self.champions.entry(name.to_owned()).or_default();
        let mut changed = false;
        for played in [&mut c.last, &mut c.previous].into_iter().flatten() {
            if played.key == key && played.won.is_none() {
                played.won = Some(won);
                changed = true;
            }
        }
        if let Some(b) = build.and_then(|id| c.saved.iter_mut().find(|b| b.id == id)) {
            if won {
                b.wins += 1;
            } else {
                b.losses += 1;
            }
            changed = true;
        }
        changed
    }
}

/// The builds file's folder and contents, read on first use.
struct Loaded {
    root: Option<PathBuf>,
    /// None: the file could not be read; nothing is saved over it.
    store: Option<Store>,
}
static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);
/// Bumped on every change, so the shop window reads again only then.
static REVISION: AtomicU64 = AtomicU64::new(1);

pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}
fn read(root: Option<&Path>) -> Option<Store> {
    let Some(root) = root else {
        return Some(Store::default());
    };
    match std::fs::read(root.join(FILE)) {
        Ok(bytes) if bytes.len() <= LIMIT => Store::parse(&bytes),
        Ok(_) => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Store::default()),
        Err(_) => None,
    }
}
fn with<R>(root: Option<&Path>, f: impl FnOnce(&mut Option<Store>) -> R) -> R {
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if loaded.as_ref().is_none_or(|l| l.root.as_deref() != root) {
        *loaded = Some(Loaded {
            root: root.map(Path::to_path_buf),
            store: read(root),
        });
    }
    f(&mut loaded.as_mut().expect("loaded above").store)
}
/// The champion's builds (empty when the file cannot be read).
pub fn champion(root: Option<&Path>, name: &str) -> Champion {
    with(root, |store| {
        store.as_ref().map(|s| s.champion(name)).unwrap_or_default()
    })
}
/// Change the builds and write the file (in the background) when `f` says
/// something changed. Err when the file could not be read.
pub fn change<R>(root: Option<&Path>, f: impl FnOnce(&mut Store) -> (R, bool)) -> Result<R, ()> {
    with(root, |store| {
        let store = store.as_mut().ok_or(())?;
        let (out, changed) = f(store);
        if changed {
            REVISION.fetch_add(1, Ordering::Relaxed);
            if let Some(root) = root {
                write_later(root.to_path_buf(), store.to_json());
            }
        }
        Ok(out)
    })
}

/// The folder and contents of one write.
type Job = (PathBuf, Value);
/// One writer thread; only the newest queued contents are written.
fn write_later(root: PathBuf, value: Value) {
    static SENDER: OnceLock<Option<Mutex<mpsc::Sender<Job>>>> = OnceLock::new();
    let sender = SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("lt builds writer".into())
            .spawn(move || {
                while let Ok(mut job) = rx.recv() {
                    while let Ok(newer) = rx.try_recv() {
                        job = newer;
                    }
                    let _ = std::panic::catch_unwind(|| write_now(&job.0, &job.1));
                }
            })
            .ok()
            .map(|_| Mutex::new(tx))
    });
    let sent = sender.as_ref().is_some_and(|tx| {
        tx.lock()
            .map(|tx| tx.send((root.clone(), value.clone())).is_ok())
            .unwrap_or(false)
    });
    if !sent {
        let _ = write_now(&root, &value);
    }
}
/// Replace the file: a temporary file, then a rename.
fn write_now(root: &Path, value: &Value) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    let tmp = root.join("builds.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(tmp, root.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }
    #[test]
    fn six_builds_numbered_in_order_without_duplicates() {
        let mut s = Store::default();
        assert_eq!(s.save("vampire", Vec::new(), None), Saved::Empty);
        for n in 1..=MAX {
            assert_eq!(
                s.save("vampire", keys(&[&n.to_string()]), None),
                Saved::Added(n)
            );
        }
        assert_eq!(s.save("vampire", keys(&["2"]), None), Saved::Already(2));
        assert_eq!(s.save("vampire", keys(&["7"]), None), Saved::Full);
        // Another champion has its own six.
        assert_eq!(s.save("ghost", keys(&["7"]), None), Saved::Added(1));
        // Delete renumbers; Undo puts the list back.
        let before = s.delete("vampire", 1).unwrap();
        assert_eq!(s.champion("vampire").saved[1].items, keys(&["3"]));
        assert!(s.delete("vampire", 9).is_none());
        s.set_saved("vampire", before);
        assert_eq!(s.champion("vampire").saved[1].items, keys(&["2"]));
        // Ids stay unique and stable across a delete.
        let ids: Vec<u64> = s.champion("vampire").saved.iter().map(|b| b.id).collect();
        assert_eq!(ids, [1, 2, 3, 4, 5, 6]);
    }
    #[test]
    fn a_result_goes_to_the_match_and_the_build_loaded_in_it() {
        let mut s = Store::default();
        s.save("vampire", keys(&["a"]), None);
        s.record("vampire", "1-1-1", keys(&["a"]));
        assert!(s.result("vampire", "1-1-1", Some(1), true));
        let c = s.champion("vampire");
        assert_eq!(c.last.as_ref().unwrap().won, Some(true));
        assert_eq!((c.saved[0].wins, c.saved[0].losses), (1, 0));
        // A deleted build is not credited; the match keeps its first result.
        assert!(!s.result("vampire", "1-1-1", Some(9), false));
        // A kept last match starts with its result.
        s.record("vampire", "1-2-1", keys(&["b"]));
        s.result("vampire", "1-2-1", None, false);
        assert_eq!(
            s.save("vampire", keys(&["b"]), Some(false)),
            Saved::Added(2)
        );
        assert_eq!(s.champion("vampire").saved[1].losses, 1);
        let bytes = serde_json::to_vec(&s.to_json()).unwrap();
        assert_eq!(Store::parse(&bytes).unwrap(), s);
    }
    #[test]
    fn the_last_match_card_never_shows_the_match_being_played() {
        let mut s = Store::default();
        assert!(s.record("vampire", "1-1-1", keys(&["boots"])));
        assert!(!s.record("vampire", "1-1-1", keys(&["boots"])));
        assert!(s.record("vampire", "1-1-1", keys(&["boots", "staff"])));
        let c = s.champion("vampire");
        // During match 1 there is nothing earlier; afterwards it shows.
        assert_eq!(c.last_match(Some("1-1-1")), None);
        assert_eq!(c.last_match(None).unwrap().items, keys(&["boots", "staff"]));
        // Match 2 starts: match 1 is still shown while 2 is played.
        assert!(s.record("vampire", "1-2-1", keys(&["ring"])));
        let c = s.champion("vampire");
        assert_eq!(c.last_match(Some("1-2-1")).unwrap().key, "1-1-1");
        assert_eq!(c.last_match(Some("1-3-1")).unwrap().key, "1-2-1");
    }
    #[test]
    fn the_file_round_trips_and_a_damaged_one_is_never_overwritten() {
        let mut s = Store::default();
        s.save("vampire", keys(&["a", "b"]), None);
        s.record("vampire", "1-1-1", keys(&["a"]));
        let bytes = serde_json::to_vec(&s.to_json()).unwrap();
        assert_eq!(Store::parse(&bytes).unwrap(), s);
        assert!(Store::parse(b"broken").is_none());
        assert!(Store::parse(b"{\"champions\":{\"x\":{\"saved\":[{\"items\":[1]}]}}}").is_none());

        let root = std::env::temp_dir().join(format!("lt-builds-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        write_now(&root, &s.to_json()).unwrap();
        assert_eq!(read(Some(&root)).unwrap(), s);
        std::fs::write(root.join(FILE), b"broken").unwrap();
        assert!(read(Some(&root)).is_none());
        assert!(change(Some(&root), |s| (s.save("x", keys(&["a"]), None), true)).is_err());
        assert_eq!(std::fs::read(root.join(FILE)).unwrap(), b"broken");
        std::fs::remove_file(root.join(FILE)).unwrap();
        std::fs::remove_dir(&root).unwrap();
    }
}
