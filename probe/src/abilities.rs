//! Physical key edges -> quickcasts or persistent normal-cast aiming.
//! Only quickcast presses / battlefield confirmation clicks enqueue a cast.
//! No native pointers leave a hook.
use crate::{
    camera::CameraFrame, combat::Unit, native_timing::MatchKey, platform_input::Keys, Logger,
};
use mod_api_stable::{InputKindV1, InputTargetV1, InputV1, StableClient};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_millis(250);
const BUFFER: Duration = Duration::from_secs(1);
const NAMES: [&str; 3] = ["Q", "W", "R"];
const KINDS: [InputKindV1; 3] = [InputKindV1::Skill, InputKindV1::Skill2, InputKindV1::Ult];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Descriptor {
    pub casting: u32,
    pub target: u32,
    pub range: u64,
}
impl Descriptor {
    // Verified native Option<Effect> POD fields; not the C ABI EffectSpecV1.
    // Native Arc/vtable words are deliberately neither copied nor dereferenced.
    pub fn from_fields(
        casting: u32,
        target: u32,
        range: u64,
        growth: u64,
        level: u64,
        bonus: u64,
    ) -> Option<Self> {
        if casting > 3 || target > 13 || !(1..=100).contains(&level) {
            return None;
        }
        let range = range
            .checked_add(growth.checked_mul(level - 1)?)?
            .checked_add(bonus)?;
        (range <= 10_000_000).then_some(Self {
            casting,
            target,
            range,
        })
    }
    fn label(self) -> &'static str {
        match self.casting {
            0 if self.target == 4 => "self target",
            0 => "unit target",
            1 => "ground target",
            2 => "direction",
            _ => "no cursor target",
        }
    }
}
#[derive(Clone, Copy)]
struct Aim {
    frame: CameraFrame,
    cursor: (f32, f32),
    world: (u64, u64),
}
#[derive(Clone, Copy)]
struct CastRequest {
    slot: usize,
    aim: Option<Aim>,
    at: Instant,
    stamp: crate::input_trace::Stamp,
    normal_cast: bool,
    generation: u64,
    champion_only: bool,
    self_cast: bool,
    bound: Option<InputTargetV1>,
    /// Where a unit-target binding came from ("cursor", "nearby",
    /// "uncontrolled", "none", or "held" when found during the
    /// `CONTROLLED_HOLD`).
    target_from: Option<&'static str>,
    /// Logged the start of a `CONTROLLED_HOLD` once.
    holding: bool,
    waiting: bool,
    /// The champion's native action when the key was pressed (None without
    /// a fresh sample), for the CAST TIMING line.
    press_action: Option<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Charges {
    pub capacity: usize,
    pub cost: usize,
    pub uses: usize,
}
impl Charges {
    /// From the game's own cooldown read: the full cycle (after cooldown
    /// reduction) refills every use, and one use costs cycle / uses (the
    /// engine's model, per the SDK's `CooldownV1`). None for a locked slot.
    ///
    /// The uses left are counted from the cooldown counter, not taken from
    /// the read's own `charges`: the combat hook samples the counter the
    /// moment a use is spent, fresher than the read (once per tick), so a
    /// second press right after a cast is not sent. `ABILITY COOLDOWN_READ`
    /// compares this count with the game's.
    pub fn from_cooldown(c: mod_api_stable::CooldownV1) -> Option<Self> {
        if !c.unlocked || c.max_charges > 64 {
            return None;
        }
        let capacity = c.cooltime.max(1);
        let uses = if c.cooltime == 0 {
            1
        } else {
            c.max_charges.max(1)
        };
        let cost = capacity / uses;
        (cost > 0).then_some(Self {
            capacity,
            cost,
            uses,
        })
    }
    pub fn remaining(self, cooldown: usize) -> usize {
        (self.capacity.saturating_sub(cooldown) / self.cost.max(1)).min(self.uses)
    }
    pub fn multi(self) -> bool {
        self.cost > 0 && self.uses > 1
    }
    pub fn wait(self, cooldown: usize) -> usize {
        cooldown.saturating_sub(self.capacity.saturating_sub(self.cost))
    }
    /// One use's refill time: the full length of the HUD's cooldown bar
    /// (the game's cycle after cooldown reduction, per use).
    pub fn period(self) -> usize {
        self.cost.max(1)
    }
    /// While some uses are left but not all: ticks until the next one refills
    /// (the author, 2026-10-22: show it, as League does). None when none is
    /// left (that is the ordinary cooldown) or all are.
    pub fn refill(self, cooldown: usize) -> Option<usize> {
        let left = self.remaining(cooldown);
        (self.multi() && left > 0 && left < self.uses)
            .then(|| cooldown.saturating_sub(self.capacity.saturating_sub(self.cost * (left + 1))))
    }
}
#[derive(Clone, Copy, Default)]
pub struct ClientAction {
    pub left_reserved: bool,
    pub disarm_attack_move: bool,
    pub new_cast: bool,
}
#[derive(Clone, Copy, Default)]
pub struct HudSkills {
    pub aiming: Option<usize>,
    pub available: [Option<bool>; 3],
    pub uses: [Option<usize>; 3],
    pub uses_max: [Option<usize>; 3],
    /// Presentation event only: never changes validation or queued commands.
    pub denied_at: [Option<Instant>; 3],
    pub ready: [Option<bool>; 3],
    pub wait: [Option<usize>; 3],
    /// One use's refill time from the game's read: the cooldown bar's
    /// full length.
    pub period: [Option<usize>; 3],
    /// Ticks until the next use refills while some are left (multi-use).
    pub refill: [Option<usize>; 3],
}
struct Snapshot {
    actor: usize,
    key: MatchKey,
    skills: [Option<Descriptor>; 3],
    at: Instant,
}
#[derive(Default)]
struct State {
    previous: [bool; 3],
    previous_right: bool,
    previous_left: bool,
    previous_recall: bool,
    previous_attack_move: bool,
    generation: u64,
    focused: bool,
    active: bool,
    updated: Option<Instant>,
    pending: Option<CastRequest>,
    dispatched: Option<CastRequest>,
    preview: Option<usize>,
    hud_hover: Option<(usize, Instant)>, // Visual only; never a cast request.
    aim: Option<Aim>,
    metadata: Option<Snapshot>,
    actor: Option<usize>,
    key: Option<MatchKey>,
    position: Option<(u64, u64)>,
    cooldowns: [usize; 3],
    level: Option<usize>,
    champion: Option<String>,
    champion_only: bool,
    message: Option<(String, Instant)>,
    /// The refused cast's chip on its skill tile (1.7.9-dev9) and when.
    chip: Option<(crate::hud_draw::Chip, Instant)>,
    /// The champion's native action (combat hook) and when it was sampled.
    native: Option<(usize, Instant)>,
    /// Q/W/R charges from the game's own cooldown read and when.
    charges: Option<([Option<Charges>; 3], Instant)>,
    /// Q/W/R not unlocked yet, from the same read, and when.
    locked: Option<([bool; 3], Instant)>,
    wait_state: Option<(u64, Option<usize>, bool)>,
    attack_cycle: Option<(usize, usize, Instant)>, // hit tick, starting cooldown, start; no native pointers
    last_uses: [Option<(usize, usize, Instant)>; 3],
    denied_at: [Option<Instant>; 3],
    units: Option<(Vec<Unit>, Instant)>,
    geometry: Option<([crate::skill_preview::Geometry; 3], Instant)>,
    geometry_reports: usize,
    release_slot: Option<usize>,
}
#[derive(Default)]
/// The third field mirrors `State::actor` (0 = none) so native hooks can
/// turn away other entities without taking the lock.
pub struct Abilities(Mutex<State>, bool, AtomicUsize);
impl State {
    /// The observed attack's hit tick has passed and its cooldown is the one
    /// started by that attack; ownership and data are current.
    fn attack_committed(
        &self,
        key: MatchKey,
        actor: usize,
        elapsed: usize,
        cooldown: usize,
    ) -> bool {
        let Some((hit, starting_cooldown, _)) = self.attack_cycle else {
            return false;
        };
        self.active
            && self.focused
            && self.key == Some(key)
            && self.actor == Some(actor)
            && self.updated.is_some_and(|at| at.elapsed() <= FRESH)
            && elapsed > hit
            && cooldown <= starting_cooldown
    }
    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.preview = None;
        self.pending = None;
        self.dispatched = None;
        self.release_slot = None;
        self.wait_state = None;
    }
    /// The champion's native action now, from a fresh sample.
    fn native_action(&self) -> Option<usize> {
        self.native
            .filter(|(_, at)| at.elapsed() <= FRESH)
            .map(|(action, _)| action)
    }
    /// The slot is locked (not learned yet) by a fresh sample of the
    /// game's cooldown read.
    fn fresh_locked(&self, slot: usize) -> bool {
        self.locked
            .filter(|(_, at)| at.elapsed() <= FRESH)
            .is_some_and(|(locked, _)| locked[slot])
    }
    /// The slot's charges from a fresh sample of the game's cooldown read.
    fn fresh_charges(&self, slot: usize) -> Option<Charges> {
        self.charges
            .filter(|(_, at)| at.elapsed() <= FRESH)
            .and_then(|(charges, _)| charges[slot])
    }
    fn cancel_logged(&mut self, reason: &str, log: &Logger) {
        if let Some(request) = self.pending.or(self.dispatched) {
            log.write(&cast_timing(&request, "cancelled", reason));
            log.write(&format!(
                "ABILITY CANCEL {} reason={reason} trace_id={} age_ms={} waiting={} bound={:?}",
                NAMES[request.slot],
                request.stamp.id,
                request.at.elapsed().as_millis(),
                request.waiting,
                request.bound
            ));
        }
        self.cancel();
    }
    fn bind_cursor(&self, slot: usize, champion_only: bool) -> Option<InputTargetV1> {
        self.bind_cursor_from(slot, champion_only).map(|(t, _)| t)
    }
    /// A press's binding and its source for the CAST TIMING line; self-casts
    /// bind nothing.
    fn press_binding(
        &self,
        slot: usize,
        champion_only: bool,
        self_cast: bool,
    ) -> (Option<InputTargetV1>, Option<&'static str>) {
        if self_cast {
            return (None, None);
        }
        self.bind_cursor_from(slot, champion_only)
            .map_or((None, None), |(t, from)| (Some(t), Some(from)))
    }
    /// The unit-target binding and where it came from: "cursor" (under it),
    /// "nearby" (within `combat::SKILL_NEARBY_RADIUS`) or "none".
    fn bind_cursor_from(
        &self,
        slot: usize,
        champion_only: bool,
    ) -> Option<(InputTargetV1, &'static str)> {
        let d = self
            .metadata
            .as_ref()
            .filter(|m| m.at.elapsed() <= FRESH)?
            .skills[slot]?;
        if d.casting != 0 || d.target == 4 {
            return None;
        }
        let (units, _) = self
            .units
            .as_ref()
            .filter(|(_, at)| at.elapsed() <= FRESH)?;
        let (picked, from) = unit_at_cursor(self.aim?, units, self.actor?, d.target, champion_only);
        // Misses cannot turn into hits when another unit crosses the cursor.
        Some((InputTargetV1::target(picked), from))
    }
}
/// How long a unit-target press that needs a crowd-controlled target waits
/// for one near the cursor (the author, 2026-10-20: Nullifier's W after R's
/// 0.3 s stun "never comes off"; League-style buffering, option A).
const CONTROLLED_HOLD: Duration = Duration::from_millis(500);
#[path = "ability_targets.rs"]
mod targets;
use targets::{eligible, needs_control, unit_at_cursor};

impl Abilities {
    /// The controlled champion's entity id (0: none).
    pub fn observed_actor(&self) -> usize {
        self.2.load(Ordering::Acquire)
    }
    pub fn selected_key(&self, actor: usize) -> Option<MatchKey> {
        // Lock-free rejection first: hooks see every entity of every running
        // simulation; only the observed actor goes on to the full check.
        if actor == 0 || self.2.load(Ordering::Acquire) != actor {
            crate::perf::hook(crate::perf::Hook::OwnerFast);
            return None;
        }
        let since = Instant::now();
        let s = self.0.lock().ok()?;
        crate::perf::waited(crate::perf::Wait::Abilities, since);
        (s.active && s.actor == Some(actor) && s.position.is_some())
            .then_some(s.key)
            .flatten()
    }
    pub fn observe_attack_started(
        &self,
        key: MatchKey,
        actor: usize,
        delay: usize,
        cooldown: usize,
    ) {
        if let Ok(mut s) = self.0.lock() {
            if s.active && s.key == Some(key) && s.actor == Some(actor) {
                s.attack_cycle = Some((delay, cooldown, Instant::now()));
            }
        }
    }
    /// Only a retained, learned and ready cast may request an attack backswing
    /// interruption. The native adapter separately proves the effect committed.
    pub fn attack_interrupt(
        &self,
        key: MatchKey,
        actor: usize,
        elapsed: usize,
        cooldown: usize,
    ) -> bool {
        self.0.lock().is_ok_and(|s| {
            if !s.attack_committed(key, actor, elapsed, cooldown) {
                return false;
            }
            let Some(request) = s.pending else {
                return false;
            };
            request.at.elapsed() <= BUFFER
                && request.waiting
                && s.level.is_some_and(|l| l >= [1, 3, 5][request.slot])
                && s.fresh_charges(request.slot)
                    .is_some_and(|c| c.remaining(s.cooldowns[request.slot]) > 0)
        })
    }
    /// Start time of the observed attack once its hit tick has passed, for a
    /// newer manual move/stop. No skill request is required on this path.
    pub fn committed_attack_start(
        &self,
        key: MatchKey,
        actor: usize,
        elapsed: usize,
        cooldown: usize,
    ) -> Option<Instant> {
        let s = self.0.lock().ok()?;
        s.attack_committed(key, actor, elapsed, cooldown)
            .then(|| s.attack_cycle.map(|(_, _, at)| at))
            .flatten()
    }
    pub fn new(cast_on_release: bool) -> Self {
        Self(Mutex::default(), cast_on_release, AtomicUsize::new(0))
    }
    pub fn reset_session(&self, keys: Keys) {
        if let Ok(mut s) = self.0.lock() {
            let generation = s.generation.wrapping_add(1);
            *s = State::default();
            self.2.store(0, Ordering::Release);
            s.generation = generation;
            s.previous = keys.abilities;
            s.previous_right = keys.right || keys.attack_click;
            s.previous_left = keys.left;
            s.previous_recall = keys.recall;
            s.previous_attack_move = keys.attack_move;
        }
    }
    pub fn clear_commands(&self) {
        if let Ok(mut s) = self.0.lock() {
            s.cancel();
            s.message = None;
            s.chip = None;
            s.denied_at = [None; 3];
        }
    }
    pub fn interaction_busy(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|s| s.preview.is_some() || s.pending.is_some() || s.dispatched.is_some())
    }
    pub fn observe_actor(
        &self,
        key: MatchKey,
        actor: Option<usize>,
        position: Option<(u64, u64)>,
        cooldowns: [usize; 3],
    ) {
        if let Ok(mut s) = self.0.lock() {
            if s.key != Some(key) || s.actor != actor {
                s.geometry_reports = 0;
            }
            if s.key != Some(key) || s.actor != actor || position.is_none() {
                s.cancel();
                s.metadata = None;
                s.level = None;
                s.champion = None;
                s.native = None;
                s.charges = None;
                s.locked = None;
                s.attack_cycle = None;
                s.last_uses = [None; 3];
                s.denied_at = [None; 3];
                s.units = None;
                s.geometry = None;
            }
            s.key = Some(key);
            s.actor = actor;
            if self.2.load(Ordering::Relaxed) != actor.unwrap_or(0) {
                self.2.store(actor.unwrap_or(0), Ordering::Release);
            }
            s.position = position;
            s.cooldowns = cooldowns;
        }
    }
    /// The controlled athlete's champion, once known.
    pub fn champion(&self, key: MatchKey, actor: usize) -> Option<String> {
        let s = self.0.lock().ok()?;
        (s.key == Some(key) && s.actor == Some(actor))
            .then(|| s.champion.clone())
            .flatten()
    }
    pub fn observe_level(&self, key: MatchKey, actor: usize, level: usize) {
        if let Ok(mut s) = self.0.lock() {
            if s.key == Some(key) && s.actor == Some(actor) {
                s.level = Some(level);
            }
        }
    }
    pub fn observe_champion(&self, key: MatchKey, actor: usize, name: Option<String>) {
        if let Ok(mut s) = self.0.lock() {
            if s.key == Some(key) && s.actor == Some(actor) {
                if s.champion != name {
                    // Refresh diagnostics after identity/declaration discovery.
                    s.geometry = None;
                }
                s.champion = name;
            }
        }
    }
    pub fn observe_units(&self, key: MatchKey, actor: usize, units: &[Unit]) {
        if let Ok(mut s) = self.0.lock() {
            if s.key == Some(key) && s.actor == Some(actor) {
                let (saved, at) = s.units.get_or_insert_with(|| (Vec::new(), Instant::now()));
                saved.clear();
                saved.extend_from_slice(units);
                *at = Instant::now();
            }
        }
    }
    pub fn geometry_due(&self, key: MatchKey, actor: usize) -> bool {
        self.0.lock().is_ok_and(|s| {
            s.key == Some(key)
                && s.actor == Some(actor)
                && s.geometry
                    .as_ref()
                    .is_none_or(|(_, at)| at.elapsed() >= Duration::from_millis(100))
        })
    }
    pub fn observe_geometry(
        &self,
        key: MatchKey,
        actor: usize,
        geometry: [crate::skill_preview::Geometry; 3],
        log: &Logger,
    ) {
        if let Ok(mut s) = self.0.lock() {
            if s.key != Some(key) || s.actor != Some(actor) {
                return;
            }
            let changed = s.geometry.as_ref().is_none_or(|(old, _)| old != &geometry);
            if changed && s.geometry_reports < 24 {
                for (slot, g) in geometry.iter().enumerate() {
                    let declared = crate::skill_preview::geometry(s.champion.as_deref(), slot);
                    let source = if !g.footprints.is_empty() {
                        "runtime"
                    } else if !declared.footprints.is_empty() {
                        "declaration-fallback"
                    } else {
                        "limited-guide"
                    };
                    log.write(&format!("PREVIEW GEOMETRY actor={actor} key={key:?} slot={} source={source} native={g:?} declared={declared:?}",NAMES[slot]));
                }
                s.geometry_reports += 1;
            }
            s.geometry = Some((geometry, Instant::now()));
        }
    }
    /// The champion's native action, from the combat hook's tick sample.
    pub fn observe_native(&self, key: MatchKey, actor: usize, action: usize) {
        if let Ok(mut s) = self.0.lock() {
            if s.key == Some(key) && s.actor == Some(actor) {
                if action != 3 {
                    s.attack_cycle = None;
                }
                s.native = Some((action, Instant::now()));
            }
        }
    }
    /// Q/W/R charges from the game's own cooldown read (official
    /// interface, ABI 10). True when they changed.
    pub fn observe_charges(
        &self,
        key: MatchKey,
        actor: usize,
        charges: [Option<Charges>; 3],
    ) -> bool {
        if let Ok(mut s) = self.0.lock() {
            if s.key == Some(key) && s.actor == Some(actor) {
                let changed = s.charges.is_none_or(|(old, _)| old != charges);
                for (i, c) in charges.iter().enumerate() {
                    if let Some(c) = c {
                        s.last_uses[i] = c
                            .multi()
                            .then(|| (c.remaining(s.cooldowns[i]), c.uses, Instant::now()));
                    }
                }
                s.charges = Some((charges, Instant::now()));
                return changed;
            }
        }
        false
    }
    /// Which of Q/W/R the game's cooldown read reports as not unlocked yet.
    pub fn observe_locked(&self, key: MatchKey, actor: usize, locked: [bool; 3]) {
        if let Ok(mut s) = self.0.lock() {
            if s.key == Some(key) && s.actor == Some(actor) {
                s.locked = Some((locked, Instant::now()));
            }
        }
    }
    pub fn observe_metadata(
        &self,
        key: MatchKey,
        actor: usize,
        skills: [Option<Descriptor>; 3],
        log: &Logger,
    ) {
        if let Ok(mut s) = self.0.lock() {
            if s.key != Some(key) || s.actor != Some(actor) {
                return;
            }
            if s.metadata.as_ref().is_none_or(|old| old.skills != skills) {
                log.write(&format!(
                    "ABILITY NATIVE_METADATA actor={actor} key={key:?} Q/W/R={skills:?}"
                ));
            }
            s.metadata = Some(Snapshot {
                actor,
                key,
                skills,
                at: Instant::now(),
            });
        }
    }
}

mod feedback;
mod input;
#[cfg(test)]
use input::aim_point;
use input::cast_timing;

#[cfg(test)]
mod tests;
