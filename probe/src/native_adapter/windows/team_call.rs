//! The team call (1.7.3-dev6), the hook half: during a Take window the
//! pinged side's publisher's commit (the team's own objective call) gets a
//! few changed answers, so the game's own play takes the pinged monster.
//! What is changed and why: `native_adapter/team_call.rs`.
//!
//! Ten call-site hooks, each replacing one `call rel32`, in or out
//! together (`signal_fate::patch_all`):
//! - body 2's two calls of the commit (a, b): they mark "inside a watched
//!   commit" for the hooks below, then note the result;
//! - inside the commit, the direct Morgard hunt after its loop, the
//!   Morgard pass's detour to Serpen's, and the direct Serpen hunt after
//!   the Morgard one: run with the force on, or not run (false);
//! - inside the direct hunt, the Serpen-or-push rule (1.7.5), the enemy
//!   count, the threat check and the strength check: the game's answer is
//!   called first and noted, then changed while the force is on;
//! - in body 1, a running hunt's own strength check (the hold, 1.7.13): the
//!   game's answer is called first; a "no" is answered "yes" while the
//!   window lasts.
//!
//! Nothing is written into game memory and no game function is called that
//! the game would not call itself. A call not run is one the game would
//! have made; only its refusal record stays unwritten. Everything a commit
//! writes is the game's own code. (1.7.11-dev2's call of the play record
//! writer, "prepare", was removed in dev3.) Built only where this version's table is
//! `Some` (0.7.1, 0.7.2); elsewhere nothing is patched.
//!
//! Threads. AGENTS.md has a hook turn away anything that is not the
//! controlled athlete before taking a lock. The team's call is made by its
//! publisher, any of the five, so these hooks act inside a teammate's
//! decision, as the step hook does for the ping orders. Each hook's first
//! test is one atomic load of the window word: with no window it calls the
//! original and returns, with no lock, allocation or line. The commit hooks
//! then turn away every thread but the viewed match's worker and every
//! player state not on the pinged side. The inner hooks get no pointer that
//! names a brain: they act only while the commit hook's thread-local marker
//! is set. No lock is taken; no pointer the game passes is kept past the
//! call; the two reads after a commit go through the commit's own first
//! argument (the team plan).
use super::super::signals::*;
use super::signal_fate::{patch_all, Hook};
use super::signal_hook::{word, Step};
use super::*;
use crate::native_adapter::signal_call as call;
use crate::native_adapter::team_call::{self as tc, Memo, Own, TeamCall};
use crate::pings::play_watch::{self, Play};
use std::cell::{Cell, RefCell};

type FourFn = unsafe extern "system" fn(usize, usize, usize, usize) -> u64;
type FiveFn = unsafe extern "system" fn(usize, usize, usize, usize, usize) -> u64;
type SixFn = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize) -> u64;
type SevenFn = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize) -> u64;
type TwelveFn = unsafe extern "system" fn(
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
) -> u64;

static COMMIT: AtomicUsize = AtomicUsize::new(0);
static HUNT: AtomicUsize = AtomicUsize::new(0);
static DETOUR: AtomicUsize = AtomicUsize::new(0);
static SERPEN_HUNT: AtomicUsize = AtomicUsize::new(0);
static ENEMIES: AtomicUsize = AtomicUsize::new(0);
static THREAT: AtomicUsize = AtomicUsize::new(0);
static STRENGTH: AtomicUsize = AtomicUsize::new(0);
static RULE: AtomicUsize = AtomicUsize::new(0);
static HOLD: AtomicUsize = AtomicUsize::new(0);
/// (site RVA, patch bytes) of each hook in.
static PATCH: OnceLock<Vec<(usize, [u8; 5])>> = OnceLock::new();

thread_local! {
    /// The window's log state, on the viewed match's worker.
    static STATE: RefCell<Option<Memo>> = const { RefCell::new(None) };
    /// Set by the commit hook around the original for a watched brain: the
    /// game's own answers the inner hooks met.
    static INNER: Cell<Option<Own>> = const { Cell::new(None) };
    /// Set around the pinged monster's direct hunt: the inner hooks then
    /// change their answers.
    static FORCE: Cell<bool> = const { Cell::new(false) };
}

/// Patches the hooks in, when this version has a table. Logs the outcome.
pub(super) unsafe fn install(base: usize, logger: &Logger) {
    let Some(t) = TEAM_CALL else {
        return;
    };
    let hooks = hooks(&t);
    logger.write(&match patch_all(base, &hooks) {
        Ok(patched) => {
            let sites: Vec<String> = patched.iter().map(|(s, _)| format!("{s:#x}")).collect();
            let _ = PATCH.set(patched);
            tc::INSTALLED.store(true, Ordering::Release);
            format!(
                "PING call hooks installed sites=[{}] (a Take at a pit is the team's own call)",
                sites.join(",")
            )
        }
        Err(e) => format!(
            "PING call hooks unavailable: {e}; a Take at a pit uses the team strategy and the walk"
        ),
    });
}
fn hooks(t: &TeamCall) -> [Hook; 10] {
    let commit = |i: usize, hook: usize| Hook {
        site: t.commit_sites[i],
        bytes: t.commit_bytes[i],
        original: t.commit,
        prologue: t.commit_prologue,
        hook,
        slot: &COMMIT,
    };
    let hunt = |site: usize, bytes: [u8; 5], hook: usize, slot: &'static AtomicUsize| Hook {
        site,
        bytes,
        original: t.hunt,
        prologue: t.hunt_prologue,
        hook,
        slot,
    };
    [
        commit(0, commit_hook_a as *const () as usize),
        commit(1, commit_hook_b as *const () as usize),
        hunt(
            t.hunt_site,
            t.hunt_bytes,
            hunt_hook as *const () as usize,
            &HUNT,
        ),
        hunt(
            t.detour_site,
            t.detour_bytes,
            detour_hook as *const () as usize,
            &DETOUR,
        ),
        hunt(
            t.serpen_hunt_site,
            t.serpen_hunt_bytes,
            serpen_hunt_hook as *const () as usize,
            &SERPEN_HUNT,
        ),
        Hook {
            site: t.enemies_site,
            bytes: t.enemies_bytes,
            original: t.enemies,
            prologue: t.enemies_prologue,
            hook: enemies_hook as *const () as usize,
            slot: &ENEMIES,
        },
        Hook {
            site: t.threat_site,
            bytes: t.threat_bytes,
            original: t.threat,
            prologue: t.threat_prologue,
            hook: threat_hook as *const () as usize,
            slot: &THREAT,
        },
        Hook {
            site: t.strength_site,
            bytes: t.strength_bytes,
            original: t.strength,
            prologue: t.strength_prologue,
            hook: strength_hook as *const () as usize,
            slot: &STRENGTH,
        },
        Hook {
            site: t.rule_site,
            bytes: t.rule_bytes,
            original: t.rule,
            prologue: t.rule_prologue,
            hook: rule_hook as *const () as usize,
            slot: &RULE,
        },
        Hook {
            site: t.hold_site,
            bytes: t.hold_bytes,
            original: t.hold,
            prologue: t.hold_prologue,
            hook: hold_hook as *const () as usize,
            slot: &HOLD,
        },
    ]
}
/// True when every hook is still in; None when none were put in.
pub(super) fn intact(base: usize) -> Option<bool> {
    let patched = PATCH.get()?;
    Some(
        patched
            .iter()
            .all(|(site, bytes)| unsafe { read_call(base + site) } == *bytes),
    )
}

// ---- The window, at the step hook ----

/// A brain's step: the window's start and end lines, its side resolved,
/// its answer settled at the end. The step hook calls it on the viewed
/// match's worker, once per brain and tick.
pub(super) fn step(s: &Step, out: &mut Vec<String>) {
    let Some(t) = TEAM_CALL else {
        return;
    };
    if let Some(k) = play_watch::watched().filter(|_| s.brain != 0) {
        play_watch::note(s.side, s.index, unsafe { play(s, &t, k) });
    }
    let raw = tc::WINDOW.load(Ordering::Acquire);
    if raw == 0 {
        return;
    }
    let w = tc::decode(raw);
    let _ = STATE.try_with(|state| {
        let Ok(mut state) = state.try_borrow_mut() else {
            return;
        };
        if let Some(why) = state.as_ref().and_then(|m| tc::over(m, w, s.tick)) {
            if let Some(memo) = state.take() {
                tc::settle(memo.serial);
                out.push(memo.end(why, s.tick));
            }
            if why != tc::End::Replaced {
                tc::clear(raw);
                return;
            }
        }
        let Some(w) = w else {
            return;
        };
        if state.is_none() {
            if w.ended {
                // Ended before any step saw it.
                tc::settle(w.serial);
                tc::clear(raw);
                return;
            }
            let Some((side, _)) = call::controlled_brain() else {
                return;
            };
            // Before a spawn: the window lasts until 20 s after a spawn
            // within the gate (`pings::places`, by its tag: Morgard 0, Serpen 1).
            let spawn_in = prepare_in(w.k).unwrap_or(0);
            let memo = Memo::new(w, side, s.tick, spawn_in);
            out.push(memo.start_line());
            *state = Some(memo);
        }
        if let Some(memo) = state.as_mut() {
            if w.side.is_none() {
                tc::set_side(raw, w, memo.side);
            }
            // The team already plays the pinged monster (1.7.11-dev3): a
            // brain on the pinged side holds it as its objective, or the
            // team's play record for it is live (1.7.11-dev4). Body 2, and
            // so the commit, is not run while a play runs. Each brain's view
            // is logged once per window.
            if !w.committed && s.brain != 0 {
                let v = unsafe { view(s, w.k) };
                if let Some(line) = memo.view_line(v, s.tick) {
                    out.push(line);
                }
                if s.side == memo.side && v.plays(w.k) {
                    tc::mark_committed(w.serial);
                    let phase = if tc::plays(w.k, v.objective.0, v.objective.1) {
                        v.objective.1
                    } else {
                        v.phase
                    };
                    out.push(memo.already(s.index, phase, s.tick));
                }
            }
        }
    });
}

// ---- The commit ----

/// The player state's index when a window steers, this is the viewed
/// match's worker and the player is on the pinged side.
unsafe fn watched(player: usize) -> Option<(u8, tc::Window)> {
    let w = tc::steering()?;
    Some((pinged(player, w)?, w))
}
/// The player state's index when this is the viewed match's worker and the
/// player is on window `w`'s side.
unsafe fn pinged(player: usize, w: tc::Window) -> Option<u8> {
    if !crate::perf::on_worker_thread() {
        return None;
    }
    let own = word(player, SIGNAL_PLAYER_SIDE)?;
    let index = std::ptr::read_unaligned((player + SIGNAL_PLAYER_INDEX) as *const u32);
    (Some(own) == w.side.map(u64::from) && index < 5).then_some(index as u8)
}
unsafe fn commit(a: [usize; 7]) -> u64 {
    let original: SevenFn = std::mem::transmute(COMMIT.load(Ordering::Acquire));
    if tc::WINDOW.load(Ordering::Acquire) == 0 {
        return original(a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
    }
    let who = catch_unwind(AssertUnwindSafe(|| watched(a[2])))
        .ok()
        .flatten();
    let Some((index, w)) = who else {
        return original(a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
    };
    let outer = INNER
        .try_with(|c| c.replace(Some(Own::default())))
        .ok()
        .flatten();
    let result = original(a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
    let own = INNER
        .try_with(|c| c.replace(outer))
        .ok()
        .flatten()
        .unwrap_or_default();
    let _ = catch_unwind(AssertUnwindSafe(|| {
        report(a[0], index, w, result as u8 != 0, own)
    }));
    result
}
/// After a watched commit call: the pinged monster committed (its record
/// is a play now), or the direct hunt's reason for it. Read through the
/// commit's first argument, the team plan.
unsafe fn report(plan: usize, index: u8, w: tc::Window, committed: bool, own: Own) {
    let Some(t) = TEAM_CALL else {
        return;
    };
    if plan == 0 || !plan.is_multiple_of(8) {
        return;
    }
    let k = usize::from(w.k);
    let byte = |offset: usize| std::ptr::read_unaligned((plan + offset) as *const u8);
    let ours = committed && byte(t.record_none + k * t.record_stride) != 2;
    if ours {
        tc::mark_committed(w.serial);
    }
    let at = t.answer + k * t.answer_stride;
    let answered = std::ptr::read_unaligned((plan + at) as *const u64);
    let why = (byte(at + 8), byte(at + 9), byte(at + 10));
    let tick = call::TICK.load(Ordering::Relaxed);
    let line = STATE
        .try_with(|state| {
            let mut state = state.try_borrow_mut().ok()?;
            let memo = state.as_mut().filter(|m| m.serial == w.serial)?;
            if ours {
                return Some(memo.committed(index, own, tick));
            }
            // A refusal the direct hunt gave in this window (not an older
            // record) that does not clear by itself: the ping's rows read
            // declined at once; a later commit still turns them to accepted
            // (1.7.11-dev2; 1.7.3-dev7 declined on any refusal).
            if answered >= memo.start && tc::final_refusal(why.0) {
                tc::set_answer(w.serial, tc::Answer::Refused);
            }
            memo.refused(index, why, own, tick)
        })
        .ok()
        .flatten();
    if let (Some(line), Some(shared)) = (line, SHARED.get()) {
        shared.logger.write(&line);
    }
}
/// One brain's view of the team's play for monster `k` (1.7.11-dev4).
unsafe fn view(s: &Step, k: u8) -> tc::View {
    let byte = |offset: usize| std::ptr::read_unaligned((s.brain + offset) as *const u8);
    let (record_none, phase) = TEAM_CALL.map_or((2, 0), |t| {
        let record = SIGNAL_TEAM_PLAN + usize::from(k.min(1)) * t.record_stride;
        (byte(record + t.record_none), byte(record + t.record_phase))
    });
    tc::View {
        side: s.side,
        index: s.index,
        objective: (byte(SIGNAL_OBJECTIVE), byte(SIGNAL_OBJECTIVE + 1)),
        record_none,
        phase,
        plan: word(s.brain, SIGNAL_BIG_PLAN),
    }
}
/// What this brain holds of the team's play for monster `k` (the watch's
/// log lines).
unsafe fn play(s: &Step, t: &TeamCall, k: u8) -> Play {
    let k = usize::from(k.min(1));
    let plan = s.brain + SIGNAL_TEAM_PLAN;
    let byte = |offset: usize| std::ptr::read_unaligned((plan + offset) as *const u8);
    let tick = |offset: usize| std::ptr::read_unaligned((plan + offset) as *const u64);
    let record = k * t.record_stride;
    let stop = t.stop + k * t.answer_stride;
    Play {
        plan: word(s.brain, SIGNAL_BIG_PLAN).unwrap_or(0),
        phase: (byte(t.record_none + record) != 2).then(|| byte(t.record_phase + record)),
        arrive: tick(t.arrive + k * 8),
        deadline: tick(t.deadline + k * 8),
        stop: (tick(stop), byte(stop + 8)),
        dpt: tick(t.pred_dpt + k * 8),
    }
}
/// The ticks until monster `k` (Serpen 0, Morgard 1) spawns, when it is not
/// up and spawns within the gate; None when up or further away.
fn prepare_in(k: u8) -> Option<u64> {
    crate::pings::places::prepare_in(1 - k.min(1)).map(|(ticks, _)| ticks)
}
fn note(change: impl FnOnce(&mut Own)) {
    let _ = INNER.try_with(|c| {
        if let Some(mut own) = c.get() {
            change(&mut own);
            c.set(Some(own));
        }
    });
}
/// The steering window, when this call runs inside a watched commit.
fn in_watched_commit() -> Option<tc::Window> {
    INNER.try_with(Cell::get).ok().flatten()?;
    tc::steering()
}
fn forcing() -> bool {
    FORCE.try_with(Cell::get).unwrap_or(false)
}

unsafe extern "system" fn commit_hook_a(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
) -> u64 {
    commit([a, b, c, d, e, f, g])
}
unsafe extern "system" fn commit_hook_b(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
) -> u64 {
    commit([a, b, c, d, e, f, g])
}

// ---- The hold ----

/// A running hunt's strength check: team plan, k, ?, the player state, two
/// on the stack. False ends the hunt (after a second check); held at true
/// for the pinged monster and side while the window lasts.
unsafe extern "system" fn hold_hook(
    a: usize,
    k: usize,
    c: usize,
    player: usize,
    e: usize,
    f: usize,
) -> u64 {
    let original: SixFn = std::mem::transmute(HOLD.load(Ordering::Acquire));
    let result = original(a, k, c, player, e, f);
    if tc::WINDOW.load(Ordering::Acquire) == 0 || result as u8 != 0 {
        return result;
    }
    let held = catch_unwind(AssertUnwindSafe(|| {
        let w = tc::holding(k)?;
        let index = pinged(player, w)?;
        let tick = call::TICK.load(Ordering::Relaxed);
        let line = STATE
            .try_with(|state| {
                let mut state = state.try_borrow_mut().ok()?;
                let memo = state.as_mut().filter(|m| m.serial == w.serial)?;
                memo.held(index, tick)
            })
            .ok()
            .flatten();
        if let (Some(line), Some(shared)) = (line, SHARED.get()) {
            shared.logger.write(&line);
        }
        Some(())
    }));
    if matches!(held, Ok(Some(()))) {
        1
    } else {
        result
    }
}

// ---- Inside the commit: the direct hunts ----

/// A direct hunt call for monster `k` (0 Serpen, 1 Morgard): not run
/// (false) during a window for the other monster, run with the force on
/// during a window for this one.
#[allow(clippy::too_many_arguments)]
unsafe fn direct_hunt(slot: &AtomicUsize, k: u8, a: [usize; 12]) -> u64 {
    let original: TwelveFn = std::mem::transmute(slot.load(Ordering::Acquire));
    let run = |a: [usize; 12]| {
        original(
            a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11],
        )
    };
    if tc::WINDOW.load(Ordering::Acquire) == 0 {
        return run(a);
    }
    match in_watched_commit() {
        Some(w) if w.k != k => 0,
        Some(_) => {
            let _ = FORCE.try_with(|c| c.set(true));
            let result = run(a);
            let _ = FORCE.try_with(|c| c.set(false));
            result
        }
        None => run(a),
    }
}
/// The commit's direct Morgard hunt after its loop.
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn hunt_hook(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
    h: usize,
    i: usize,
    j: usize,
    k: usize,
    l: usize,
) -> u64 {
    direct_hunt(&HUNT, 1, [a, b, c, d, e, f, g, h, i, j, k, l])
}
/// The commit's direct Serpen hunt after the Morgard one.
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn serpen_hunt_hook(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
    h: usize,
    i: usize,
    j: usize,
    k: usize,
    l: usize,
) -> u64 {
    direct_hunt(&SERPEN_HUNT, 0, [a, b, c, d, e, f, g, h, i, j, k, l])
}
/// The Morgard pass's detour to Serpen's direct hunt: not run (false)
/// during a Take Morgard window; otherwise the game's own call.
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn detour_hook(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
    h: usize,
    i: usize,
    j: usize,
    k: usize,
    l: usize,
) -> u64 {
    let original: TwelveFn = std::mem::transmute(DETOUR.load(Ordering::Acquire));
    if tc::WINDOW.load(Ordering::Acquire) != 0 && in_watched_commit().is_some_and(|w| w.k == 1) {
        return 0;
    }
    original(a, b, c, d, e, f, g, h, i, j, k, l)
}

// ---- Inside the direct hunt ----

/// The count of enemies going for the monster. Forced: 0 (refusal 9 is
/// "over 2").
unsafe extern "system" fn enemies_hook(a: usize, b: usize, c: usize, d: usize) -> u64 {
    let original: FourFn = std::mem::transmute(ENEMIES.load(Ordering::Acquire));
    let result = original(a, b, c, d);
    if tc::WINDOW.load(Ordering::Acquire) != 0 && forcing() {
        note(|own| own.enemies = Some(result as u32));
        return 0;
    }
    result
}
/// The threat check, asked when fewer teammates are in reach than the mask
/// count + 2. Forced: false, so the hunt goes on to the strength check
/// (refusal 10 is true).
unsafe extern "system" fn threat_hook(a: usize, b: usize, c: usize, d: usize, e: usize) -> u64 {
    let original: FiveFn = std::mem::transmute(THREAT.load(Ordering::Acquire));
    let result = original(a, b, c, d, e);
    if tc::WINDOW.load(Ordering::Acquire) != 0 && forcing() {
        note(|own| own.threat = Some(result as u8 != 0));
        return 0;
    }
    result
}
/// The final strength check. Forced: true (refusal 11 is false). On 0.8.0
/// the site calls a one-argument closure around the check; the six
/// arguments are passed through as they came, so the closure reads its one.
unsafe extern "system" fn strength_hook(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
) -> u64 {
    let original: SixFn = std::mem::transmute(STRENGTH.load(Ordering::Acquire));
    let result = original(a, b, c, d, e, f);
    if tc::WINDOW.load(Ordering::Acquire) != 0 && forcing() {
        note(|own| own.strength = Some(result as u8 != 0));
        return 1;
    }
    result
}
/// The Serpen-or-push rule (1.7.5): while a team holds the Morgard buff the
/// game pushes instead of taking Serpen. Forced: true (refusal 3 is false).
unsafe extern "system" fn rule_hook(a: usize, b: usize, c: usize, d: usize) -> u64 {
    let original: FourFn = std::mem::transmute(RULE.load(Ordering::Acquire));
    let result = original(a, b, c, d);
    if tc::WINDOW.load(Ordering::Acquire) != 0 && forcing() {
        note(|own| own.rule = Some(result as u8 != 0));
        return 1;
    }
    result
}
