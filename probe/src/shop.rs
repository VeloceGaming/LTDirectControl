//! Manual shopping. While the champion stands in its base the simulation asks
//! the champion's controller two questions every tick: "upgrade an owned item
//! into what?" and "buy which new base item?". The adapter's hooks route those
//! questions here. For the controlled champion with Manual shopping on, the
//! answer is the next step toward an item the player queued in the shop, or
//! nothing: no item is ever queued automatically. Everyone else keeps the
//! native (or another mod's) answer. The simulation still validates every
//! answer (upgrade edge, gold, slot cap) and performs the purchase itself.
use crate::native_timing::MatchKey;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

/// One purchase step, in native catalogue indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Turn the owned item in `slot` into catalogue item `item`.
    Upgrade { slot: usize, item: usize },
    /// Buy base (tier 0) catalogue item `item` into a free slot.
    New { item: usize },
}
impl Step {
    pub fn item(self) -> usize {
        match self {
            Step::Upgrade { item, .. } | Step::New { item } => item,
        }
    }
}

/// What a hook should return to the simulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Call the original decision unchanged.
    Native,
    /// Decline: the controlled champion buys only what was queued.
    Nothing,
    Upgrade {
        slot: usize,
        item: usize,
    },
    New {
        item: usize,
    },
    /// Once per match (buy-new question only): let the game decide first
    /// and discard its answer, then ask again. The game's decision is where
    /// the AI (and the Riot item mod) completes the build plan, which Manual
    /// shopping would otherwise skip for the controlled champion.
    AskGameFirst,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub key: String,
    pub tier: usize,
    pub price: usize,
    pub category: String,
    /// The item's sprite tag in the game's item sheet, from the live item
    /// data (`native_items.rs` reads it at getter 0x60; `hud_icons::item_icon`
    /// draws it): `t1_0`..`t5_5` for the base items.
    pub icon: String,
    /// Stat keys with a non-zero value in the live item data (shop filters).
    pub stats: Vec<String>,
    /// Catalogue indices this item can upgrade into.
    pub next: Vec<usize>,
    /// The game's own flag. The registry can hold items that are not active
    /// in this save (an installed mod that is switched off): they keep
    /// their index, which the game's build lists refer to, but are not
    /// shown and no recipe leads into or out of them.
    pub enabled: bool,
}

/// The number in a base item's sprite tag `t<tier+1>_<n>`: the game's own
/// order within a tier (0 sword, 1 dagger, 2 armour, 3 cloak, 4 crystal,
/// 5 orb: attack damage, attack speed, armour, magic resistance, ability
/// power, health). None for any other tag.
fn icon_number(tag: &str) -> Option<usize> {
    let (tier, n) = tag.strip_prefix('t')?.split_once('_')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits(tier) && digits(n)).then(|| n.parse().ok())?
}
/// Sort one tier's catalogue indices into the game's shop order
/// (1.6.0-dev4): items tagged `t<digits>_<digits>` by that number, then
/// every other item (another mod's, such as the Riot pack) in registry
/// order, which is also the order of equal numbers.
pub fn sort_tier(cat: &[Item], items: &mut [usize]) {
    items.sort_by_key(|i| match icon_number(&cat[*i].icon) {
        Some(n) => (false, n, *i),
        None => (true, 0, *i),
    });
}
/// Engine-ordered catalogue built from the registered item metadata.
pub fn catalogue(keys: &[String], meta: &crate::native_items::Catalogue) -> Option<Vec<Item>> {
    let enabled = |k: &str| {
        meta.get(k)
            .and_then(|spec| spec.get("enabled"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    };
    let index = |k: &str| keys.iter().position(|x| x == k).filter(|_| enabled(k));
    keys.iter()
        .map(|key| {
            let spec = meta.get(key)?;
            Some(Item {
                enabled: enabled(key),
                key: key.clone(),
                tier: usize::try_from(spec.get("tier")?.as_u64()?).ok()?,
                price: usize::try_from(spec.get("price")?.as_u64()?).ok()?,
                category: spec
                    .get("category")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_owned(),
                icon: spec
                    .get("icon")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_owned(),
                stats: spec
                    .get("stat")
                    .and_then(|v| v.as_object())
                    .into_iter()
                    .flatten()
                    .filter(|(_, v)| v.as_f64().is_some_and(|n| n != 0.))
                    .map(|(k, _)| k.clone())
                    .collect(),
                next: spec
                    .get("next_tier")
                    .and_then(|v| v.as_array())
                    .into_iter()
                    .flatten()
                    .filter(|_| enabled(key))
                    .filter_map(|v| index(v.as_str()?))
                    .collect(),
            })
        })
        .collect()
}

/// One Buy. `excluded` lists inventory slots that already held this item
/// when it was bought, so the order is only satisfied by an additional copy.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub item: usize,
    pub excluded: Vec<usize>,
    /// Explicit base-to-target chain; None keeps automatic cheapest planning.
    /// Stored on the order so preview, HUD and buyer never silently diverge.
    pub path: Option<Vec<usize>>,
}

/// Where each order stands against an inventory.
#[derive(Clone, Debug, PartialEq)]
pub enum Assigned {
    /// Satisfied by this inventory slot.
    Done(usize),
    /// Still to buy: its cheapest route, None when blocked (full inventory).
    Open(Option<Vec<Step>>),
}

/// What an order's purchase starts from, in the shop band's prices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// A new base item in a free slot.
    New,
    /// An item owned now.
    Owned,
    /// The item an earlier order (by queue position) leaves.
    Queued(usize),
}
/// One order in the shop band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The inventory already satisfies it (being bought).
    Done,
    /// Gold it still needs once every order before it is bought.
    Open { cost: usize, basis: Basis },
    /// No free slot when its turn comes.
    Blocked,
}

/// What one more Buy of `target` would mean.
#[derive(Clone, Debug, PartialEq)]
pub enum Offer {
    /// Unreachable item (should not happen for catalogue items).
    Owned,
    /// No free slot for a new chain.
    Blocked,
    Plan(Vec<Step>),
}

/// How the controlled champion's questions are answered this tick.
#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    /// Manual shopping does not apply (off, AI control, or champion unknown).
    Native(&'static str),
    /// Manual shopping applies to this native player object.
    Manual(usize),
    /// Before the match starts (loading and the Start-control wait), the
    /// game buys starting items while the player may still switch champion:
    /// every listed player of this match buys nothing until Start. The
    /// controlled champion, once known, is already manual.
    Prestart {
        controlled: Option<usize>,
        hold: Vec<usize>,
    },
}

/// Live inputs read on the simulation side each tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub owned: Vec<usize>,
    pub build: Vec<usize>,
    pub gold: usize,
    /// Item slots the game allows (its purchase gate); 0 when unknown.
    pub capacity: usize,
}
impl Live {
    /// Slot limit: the game's own gate, else the build length as a fallback.
    pub fn slots(&self) -> usize {
        if self.capacity > 0 {
            self.capacity
        } else {
            self.build.len()
        }
    }
}

/// What the shop window shows; published by the simulation side.
#[derive(Clone, Debug)]
pub struct View {
    pub cat: Arc<Vec<Item>>,
    pub live: Live,
    /// Queued item per order (duplicates allowed), in queue order.
    pub queue: Vec<usize>,
    pub orders: Vec<Order>,
    pub manual: bool,
    pub in_base: bool,
    /// Inventory capacity (native final-build length), 0 when unknown.
    pub capacity: usize,
    /// The game completed the build plan this match (Answer::AskGameFirst)
    /// and `live.build` was read after it.
    pub planned: bool,
}

#[derive(Default)]
struct Proof {
    seen: Vec<usize>,
    upgrade_calls: usize,
    new_calls: usize,
    native: usize,
    nothing: usize,
    held: usize,
    upgrades: usize,
    news: usize,
    logged: Option<(String, Instant)>,
}

struct State {
    key: Option<MatchKey>,
    tick: Option<usize>,
    /// Native player object of the controlled champion while Manual shopping
    /// applies; 0 otherwise (every answer is native).
    player: usize,
    queue: Vec<Order>,
    /// One-shot answer for the next in-base question. Consumed when given, so
    /// a step the simulation already performed is never answered twice.
    step: Option<Step>,
    /// A step was handed out since the last publish.
    handed: bool,
    previous_owned: Option<Vec<usize>>,
    /// Last time a hook was asked about the controlled champion (in base).
    asked: Option<Instant>,
    cat: Option<Arc<Vec<Item>>>,
    live: Live,
    proof: Proof,
    last_log: Option<String>,
    announced: bool,
    mode_log: Option<String>,
    /// Pre-start: native player objects of this match that buy nothing.
    hold: Vec<usize>,
    /// "Vanilla order": finish the first order before buying for the next.
    vanilla_order: bool,
    /// The game's own buy-new decision was requested once this match (see
    /// `Answer::AskGameFirst`), and has run; its log line waits for the
    /// next publish.
    planned: bool,
    planned_log: Option<String>,
    /// A publish after that decision: `live.build` holds the whole plan.
    /// (The decision runs in the buyer, after this tick's publish.)
    plan_ready: bool,
}

/// Queue orders for `items` after the queue; each copy already owned or
/// queued covers one listed copy. Returns how many were added.
fn push_missing(
    s: &mut State,
    items: &[usize],
    path: &dyn Fn(usize) -> Option<Vec<usize>>,
) -> usize {
    let mut added = 0;
    let mut covered = std::collections::HashMap::new();
    for item in items {
        let have = covered.entry(*item).or_insert_with(|| {
            s.live.owned.iter().filter(|o| *o == item).count()
                + s.queue.iter().filter(|o| o.item == *item).count()
        });
        if *have > 0 {
            *have -= 1;
            continue;
        }
        let mut order = new_order(&s.live, *item);
        order.path = path(*item);
        s.queue.push(order);
        added += 1;
    }
    added
}

/// Fields 2-3 mirror `State::player` and "holding anyone", so the buyer
/// hooks (called for every player of every running simulation) turn others
/// away without the lock. Lock-free answers are counted in `perf`.
/// Fields 4-5 (1.7.11-dev7): the controlled champion's native object while
/// the game shops for it (Manual shopping off), and when the game last asked
/// about it (ms of `asked_ms`): it asks only in base, so the HUD knows the
/// champion is home in both modes.
pub struct Shop(
    Mutex<State>,
    Mutex<Option<(MatchKey, Arc<Vec<Item>>)>>,
    AtomicUsize,
    AtomicBool,
    AtomicUsize,
    AtomicU64,
);
/// Milliseconds since the first call: a lock-free timestamp.
fn asked_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}
/// How long after the game's last question the champion counts as home.
const HOME_MS: u64 = 400;
pub static SHOP: Shop = Shop::new();

impl Default for Shop {
    fn default() -> Self {
        Self::new()
    }
}
impl Shop {
    pub const fn new() -> Self {
        Self(
            Mutex::new(State {
                key: None,
                tick: None,
                player: 0,
                queue: Vec::new(),
                step: None,
                handed: false,
                previous_owned: None,
                asked: None,
                cat: None,
                live: Live {
                    owned: Vec::new(),
                    build: Vec::new(),
                    gold: 0,
                    capacity: 0,
                },
                proof: Proof {
                    seen: Vec::new(),
                    upgrade_calls: 0,
                    new_calls: 0,
                    native: 0,
                    nothing: 0,
                    held: 0,
                    upgrades: 0,
                    news: 0,
                    logged: None,
                },
                last_log: None,
                announced: false,
                mode_log: None,
                hold: Vec::new(),
                vanilla_order: false,
                planned: false,
                planned_log: None,
                plan_ready: false,
            }),
            Mutex::new(None),
            AtomicUsize::new(0),
            AtomicBool::new(false),
            AtomicUsize::new(0),
            AtomicU64::new(0),
        )
    }
    /// The controlled champion's native object (0 or None: nobody), so the
    /// game's questions about it mark it home with Manual shopping off too.
    pub fn watch(&self, player: Option<usize>) {
        let player = player.unwrap_or(0);
        if self.4.load(Ordering::Relaxed) != player {
            self.4.store(player, Ordering::Relaxed);
            self.5.store(0, Ordering::Relaxed);
        }
    }
    /// The game asked about the watched champion lately (it is home).
    fn watched_home(&self) -> bool {
        let at = self.5.load(Ordering::Relaxed);
        at != 0 && asked_ms().saturating_sub(at) < HOME_MS
    }
    /// Written only on change: hooks on other threads read these constantly.
    fn mirror(&self, s: &State) {
        if self.2.load(Ordering::Relaxed) != s.player {
            self.2.store(s.player, Ordering::Release);
        }
        let holding = !s.hold.is_empty();
        if self.3.load(Ordering::Relaxed) != holding {
            self.3.store(holding, Ordering::Release);
        }
    }

    /// Engine-ordered catalogue, built once per match.
    pub fn catalogue_for(
        &self,
        key: MatchKey,
        make: impl FnOnce() -> Option<Vec<Item>>,
    ) -> Option<Arc<Vec<Item>>> {
        let mut c = self.1.lock().ok()?;
        if let Some((_, cat)) = c.as_ref().filter(|(k, _)| *k == key) {
            return Some(cat.clone());
        }
        let cat = Arc::new(make()?);
        *c = Some((key, cat.clone()));
        Some(cat)
    }

    /// Usable again after a panic while one of its locks was held.
    pub fn recover(&self) {
        self.0.clear_poison();
        self.1.clear_poison();
    }

    /// True once per simulation tick of a match.
    pub fn due(&self, key: MatchKey, tick: usize) -> bool {
        let Ok(mut s) = self.0.lock() else {
            return false;
        };
        if s.key != Some(key) {
            *s = Shop::new()
                .0
                .into_inner()
                .unwrap_or_else(|e| e.into_inner());
            s.key = Some(key);
            self.mirror(&s);
        }
        if s.tick == Some(tick) {
            return false;
        }
        s.tick = Some(tick);
        true
    }

    /// The "Vanilla order" setting, read each tick by the simulation.
    pub fn set_vanilla_order(&self, on: bool) {
        if let Ok(mut s) = self.0.lock() {
            s.vanilla_order = on;
        }
    }
    /// Shop window: one more order (first come, first served; unaffordable
    /// orders never block a later affordable one).
    pub fn buy(&self, order: Order) {
        if let Ok(mut s) = self.0.lock() {
            s.queue.push(order);
        }
    }
    /// Shop window: queue items after the ones already queued, in order
    /// (Recommended's "Queue whole build"). A build may list an item more than
    /// once: each copy already owned or queued covers one of them. Returns
    /// how many were added.
    pub fn enqueue_back(
        &self,
        items: &[usize],
        path: impl Fn(usize) -> Option<Vec<usize>>,
    ) -> usize {
        let Ok(mut s) = self.0.lock() else {
            return 0;
        };
        push_missing(&mut s, items, &path)
    }
    /// My builds' Load: replace the queue with orders for `items`, skipping
    /// copies already owned (as `enqueue_back`). Returns the queue it
    /// replaced, for Undo (`set_queue`).
    pub fn replace_queue(
        &self,
        items: &[usize],
        path: impl Fn(usize) -> Option<Vec<usize>>,
    ) -> Option<Vec<Order>> {
        let mut s = self.0.lock().ok()?;
        let before = std::mem::take(&mut s.queue);
        push_missing(&mut s, items, &path);
        Some(before)
    }
    /// Undo of a Load: the queue it replaced comes back. Anything bought in
    /// between stays bought; orders it satisfies leave as usual (`retire`).
    pub fn set_queue(&self, queue: Vec<Order>) {
        if let Ok(mut s) = self.0.lock() {
            s.queue = queue;
        }
    }
    /// Shop band: move the order at queue position `from` (an order for
    /// `item`) to position `to` (its place after the move). False when
    /// either is out of range or a purchase changed the queue under the drag.
    pub fn move_order(&self, from: usize, to: usize, item: usize) -> bool {
        let Ok(mut s) = self.0.lock() else {
            return false;
        };
        if to >= s.queue.len() || s.queue.get(from).is_none_or(|o| o.item != item) {
            return false;
        }
        let order = s.queue.remove(from);
        s.queue.insert(to, order);
        true
    }
    /// Shop band: take orders out by queue position, returned with their
    /// positions (ascending) for `restore`. Positions out of range are skipped.
    pub fn take_orders(&self, positions: &[usize]) -> Vec<(usize, Order)> {
        let Ok(mut s) = self.0.lock() else {
            return Vec::new();
        };
        let mut positions: Vec<usize> = positions
            .iter()
            .copied()
            .filter(|p| *p < s.queue.len())
            .collect();
        positions.sort_unstable();
        positions.dedup();
        let mut taken: Vec<(usize, Order)> = positions
            .iter()
            .rev()
            .map(|p| (*p, s.queue.remove(*p)))
            .collect();
        taken.reverse();
        taken
    }
    /// Shop band Undo: put taken orders back at their positions (clamped to
    /// the queue, which purchases may have shortened since). Only those
    /// orders come back: anything bought in between stays bought.
    pub fn restore(&self, taken: Vec<(usize, Order)>) {
        if let Ok(mut s) = self.0.lock() {
            for (position, order) in taken {
                let at = position.min(s.queue.len());
                s.queue.insert(at, order);
            }
        }
    }
    /// The controlled champion stands in its base (the buyer asked lately).
    pub fn in_base(&self) -> bool {
        self.watched_home()
            || self.0.lock().is_ok_and(|s| {
                s.asked
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(HOME_MS))
            })
    }
    /// Shop window data; None until the catalogue is known this match.
    /// Whether the manual shop queue (what `view().filter(|v| v.manual)`
    /// would give as `queue`) is `queue`, without copying the view.
    pub fn manual_queue_is(&self, queue: Option<&[usize]>) -> bool {
        let Ok(s) = self.0.lock() else {
            return queue.is_none() && self.view().is_none();
        };
        let manual = s.cat.is_some() && s.player != 0;
        match (manual, queue) {
            (false, None) => true,
            (true, Some(q)) => s.queue.iter().map(|o| o.item).eq(q.iter().copied()),
            _ => false,
        }
    }
    pub fn view(&self) -> Option<View> {
        let s = self.0.lock().ok()?;
        let cat = s.cat.clone()?;
        Some(View {
            capacity: s.live.slots(),
            live: s.live.clone(),
            queue: s.queue.iter().map(|o| o.item).collect(),
            orders: s.queue.clone(),
            manual: s.player != 0,
            planned: s.plan_ready,
            in_base: self.watched_home()
                || s.asked
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(HOME_MS)),
            cat,
        })
    }

    /// Simulation-side update. `data` is None when the catalogue, owned keys
    /// or build could not be read: with Manual shopping applying, that fails
    /// closed (nothing is bought) rather than falling back to auto-buy.
    pub fn publish(
        &self,
        mode: Mode,
        cat: Option<Arc<Vec<Item>>>,
        live: Option<Live>,
        write: impl Fn(&str),
    ) {
        let Ok(mut s) = self.0.lock() else {
            return;
        };
        if cat.is_some() {
            s.cat = cat.clone();
        }
        if let Some(live) = &live {
            s.live = live.clone();
        }
        let described = match &mode {
            Mode::Prestart { controlled, hold } => format!(
                "Prestart(controlled={controlled:x?}, holding {} players)",
                hold.len()
            ),
            other => format!("{other:?}"),
        };
        if let Some(line) = s.planned_log.take() {
            write(&line);
            if live.is_some() {
                s.plan_ready = true;
            }
        }
        if s.mode_log.as_deref() != Some(described.as_str()) {
            write(&format!(
                "SHOP MODE {} tick={:?}: {described} game_item_slots={:?} controlled_owned={:?}",
                if s.announced {
                    "changed"
                } else {
                    "first decision of match"
                },
                s.tick,
                live.as_ref().map(|l| l.capacity),
                live.as_ref().zip(cat.as_ref()).map(|(l, c)| l
                    .owned
                    .iter()
                    .map(|i| c[*i].key.clone())
                    .collect::<Vec<_>>())
            ));
            s.announced = true;
            s.mode_log = Some(described);
        }
        let player = match mode {
            Mode::Native(_) => {
                s.hold.clear();
                s.player = 0;
                self.mirror(&s);
                s.step = None;
                s.previous_owned = None;
                return;
            }
            Mode::Manual(player) => {
                s.hold.clear();
                player
            }
            Mode::Prestart { controlled, hold } => {
                s.hold = hold;
                match controlled {
                    Some(player) => player,
                    None => {
                        s.player = 0;
                        self.mirror(&s);
                        s.step = None;
                        s.previous_owned = None;
                        return;
                    }
                }
            }
        };
        s.player = player;
        self.mirror(&s);
        let (Some(cat), Some(live)) = (cat, live) else {
            s.step = None;
            let line = "SHOP MODE manual, item data unavailable: buying nothing".to_owned();
            if s.last_log.as_deref() != Some(line.as_str()) {
                write(&line);
                s.last_log = Some(line);
            }
            return;
        };
        // The user's rule: with Manual shopping on, nothing arrives unqueued.
        if let Some(before) = s.previous_owned.take() {
            if before != live.owned && !s.handed {
                write(&format!(
                    "SHOP UNEXPECTED owned {:?} -> {:?} without a shop step",
                    before.iter().map(|i| &cat[*i].key).collect::<Vec<_>>(),
                    live.owned.iter().map(|i| &cat[*i].key).collect::<Vec<_>>()
                ));
            }
        }
        s.previous_owned = Some(live.owned.clone());
        s.handed = false;
        // Orders the inventory already satisfies leave the queue.
        s.queue.retain(|o| o.item < cat.len());
        let assigned = assign(&cat, &live.owned, &s.queue, slots_full(&live));
        retire(&mut s.queue, &assigned);
        // The first order whose next step is affordable now.
        let step = next_step(&cat, &live, &s.queue, s.vanilla_order).map(|(_, step)| step);
        s.step = step;
        let line = format!(
            "SHOP STATE queue={:?} next={:?} owned={:?}",
            s.queue.iter().map(|o| &cat[o.item].key).collect::<Vec<_>>(),
            step.map(|st| match st {
                Step::Upgrade { slot, item } => format!("upgrade slot {slot} -> {}", cat[item].key),
                Step::New { item } => format!("new {}", cat[item].key),
            }),
            live.owned.iter().map(|i| &cat[*i].key).collect::<Vec<_>>(),
        );
        if s.last_log.as_deref() != Some(line.as_str()) {
            write(&format!("{line} gold={}", live.gold));
            s.last_log = Some(line);
        }
        let p = &s.proof;
        let summary = format!(
            "SHOP HOOK PROOF controlled=0x{player:x} seen_locked={:x?} controlled_upgrade_calls={} controlled_new_calls={} answers other_players_native_locked={} (lock-free answers: PERF shop_fast_reject) prestart_held={} controlled_nothing={} upgrade={} new={}",
            p.seen, p.upgrade_calls, p.new_calls, p.native, p.held, p.nothing, p.upgrades, p.news
        );
        if p.logged
            .as_ref()
            .is_none_or(|(old, at)| old != &summary && at.elapsed() > Duration::from_secs(5))
        {
            write(&summary);
            s.proof.logged = Some((summary, Instant::now()));
        }
    }

    fn answer(&self, player: usize, upgrade: bool) -> Answer {
        // Same outcome as the locked check below for anyone who is neither
        // the controlled player nor held before Start.
        if !self.3.load(Ordering::Acquire)
            && (player == 0 || self.2.load(Ordering::Acquire) != player)
        {
            if player != 0 && self.4.load(Ordering::Relaxed) == player {
                self.5.store(asked_ms(), Ordering::Relaxed);
            }
            crate::perf::hook(crate::perf::Hook::ShopFast);
            return Answer::Native;
        }
        crate::perf::hook(crate::perf::Hook::ShopLocked);
        let _profile = crate::perf::work(crate::perf::Work::ShopDecision);
        let since = Instant::now();
        let Ok(mut s) = self.0.lock() else {
            return Answer::Native;
        };
        crate::perf::waited(crate::perf::Wait::Shop, since);
        if s.proof.seen.len() < 12 && !s.proof.seen.contains(&player) {
            s.proof.seen.push(player);
        }
        if s.player == 0 || s.player != player {
            if s.hold.contains(&player) {
                // Pre-start: this match's champions wait for Start.
                s.proof.held += 1;
                return Answer::Nothing;
            }
            s.proof.native += 1;
            return Answer::Native;
        }
        s.asked = Some(Instant::now());
        // After Start only: before it the player may still switch champion.
        if !upgrade && !s.planned && s.hold.is_empty() {
            s.planned = true;
            return Answer::AskGameFirst;
        }
        if upgrade {
            s.proof.upgrade_calls += 1;
        } else {
            s.proof.new_calls += 1;
        }
        match s.step {
            Some(Step::Upgrade { slot, item }) if upgrade => {
                s.step = None;
                s.handed = true;
                s.proof.upgrades += 1;
                Answer::Upgrade { slot, item }
            }
            Some(Step::New { item }) if !upgrade => {
                s.step = None;
                s.handed = true;
                s.proof.news += 1;
                Answer::New { item }
            }
            _ => {
                s.proof.nothing += 1;
                Answer::Nothing
            }
        }
    }
    /// The simulation's "upgrade which owned item into what?" question.
    pub fn upgrade_answer(&self, player: usize) -> Answer {
        self.answer(player, true)
    }
    /// The simulation's "buy which new base item?" question.
    pub fn new_item_answer(&self, player: usize) -> Answer {
        self.answer(player, false)
    }
    /// After `Answer::AskGameFirst`: what the game wanted (discarded) and
    /// the build plan's length before and after its decision.
    pub fn game_decided(&self, wanted: Option<usize>, build: (Option<usize>, Option<usize>)) {
        if let Ok(mut s) = self.0.lock() {
            let wanted = wanted.map(|i| {
                s.cat
                    .as_ref()
                    .and_then(|c| c.get(i))
                    .map_or_else(|| i.to_string(), |item| item.key.clone())
            });
            s.planned_log = Some(format!(
                "SHOP DRY RUN game decision ran once for the controlled champion; build {:?} -> {:?} items; game wanted {wanted:?} (discarded)",
                build.0, build.1
            ));
        }
    }
    /// The controlled champion changed mid-match: its orders are not the
    /// new champion's. The catalogue and the match stay.
    pub fn clear_queue(&self) {
        if let Ok(mut s) = self.0.lock() {
            s.queue.clear();
            s.step = None;
            s.previous_owned = None;
            self.mirror(&s);
        }
    }
    pub fn reset_session(&self) {
        if let Ok(mut s) = self.0.lock() {
            *s = Shop::new()
                .0
                .into_inner()
                .unwrap_or_else(|e| e.into_inner());
            self.mirror(&s);
        }
    }
}

mod planner;
pub(crate) use planner::{
    assign, final_items, new_order, next_step, offer, offer_with_path, positions, project,
    upcoming, upcoming_order,
};
#[cfg(test)]
pub(crate) use planner::{order_costs, plan};
use planner::{retire, slots_full};

#[cfg(test)]
mod tests;
