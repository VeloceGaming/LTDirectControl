//! No waiting from an SDK callback. The only wait is between published frames.
use crate::{platform_input::Keys, Logger};
use std::collections::{BTreeSet, VecDeque};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

pub type MatchKey = (u64, u64, u64);

/// A match the player left mid-way: the game finishes it in the background
/// at full speed, and the mod's per-tick work for it is skipped from the
/// first step (read lock-free; 0 = none).
static LEFT_MATCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// After a start or resume, samples from before it are not yet stale.
/// Most ticks the worker may run ahead of playback, and the most one client
/// frame may play: the match keeps full speed down to 60 / MAX_LEAD fps.
pub const MAX_LEAD: usize = 4;
/// While the AI drives, the game's own speed field (0.5x to 3x) is followed:
/// the worker may run `ceil(multiplier)` frame leads ahead, at most this many
/// ticks (3x at the lowest frame rate the frame lead covers).
pub const MAX_SPECTATOR_LEAD: usize = 12;
/// `SPECTATOR fields` lines written per match.
const FIELD_LINES: u32 = 200;
/// The `SPECTATOR multiplier=` window.
const SPECTATOR_WINDOW: Duration = Duration::from_secs(10);
/// Share of each new frame time in the running average.
const FRAME_WEIGHT: f32 = 0.1;
/// The most one frame may exceed the running average by, in ticks.
const FRAME_STEP: f32 = 0.4;
/// A longer gap between running frames is a pause, not a frame.
const FRAME_GAP: Duration = Duration::from_millis(250);
/// Playback rate is reported over windows of this length.
const RATE_WINDOW: Duration = Duration::from_secs(10);
/// Lead changes and slow-playback windows logged per match at every level.
const REPORTS: u32 = 8;
/// Owed playback time is paid back at most this many ticks per frame (the
/// match then runs at most 25% fast for a few frames instead of playing two
/// ticks in every frame).
const PAYBACK: f32 = 0.25;
/// The most owed playback time kept, in ticks; beyond it the match drops
/// the time (it ran slow by up to the 5% the lead tolerates).
const MAX_OWED: f32 = 2.;
/// Frames whose played ticks are logged after a lead change.
const TRACE_FRAMES: usize = 60;
/// The fixed lead of a match bound with the hidden switch `perf_pacing_off`
/// on: the lead the frame timing settles on under a 60-72 fps cap today.
pub const PACING_OFF_LEAD: usize = 2;

/// The game's viewer adds each frame's time to a clock and plays one queued
/// tick per tick of it; when the queue runs empty the rest stays in the
/// clock (read from the code), so time owed while the worker was one tick
/// ahead used to come back as two ticks in every frame once the lead rose.
/// Given the clock and the owed time (both in ticks) before a running frame:
/// whole ticks the last frame could not play move to `owed`, owed time
/// above [`MAX_OWED`] is dropped, and at most [`PAYBACK`] returns to the
/// clock. Returns (clock, owed, dropped).
fn smooth(clock: f32, owed: f32) -> (f32, f32, f32) {
    if !clock.is_finite() || clock < 0. {
        return (clock, owed, 0.);
    }
    let held = clock.floor();
    let owed = owed + held;
    let dropped = (owed - MAX_OWED).max(0.);
    let owed = owed - dropped;
    let back = owed.min(PAYBACK);
    (clock - held + back, owed - back, dropped)
}
/// How many ticks the worker may run ahead when a client frame lasts
/// `ticks` ticks on average. One frame can only play what is queued, so
/// below 60 fps a lead of 1 slows the match in proportion. The lead rises
/// once the match would run more than 5% slow, and falls again only when
/// the smaller lead is nearly enough, so it does not flip at a boundary.
fn lead_for(current: usize, ticks: f32) -> usize {
    let current = current.clamp(1, MAX_LEAD);
    let needed = |slack: f32| ((ticks - slack).ceil() as usize).clamp(1, MAX_LEAD);
    if ticks > current as f32 * 1.05 {
        needed(0.05 * current as f32)
    } else if ticks <= (current - 1) as f32 * 1.02 {
        needed(0.02)
    } else {
        current
    }
}
/// The game's playback speed field (`config+0x14`) as a multiplier: the
/// speed buttons write 0.5, 1, 1.5, 2 or 3 there (seen in game, 1.5.1-dev1,
/// 0.6.5). Anything outside 0.25..=4, or not a number, counts as 1. The
/// game's pause writes 0; [`NativeTiming::spectator_fields`] handles that
/// before this is asked.
pub fn spectator_multiplier(speed: f32) -> f32 {
    if speed.is_finite() && (0.25..=4.).contains(&speed) {
        speed
    } else {
        1.
    }
}
/// AI phase: ticks the worker may run ahead at `multiplier` when the frame
/// lead is `frame_lead`.
fn spectator_lead(frame_lead: usize, multiplier: f32) -> usize {
    let times = spectator_multiplier(multiplier).ceil() as usize;
    (times * frame_lead.clamp(1, MAX_LEAD)).clamp(1, MAX_SPECTATOR_LEAD)
}
/// Which of the game's playback fields the viewer hook overwrites for one
/// frame, besides sync off (`config+0`) and mode 0 (`config+0x10`), which
/// are always forced (mode 0 keeps the game's highlight button dead). Only
/// overwritten fields are put back afterwards, so a value the game writes to
/// a field the hook leaves alone is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackPlan {
    /// Speed 1.0 (`config+0x14`).
    pub force_speed: bool,
    /// Pause cleared (`config+0x48`).
    pub clear_pause: bool,
}
/// Control (and anything that is not the AI phase): speed and pause forced,
/// as before. AI phase: speed and pause left to the game.
pub fn playback_plan(phase: Option<Phase>) -> PlaybackPlan {
    let ai = phase == Some(Phase::Ai);
    PlaybackPlan {
        force_speed: !ai,
        clear_pause: !ai,
    }
}
fn key_id(key: MatchKey) -> u64 {
    // Never 0, so 0 can mean "none".
    (key.0 ^ key.1.rotate_left(21) ^ key.2.rotate_left(42)) | 1
}
/// Worker: this match was left by the player; do nothing for it.
pub fn left_match(key: MatchKey) -> bool {
    LEFT_MATCH.load(std::sync::atomic::Ordering::Relaxed) == key_id(key)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Armed,
    Loading,
    Ready,
    Running,
    Paused,
    Ai,
    Released,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionAction {
    Start,
    Pause,
    Resume,
    ReturnAi,
    TakeControl,
}
struct State {
    generation: u64,
    traces: VecDeque<crate::input_trace::FrameTrace>,
    trace_count: usize,
    native_trace_count: usize,
    retired: BTreeSet<MatchKey>,
    binding_window: bool,
    phase: Phase,
    reason: String,
    installed: bool,
    client: Option<u64>,
    heartbeat: Option<Instant>,
    battlefield: bool,
    selected: bool,
    previous_start: bool,
    previous_release: bool,
    key: Option<MatchKey>,
    worker: Option<u64>,
    sender: Option<usize>,
    view: Option<usize>,
    began: Instant,
    running: Option<Instant>,
    /// Whether the client saw the match running last frame, and since when.
    produced: usize,
    consumed: usize,
    /// Ticks the worker may run ahead of playback (1..=MAX_LEAD), from the
    /// average client frame time in ticks.
    lead: usize,
    frame_ticks: f32,
    /// Playback time the viewer could not play yet, held back to be paid
    /// back gently, and time dropped this match (both in ticks); see
    /// [`smooth`].
    owed: f32,
    dropped: f32,
    /// After a lead change: ticks played per frame, the most owed and the
    /// time dropped meanwhile, logged once [`TRACE_FRAMES`] frames are in.
    lead_trace: Option<LeadTrace>,
    /// The previous running frame; the playback-rate window (start,
    /// frames consumed then); log budgets.
    frame_at: Option<Instant>,
    rate: Option<(Instant, usize)>,
    lead_changes: u32,
    slow_reports: u32,
    startup_shop_pending: bool,
    role_fallback: bool,
    boundary_seen: bool,
    bootstrap_applied: bool,
    first_view_seen: bool,
    pause_acknowledged: bool,
    worker_calls: usize,
    viewer_calls: usize,
    worker_bind_base: usize,
    viewer_bind_base: usize,
    played_tick: usize,
    pending_action: Option<(MatchKey, Phase, SessionAction)>,
    /// Last worker progress while running (crate::worker_watch), and when a
    /// reported stall began.
    progress: Option<Instant>,
    stalled: Option<Instant>,
    /// When the stalled worker's stack was last logged, and how many times.
    stack_logged: Option<(Instant, u8)>,
    /// AI phase: the game's speed field as a multiplier (see
    /// [`spectator_multiplier`]); 1 outside the AI phase.
    spectator: f32,
    /// The most ticks that can be queued now: the highest lead the worker
    /// produced under until the queue fell back under the current lead. The
    /// frame-count guard allows this many, so a lower lead (F11, a slower
    /// speed button) never releases the session while the queue drains.
    peak_lead: usize,
    /// After F11 from the AI phase: the AI lead then and frames since,
    /// logged once the queue is back under the control lead.
    drain: Option<(usize, u32)>,
    /// The multiplier changed, or the game was paused, since the playback
    /// rate window began: that window is not judged slow (see `frame_at`).
    rate_unsteady: bool,
    /// The four raw playback fields last seen in the AI phase (sync, mode,
    /// speed bits, paused) and `SPECTATOR fields` lines written this match.
    fields_seen: Option<(u8, u32, u32, u8)>,
    field_lines: u32,
    window: SpectatorWindow,
    /// `perf_pacing_off` as latched when this match was bound: running
    /// viewer frames go to the game untouched and the worker keeps the
    /// fixed [`PACING_OFF_LEAD`]. Never changes mid-match.
    pacing_off: bool,
}
/// AI-phase playback over one [`SPECTATOR_WINDOW`].
#[derive(Default)]
struct SpectatorWindow {
    start: Option<Instant>,
    frames: u32,
    ticks: usize,
    queue: usize,
    multiplier: f32,
    wait: Duration,
}
struct LeadTrace {
    change: (usize, usize),
    played: Vec<usize>,
    owed_peak: f32,
    dropped_from: f32,
}
pub struct NativeTiming {
    state: Mutex<State>,
    wake: Condvar,
    enabled: bool,
    /// The hidden switch `perf_pacing_off` as read this frame; it applies
    /// from the next match bound ([`State::pacing_off`]).
    pacing_off_wanted: std::sync::atomic::AtomicBool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Native,
    Bootstrap,
    Paused,
    Running,
}
impl NativeTiming {
    #[cfg(test)]
    pub(crate) fn running_test_worker(key: MatchKey) -> Self {
        let t = Self::new(true);
        {
            let mut s = t.state.lock().unwrap();
            s.phase = Phase::Running;
            s.key = Some(key);
            s.worker = Some(crate::platform_input::thread_id());
            s.selected = true;
            s.battlefield = true;
            s.installed = true;
            s.heartbeat = Some(Instant::now());
        }
        t
    }
    /// A session in `phase` on the battlefield, owned by this thread's
    /// client (window tests); None: off the battlefield.
    #[cfg(test)]
    pub(crate) fn set_test_phase(&self, phase: Option<Phase>) {
        let mut s = self.state.lock().unwrap();
        s.installed = true;
        s.battlefield = phase.is_some();
        s.client = Some(crate::platform_input::thread_id());
        s.key = Some((1, 2, 3));
        if let Some(phase) = phase {
            s.phase = phase;
        }
    }
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            pacing_off_wanted: std::sync::atomic::AtomicBool::new(false),
            wake: Condvar::new(),
            state: Mutex::new(State {
                generation: 0,
                traces: VecDeque::new(),
                trace_count: 0,
                native_trace_count: 0,
                retired: BTreeSet::new(),
                binding_window: true,
                phase: Phase::Armed,
                reason: String::new(),
                installed: false,
                client: None,
                heartbeat: None,
                battlefield: false,
                selected: false,
                previous_start: false,
                previous_release: false,
                key: None,
                worker: None,
                sender: None,
                view: None,
                began: Instant::now(),
                running: None,
                produced: 0,
                consumed: 0,
                lead: 1,
                frame_ticks: 1.,
                owed: 0.,
                dropped: 0.,
                lead_trace: None,
                frame_at: None,
                rate: None,
                lead_changes: 0,
                slow_reports: 0,
                startup_shop_pending: false,
                role_fallback: false,
                boundary_seen: false,
                bootstrap_applied: false,
                first_view_seen: false,
                pause_acknowledged: false,
                worker_calls: 0,
                viewer_calls: 0,
                worker_bind_base: 0,
                viewer_bind_base: 0,
                played_tick: 0,
                pending_action: None,
                progress: None,
                stalled: None,
                stack_logged: None,
                spectator: 1.,
                peak_lead: 1,
                drain: None,
                rate_unsteady: false,
                fields_seen: None,
                field_lines: 0,
                window: SpectatorWindow::default(),
                pacing_off: false,
            }),
        }
    }
    /// Client, once per frame: the hidden switch `perf_pacing_off`. A change
    /// is logged and applies from the next match, so no match is half paced.
    /// Returns whether it changed.
    pub fn configure_pacing_off(&self, on: bool, log: &Logger) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        if self.pacing_off_wanted.swap(on, Relaxed) == on {
            return false;
        }
        log.write(&format!(
            "PERF perf_pacing_off={on}: from the next match, {}",
            if on {
                "running viewer frames go to the game untouched and the worker stays at most 2 ticks ahead (start and pause holds unchanged)"
            } else {
                "pacing as usual"
            }
        ));
        true
    }
    /// True while this match was bound with `perf_pacing_off` on.
    pub fn pacing_off(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.pacing_off)
    }
    /// Viewer: whether a frame in `mode` goes to the game's update untouched
    /// (no frame-clock write, no dt trim, no playback-field override). Only
    /// running frames of a match bound with `perf_pacing_off` on; the
    /// start hold and pause still hold the viewer as always.
    pub fn untouched(&self, mode: ViewMode) -> bool {
        mode == ViewMode::Running && self.pacing_off()
    }
    /// Ticks the worker may run ahead now: the frame lead, times the game's
    /// speed multiplier (rounded up) in the AI phase.
    fn effective_lead(s: &State) -> usize {
        if s.phase == Phase::Ai {
            spectator_lead(s.lead, s.spectator)
        } else {
            s.lead
        }
    }
    /// The most ticks one frame may play before the session is released:
    /// never fewer than before this build ([`MAX_LEAD`]), and never fewer
    /// than can be queued ([`State::peak_lead`]).
    fn frame_limit(s: &State) -> usize {
        MAX_LEAD.max(2).max(s.peak_lead)
    }
    /// Viewer: which playback fields to overwrite this frame.
    pub fn playback_plan(&self) -> PlaybackPlan {
        playback_plan(self.phase())
    }
    /// Viewer, each accepted frame, with the four raw playback fields as
    /// read before the hook wrote anything. In the AI phase the speed field
    /// becomes the multiplier, and every change is logged (Verbose).
    pub fn spectator_fields(&self, sync: u8, mode: u32, speed: u32, paused: u8, log: &Logger) {
        let Ok(mut s) = self.state.lock() else { return };
        if s.phase != Phase::Ai {
            s.fields_seen = None;
            s.spectator = 1.;
            return;
        }
        // The game's pause button writes speed 0 (seen in game, 1.5.1-dev1):
        // the multiplier and the lead stay as they were, and no line is
        // written, so resuming at the same speed is no change either.
        if f32::from_bits(speed) == 0. {
            s.rate_unsteady = true;
            return;
        }
        let multiplier = spectator_multiplier(f32::from_bits(speed));
        if multiplier != s.spectator {
            s.spectator = multiplier;
            s.rate_unsteady = true;
            // A higher lead lets the worker run further ahead at once.
            self.wake.notify_all();
        }
        let fields = (sync, mode, speed, paused);
        if s.fields_seen == Some(fields) {
            return;
        }
        s.fields_seen = Some(fields);
        if s.field_lines >= FIELD_LINES {
            return;
        }
        s.field_lines += 1;
        log.write(&format!(
            "SPECTATOR fields sync={sync} mode={mode} speed={} paused={paused} multiplier={multiplier} lead={}{}",
            f32::from_bits(speed),
            Self::effective_lead(&s),
            if s.field_lines == FIELD_LINES {
                "; later changes are not logged this match"
            } else {
                ""
            }
        ));
    }
    /// After a running frame in the AI phase: playback averages, written as
    /// one `SPECTATOR multiplier=` line per [`SPECTATOR_WINDOW`].
    fn spectator_window(s: &mut State, used: usize, queue: usize, log: &Logger) {
        let now = Instant::now();
        let start = *s.window.start.get_or_insert(now);
        s.window.frames += 1;
        s.window.ticks += used;
        s.window.queue += queue;
        s.window.multiplier += s.spectator;
        let length = now.duration_since(start);
        if length < SPECTATOR_WINDOW {
            return;
        }
        let w = std::mem::take(&mut s.window);
        let frames = w.frames.max(1) as f32;
        log.write(&format!(
            "SPECTATOR multiplier={:.2} ticks_per_frame={:.2} queue={:.2} worker_wait_pct={:.0} frames={} window_s={:.1} lead={} frame_lead={}",
            w.multiplier / frames,
            w.ticks as f32 / frames,
            w.queue as f32 / frames,
            100. * w.wait.as_secs_f32() / length.as_secs_f32(),
            w.frames,
            length.as_secs_f32(),
            Self::effective_lead(s),
            s.lead
        ));
    }
    pub fn installed(&self, ok: bool, reason: &str, log: &Logger) {
        let Ok(mut s) = self.state.lock() else { return };
        self.wake.notify_all();
        s.installed = ok;
        log.write(&format!("NATIVE install ok={ok} {reason}"));
        if !ok {
            Self::release(&mut s, reason, log);
        }
    }
    fn release(s: &mut State, reason: &str, log: &Logger) {
        if s.phase == Phase::Released {
            return;
        }
        s.phase = Phase::Released;
        s.pending_action = None;
        s.reason = reason.into();
        crate::athlete_rules::clear();
        log.write(&format!(
            "NATIVE RELEASE reason={reason} produced={} consumed={} played_tick={} elapsed_ms={}",
            s.produced,
            s.consumed,
            s.played_tick,
            s.began.elapsed().as_millis()
        ));
    }
    pub fn cancel(&self, reason: &str, log: &Logger) {
        if let Ok(mut s) = self.state.lock() {
            self.wake.notify_all();
            Self::release(&mut s, reason, log);
        }
    }
    pub fn heartbeat(&self, battlefield: bool, selected: bool, keys: Keys, log: &Logger) {
        let auto_start = crate::settings::option("start_mode") == 1.;
        self.heartbeat_with_start(battlefield, selected, keys, auto_start, log);
    }
    fn heartbeat_with_start(
        &self,
        battlefield: bool,
        selected: bool,
        keys: Keys,
        auto_start: bool,
        log: &Logger,
    ) {
        let Ok(mut s) = self.state.lock() else { return };
        self.wake.notify_all();
        let was_battlefield = s.battlefield;
        s.client = Some(crate::platform_input::thread_id());
        s.heartbeat = Some(Instant::now());
        s.battlefield = battlefield;
        s.selected = selected;
        // The deadline must work even if neither native hook ever arrives.
        Self::check_limits(&mut s, log);
        if keys.release && !s.previous_release {
            if matches!(s.phase, Phase::Loading | Phase::Armed) {
                Self::release(&mut s, "F12 during startup", log);
            } else if matches!(s.phase, Phase::Ready | Phase::Running | Phase::Paused) {
                if let Some(key) = s.key {
                    s.pending_action = Some((key, s.phase, SessionAction::ReturnAi));
                }
            }
        }
        if was_battlefield && !battlefield && s.key.is_some() {
            Self::release(&mut s, "Left battlefield", log);
            if let Some(key) = s.key {
                LEFT_MATCH.store(key_id(key), std::sync::atomic::Ordering::Relaxed);
                log.write("SESSION left mid-match; the game finishes it in the background without the mod's per-tick work");
            }
        }
        if s.phase == Phase::Loading
            && s.boundary_seen
            && s.bootstrap_applied
            && s.pause_acknowledged
            && battlefield
            && selected
        {
            s.phase = Phase::Ready;
            if auto_start && !s.role_fallback && s.pending_action.is_none() {
                if let Some(key) = s.key {
                    s.pending_action = Some((key, Phase::Ready, SessionAction::Start));
                }
            }
            log.write(&format!(
                "NATIVE READY produced={} consumed={} played_tick={} load_ms={}",
                s.produced,
                s.consumed,
                s.played_tick,
                s.began.elapsed().as_millis()
            ));
        }
        if keys.start && !s.previous_start && s.phase == Phase::Ai {
            if let Some(key) = s.key {
                s.pending_action = Some((key, Phase::Ai, SessionAction::TakeControl));
            }
        } else if keys.start
            && !s.previous_start
            && matches!(s.phase, Phase::Ready | Phase::Paused)
            && s.pending_action.is_none()
        {
            s.phase = Phase::Running;
            s.running.get_or_insert_with(Instant::now);
            log.write("NATIVE START/RESUME backup F11; playback=1x maximum frame lead=1");
        } else if keys.start && !s.previous_start && s.phase == Phase::Running {
            // F11 also pauses: queue the same action as the Pause button, so
            // pending orders are cleared exactly as for a click.
            if let (Some(key), None) = (s.key, s.pending_action) {
                s.pending_action = Some((key, Phase::Running, SessionAction::Pause));
                log.write("SESSION pause requested by F11");
            }
        }
        s.previous_start = keys.start;
        s.previous_release = keys.release;
    }
    pub fn phase(&self) -> Option<Phase> {
        let s = self.state.lock().ok()?;
        Self::client_owned(&s, None).then_some(s.phase)
    }
    pub fn ui_phase(&self) -> Option<Phase> {
        let s = self.state.lock().ok()?;
        (s.installed && s.battlefield && s.client == Some(crate::platform_input::thread_id()))
            .then_some(s.phase)
    }
    /// Claim the one startup opening; AI handoff permanently forfeits it.
    pub fn claim_startup_shop(&self) -> bool {
        let Ok(mut s) = self.state.lock() else {
            return false;
        };
        if !s.startup_shop_pending
            || !Self::client_owned(&s, None)
            || !matches!(s.phase, Phase::Ready | Phase::Running | Phase::Paused)
        {
            return false;
        }
        s.startup_shop_pending = false;
        true
    }
    /// The first complete publication has made the tick-one roster available.
    pub fn roster_ready(&self) -> bool {
        self.state.lock().is_ok_and(|s| {
            s.key.is_some() && s.boundary_seen && (s.bootstrap_applied || s.phase == Phase::Ai)
        })
    }
    pub fn mark_role_fallback(&self, key: MatchKey) {
        if let Ok(mut s) = self.state.lock() {
            if s.key == Some(key) && matches!(s.phase, Phase::Loading | Phase::Ai) {
                s.role_fallback = true;
            }
        }
    }
    pub fn match_key(&self) -> Option<MatchKey> {
        self.state.lock().ok()?.key
    }
    /// Cosmetic durations follow frames actually played, including pauses.
    pub fn presentation_tick(&self) -> usize {
        self.state.lock().map_or(0, |s| s.played_tick)
    }
    pub fn generation(&self) -> u64 {
        self.state.lock().map_or(0, |s| s.generation)
    }
    pub fn set_binding_window(&self, allowed: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.binding_window = allowed;
        }
    }
    /// Only the client may prepare another battle, after release and outside
    /// the battlefield. Result/replay scenes are not pre-match boundaries.
    pub fn needs_rearm(&self, pre_match: bool, save_exit: bool) -> bool {
        self.state.lock().is_ok_and(|s| {
            s.installed && !s.battlefield && (save_exit || pre_match && s.phase == Phase::Released)
        })
    }
    /// Call after clearing session consumers, while the coordinator is still
    /// released. Native patches remain installed; old pointers are forgotten.
    pub fn rearm(&self, save_exit: bool, keys: Keys, log: &Logger) {
        let Ok(mut s) = self.state.lock() else { return };
        self.wake.notify_all();
        if !s.installed || s.battlefield || !save_exit && s.phase != Phase::Released {
            return;
        }
        if save_exit {
            s.retired.clear();
        } else if let Some(key) = s.key {
            s.retired.insert(key);
        }
        s.generation = s.generation.wrapping_add(1);
        s.traces.clear();
        s.trace_count = 0;
        s.native_trace_count = 0;
        s.phase = Phase::Armed;
        s.reason.clear();
        s.key = None;
        s.worker = None;
        crate::worker_watch::bind(0);
        s.progress = None;
        s.stalled = None;
        s.stack_logged = None;
        s.sender = None;
        s.view = None;
        s.selected = false;
        s.previous_start = keys.start;
        s.previous_release = keys.release;
        s.began = Instant::now();
        s.running = None;
        s.produced = 0;
        s.consumed = 0;
        s.lead = 1;
        s.frame_ticks = 1.;
        s.owed = 0.;
        s.dropped = 0.;
        s.lead_trace = None;
        s.frame_at = None;
        s.rate = None;
        s.lead_changes = 0;
        s.slow_reports = 0;
        s.spectator = 1.;
        s.peak_lead = 1;
        s.drain = None;
        s.rate_unsteady = false;
        s.fields_seen = None;
        s.field_lines = 0;
        s.window = SpectatorWindow::default();
        s.pacing_off = false;
        s.played_tick = 0;
        s.startup_shop_pending = false;
        s.role_fallback = false;
        s.boundary_seen = false;
        s.bootstrap_applied = false;
        s.first_view_seen = false;
        s.pause_acknowledged = false;
        s.pending_action = None;
        s.worker_bind_base = s.worker_calls;
        s.viewer_bind_base = s.viewer_calls;
        log.write(&format!("SESSION REARM generation={} save_exit={save_exit} retired_keys={}; waiting for new foreground worker tick 1", s.generation, s.retired.len()));
    }
    /// Session phase as seen by this match's simulation worker. `phase()`
    /// answers only on the bound client thread and is None on the worker.
    pub fn worker_phase(&self, key: MatchKey) -> Option<Phase> {
        let s = self.state.lock().ok()?;
        (s.key == Some(key) && s.worker == Some(crate::platform_input::thread_id()))
            .then_some(s.phase)
    }
    pub fn owns_worker(&self, key: MatchKey) -> bool {
        self.state.lock().is_ok_and(|s| {
            s.key == Some(key)
                && s.worker == Some(crate::platform_input::thread_id())
                && s.phase != Phase::Armed
                && (s.phase != Phase::Released || s.battlefield)
        })
    }
    /// UI callbacks retain only this coordinator, not a host context. Requests
    /// are consumed at client post-update and bound to their original phase/key.
    pub fn request_action(&self, primary: bool) {
        let Ok(mut s) = self.state.lock() else { return };
        if !Self::client_owned(&s, None) {
            return;
        }
        let action = if !primary {
            if s.phase == Phase::Ai {
                return;
            }
            SessionAction::ReturnAi
        } else {
            match s.phase {
                Phase::Ready => SessionAction::Start,
                Phase::Running => SessionAction::Pause,
                Phase::Paused => SessionAction::Resume,
                Phase::Ai => SessionAction::TakeControl,
                _ => return,
            }
        };
        // Return to AI wins over a primary-button request in the same update.
        if s.pending_action
            .is_some_and(|(_, _, a)| a == SessionAction::ReturnAi)
        {
            return;
        }
        if let Some(key) = s.key {
            s.pending_action = Some((key, s.phase, action));
        }
    }
    pub fn take_action(&self) -> Option<SessionAction> {
        let mut s = self.state.lock().ok()?;
        let (key, phase, action) = s.pending_action.take()?;
        (s.key == Some(key) && s.phase == phase && Self::client_owned(&s, None)).then_some(action)
    }
    pub fn apply_action(&self, action: SessionAction, log: &Logger) {
        let Ok(mut s) = self.state.lock() else { return };
        self.wake.notify_all();
        if !Self::client_owned(&s, None) {
            return;
        }
        match (action, s.phase) {
            (SessionAction::ReturnAi, Phase::Ready | Phase::Running | Phase::Paused) => {
                s.phase = Phase::Ai;
                crate::athlete_rules::clear();
                // Watching forfeits startup shopping even if the native build
                // plan only becomes available after a later takeover/base visit.
                s.startup_shop_pending = false;
                s.pending_action = None;
                s.running.get_or_insert_with(Instant::now);
                s.fields_seen = None;
                s.window = SpectatorWindow::default();
                log.write("SESSION AI control; same match/player retained; the game's speed buttons are followed; F11 reclaims control at 1x");
            }
            (SessionAction::Start, Phase::Ready)
            | (SessionAction::Resume, Phase::Paused)
            | (SessionAction::TakeControl, Phase::Ai) => {
                if action == SessionAction::TakeControl {
                    s.startup_shop_pending = false;
                    // Control runs at 1x with the frame lead again; ticks
                    // already queued play out at 1x while the worker waits.
                    let ai_lead = Self::effective_lead(&s);
                    let queue = s.produced.saturating_sub(s.consumed);
                    log.write(&format!(
                        "SPECTATOR take_control multiplier={} lead {ai_lead} -> {} queue={queue}",
                        s.spectator, s.lead
                    ));
                    s.drain = Some((ai_lead, 0));
                    s.spectator = 1.;
                    // The rate window now straddles a speed change.
                    s.rate_unsteady = true;
                    s.fields_seen = None;
                    s.window = SpectatorWindow::default();
                }
                s.phase = Phase::Running;
                s.running.get_or_insert_with(Instant::now);
                log.write(&format!("SESSION {action:?}; full-match pacing=1x"));
            }
            (SessionAction::Pause, Phase::Running) => {
                s.phase = Phase::Paused;
                s.pause_acknowledged = false;
                log.write(
                    "SESSION Pause; viewer held and worker waits at next publication boundary",
                );
            }
            _ => {}
        }
    }
    /// Called by the stable AI to identify a foreground run, never to wait.
    pub fn observe(&self, key: MatchKey, tick: usize, log: &Logger) {
        self.observe_start(
            key,
            tick,
            tick == 1 && crate::settings::option("start_mode") == 2.,
            tick == 1 && crate::settings::option("manual_shop") == 1.,
            log,
        );
    }
    fn observe_start(
        &self,
        key: MatchKey,
        tick: usize,
        spectate: bool,
        manual_shop: bool,
        log: &Logger,
    ) {
        if !self.enabled {
            return;
        }
        let Ok(mut s) = self.state.lock() else { return };
        if !s.installed || s.phase != Phase::Armed || !s.binding_window || s.retired.contains(&key)
        {
            return;
        }
        if tick != 1 || s.client == Some(crate::platform_input::thread_id()) {
            Self::release(
                &mut s,
                "First foreground callback was not worker tick 1",
                log,
            );
            return;
        }
        s.key = Some(key);
        s.worker = Some(crate::platform_input::thread_id());
        crate::worker_watch::bind(crate::platform_input::thread_id());
        s.phase = if spectate { Phase::Ai } else { Phase::Loading };
        s.startup_shop_pending = manual_shop && !spectate;
        if s.phase == Phase::Ai {
            s.running = Some(Instant::now());
            log.write("SESSION spectator start; no preparation hold; the game's speed buttons are followed; F11 takes control at 1x");
        }
        s.began = Instant::now();
        s.worker_bind_base = s.worker_calls;
        s.viewer_bind_base = s.viewer_calls;
        log.write(&format!(
            "NATIVE BIND key={key:?} worker_os={:?} SDK origin=ClientMatchView tick=1",
            s.worker
        ));
        // The switch is latched here, once per match.
        s.pacing_off = self
            .pacing_off_wanted
            .load(std::sync::atomic::Ordering::Relaxed);
        if s.pacing_off {
            s.lead = PACING_OFF_LEAD;
            s.peak_lead = s.peak_lead.max(PACING_OFF_LEAD);
            log.write(&format!(
                "TIMING pacing off for this match (perf_pacing_off): running viewer frames go to the game untouched; the worker stays at most {PACING_OFF_LEAD} ticks ahead (times the speed in AI control); start and pause holds unchanged"
            ));
        }
    }
    /// Entrance evidence is recorded BEFORE scope checks and memory reads.
    /// Returns (accepted by scope, capture a bounded entrance stack).
    pub fn hook_entry(&self, worker: bool, log: &Logger) -> (bool, bool) {
        let Ok(mut s) = self.state.lock() else {
            return (false, false);
        };
        let (total, since_bind) = if worker {
            s.worker_calls = s.worker_calls.saturating_add(1);
            (
                s.worker_calls,
                s.worker_calls.saturating_sub(s.worker_bind_base),
            )
        } else {
            s.viewer_calls = s.viewer_calls.saturating_add(1);
            (
                s.viewer_calls,
                s.viewer_calls.saturating_sub(s.viewer_bind_base),
            )
        };
        let expected = if worker { s.worker } else { s.client };
        let current = crate::platform_input::thread_id();
        let scope = if !s.installed {
            "not-installed"
        } else if s.key.is_none() {
            "no-foreground-bind"
        } else if s.phase == Phase::Released {
            "released"
        } else if expected != Some(current) {
            "thread-mismatch"
        } else {
            "accepted"
        };
        let sample = |n: usize| n <= 3 || n.is_power_of_two() && n <= 256;
        if sample(total) || s.key.is_some() && sample(since_bind) {
            log.write(&format!("NATIVE HOOK_ENTRY kind={} calls={total} since_bind={since_bind} scope={scope} os_thread={current} expected={expected:?} phase={:?} coordinator={:p}",
                if worker { "worker" } else { "viewer" }, s.phase, self));
        }
        (
            scope == "accepted",
            total == 1 || s.key.is_some() && since_bind == 1,
        )
    }
    /// Called after a successful frame send in the runtime-identified worker.
    /// The current tick has returned and all three output locks are released.
    pub fn after_publication(&self, sender: usize, log: &Logger) {
        crate::worker_watch::published();
        let _outside = crate::worker_watch::Outside;
        let generation = {
            let Ok(mut s) = self.state.lock() else { return };
            if !s.installed
                || s.worker != Some(crate::platform_input::thread_id())
                || matches!(s.phase, Phase::Released | Phase::Armed)
            {
                return;
            }
            if s.sender.is_some_and(|old| old != sender) {
                Self::release(&mut s, "Worker sender changed", log);
                return;
            }
            s.sender = Some(sender);
            s.produced += 1;
            s.progress = Some(Instant::now());
            s.stack_logged = None;
            if let Some(since) = s.stalled.take() {
                log.write(&format!(
                    "WORKER RESUMED after {} ms; produced={}",
                    since.elapsed().as_millis(),
                    s.produced
                ));
            }
            let published = s.produced;
            for trace in s
                .traces
                .iter_mut()
                .filter(|t| !t.published && t.frame <= published)
            {
                trace.published = true;
                log.write(&format!(
                    "INPUT TRACE published id={} kind={} frame={} capture_age_us={}",
                    trace.stamp.id,
                    trace.stamp.label,
                    trace.frame,
                    trace.stamp.at.elapsed().as_micros()
                ));
            }
            if !s.boundary_seen {
                s.boundary_seen = true;
                log.write(if s.phase == Phase::Ai {
                    "NATIVE PUBLISHED first initialization frame; spectator playback follows the game's speed field"
                } else {
                    "NATIVE PUBLISHED first initialization frame; holding before next run_tick_ext"
                });
            }
            s.generation
        };
        loop {
            let keys = crate::platform_input::poll();
            let Ok(mut s) = self.state.lock() else { return };
            // Check generation under the same lock used by the wait. A wake
            // from an old session must never mutate a newly armed match.
            if s.generation != generation
                || s.worker != Some(crate::platform_input::thread_id())
                || s.sender != Some(sender)
            {
                return;
            }
            if keys.release && s.phase == Phase::Loading {
                Self::release(&mut s, "F12 at worker boundary", log);
            }
            Self::check_limits(&mut s, log);
            let wait = match s.phase {
                Phase::Released | Phase::Armed => false,
                Phase::Loading | Phase::Ready | Phase::Paused => true,
                Phase::Running | Phase::Ai => !Self::may_produce(&mut s),
            };
            if !wait {
                return;
            }
            // The viewer/phase transitions signal immediately. The timeout
            // keeps emergency keys and heartbeat recovery working if the
            // client freezes; it is not the normal running wake-up policy.
            let since = Instant::now();
            let waited = self.wake.wait_timeout(s, Duration::from_millis(25));
            crate::perf::waited(crate::perf::Wait::Pacing, since);
            let Ok((mut s, _)) = waited else { return };
            if s.phase == Phase::Ai {
                s.window.wait += since.elapsed();
            }
        }
    }
    /// Running or AI phase: the worker may simulate another tick while the
    /// queue is under the effective lead.
    fn may_produce(s: &mut State) -> bool {
        let lead = Self::effective_lead(s);
        let may = s.produced.saturating_sub(s.consumed) < lead;
        if may {
            // The next tick may fill the queue up to this lead.
            s.peak_lead = s.peak_lead.max(lead);
        }
        may
    }
    fn check_limits(s: &mut State, log: &Logger) {
        match s.phase {
            Phase::Loading if s.began.elapsed() >= Duration::from_secs(15) => {
                Self::release(s, "Startup interception not confirmed within 15s", log)
            }
            Phase::Ready | Phase::Running | Phase::Paused | Phase::Ai
                if s.heartbeat
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) =>
            {
                Self::release(s, "Client heartbeat missing for 2s", log)
            }
            _ => {}
        }
    }
    pub fn before_view(&self, view: usize, played: usize, queued: usize, log: &Logger) -> ViewMode {
        let Ok(mut s) = self.state.lock() else {
            return ViewMode::Native;
        };
        self.wake.notify_all();
        Self::check_limits(&mut s, log);
        if !s.installed
            || s.key.is_none()
            || s.phase == Phase::Released
            || s.client != Some(crate::platform_input::thread_id())
        {
            return ViewMode::Native;
        }
        if s.view.is_some_and(|old| old != view) {
            Self::release(&mut s, "Viewer changed", log);
            return ViewMode::Native;
        }
        s.view = Some(view);
        if !s.first_view_seen {
            s.first_view_seen = true;
            log.write(&format!(
                "NATIVE VIEW first played_tick={played} queued={queued} boundary_seen={}",
                s.boundary_seen
            ));
        }
        if matches!(s.phase, Phase::Running | Phase::Ai) {
            ViewMode::Running
        } else if !s.bootstrap_applied && queued > 0 {
            ViewMode::Bootstrap
        } else {
            ViewMode::Paused
        }
    }
    /// Viewer, each running frame at `tps` ticks a second: keeps the
    /// worker's lead matched to the frame rate. Returns the lead the frame
    /// time is capped by: the frame lead, times the speed multiplier
    /// (rounded up) in the AI phase.
    pub fn frame_time(&self, tps: usize, log: &Logger) -> usize {
        self.frame_at(Instant::now(), tps, log)
    }
    /// Frames are timed here, on the wall clock: the game's own frame time
    /// is not known to be unscaled and uncapped.
    fn frame_at(&self, now: Instant, tps: usize, log: &Logger) -> usize {
        let Ok(mut s) = self.state.lock() else {
            return 1;
        };
        let frame = s.frame_at.replace(now).map(|t| now.duration_since(t));
        // The first frame, and the first after a pause or a held window,
        // say nothing about the frame rate.
        let Some(frame) = frame.filter(|d| !d.is_zero() && *d < FRAME_GAP) else {
            s.rate = Some((now, s.consumed));
            s.rate_unsteady = false;
            s.owed = 0.;
            return Self::effective_lead(&s);
        };
        // One long frame (a hitch) moves the average by less than the 5%
        // that raises the lead; a lasting change still gets there.
        let ticks = (frame.as_secs_f32() * tps as f32).min(s.frame_ticks + FRAME_STEP);
        s.frame_ticks += (ticks - s.frame_ticks) * FRAME_WEIGHT;
        // With `perf_pacing_off` the frame time is only measured for the
        // PACING line; the lead stays fixed.
        let lead = if s.pacing_off {
            s.lead
        } else {
            lead_for(s.lead, s.frame_ticks)
        };
        let frame_ms = s.frame_ticks * 1000. / tps as f32;
        if lead != s.lead {
            s.lead_changes += 1;
            if s.lead_changes <= REPORTS {
                log.write(&format!(
                    "TIMING frame lead {} -> {lead}; average client frame {frame_ms:.1} ms ({:.2} ticks); change {} of this match{}",
                    s.lead,
                    s.frame_ticks,
                    s.lead_changes,
                    if s.lead_changes == REPORTS { "; later changes are not logged" } else { "" }
                ));
            }
            if s.lead_changes <= REPORTS {
                s.lead_trace = Some(LeadTrace {
                    change: (s.lead, lead),
                    played: Vec::with_capacity(TRACE_FRAMES),
                    owed_peak: s.owed,
                    dropped_from: s.dropped,
                });
            }
            s.lead = lead;
            self.wake.notify_all();
        }
        // Playback rate over each RATE_WINDOW of uninterrupted running.
        let consumed = s.consumed;
        let (since, from) = *s.rate.get_or_insert((now, consumed));
        let window = now.duration_since(since);
        if window >= RATE_WINDOW {
            let rate = s.consumed.saturating_sub(from) as f32 / window.as_secs_f32();
            // In the AI phase the game's speed button sets the expected rate,
            // so 0.5x is not reported as slow playback. A window in which the
            // speed changed or the game paused has no single expected rate:
            // it is logged but not judged (1.5.1-dev2).
            let target = tps as f32 * s.spectator;
            let unsteady = std::mem::take(&mut s.rate_unsteady);
            let line = format!(
                "playback {rate:.1} ticks/s of {target:.0} over {:.0} s; lead={lead} average client frame {frame_ms:.1} ms owed={:.2} ticks changes={} dropped={:.1} ticks this match{}{}",
                window.as_secs_f32(),
                s.owed,
                s.lead_changes,
                s.dropped,
                if s.pacing_off { "; pacing off (perf_pacing_off), the game's own frame clock" } else { "" },
                if unsteady { "; speed changed or paused in this window, not judged" } else { "" }
            );
            if !unsteady && rate < target * 0.95 && s.slow_reports < REPORTS {
                s.slow_reports += 1;
                log.write(&format!("TIMING slow {line}"));
            } else {
                log.write(&format!("PACING {line}"));
            }
            s.rate = Some((now, s.consumed));
        }
        Self::effective_lead(&s)
    }
    /// Viewer, before a running frame plays: the game's frame clock (in
    /// ticks) with whole owed ticks held back and paid back gently.
    pub fn smooth_clock(&self, clock: f32) -> f32 {
        let Ok(mut s) = self.state.lock() else {
            return clock;
        };
        let (clock, owed, dropped) = smooth(clock, s.owed);
        s.owed = owed;
        s.dropped += dropped;
        if let Some(trace) = s.lead_trace.as_mut() {
            trace.owed_peak = trace.owed_peak.max(owed);
        }
        clock
    }
    pub fn after_view(
        &self,
        mode: ViewMode,
        before: usize,
        after: usize,
        played: usize,
        log: &Logger,
    ) {
        if mode == ViewMode::Native {
            return;
        }
        let Ok(mut s) = self.state.lock() else { return };
        self.wake.notify_all();
        Self::watch_worker(&mut s, log);
        let previous_played = s.played_tick;
        s.played_tick = played;
        let used = before.saturating_sub(after);
        let queue = s.produced.saturating_sub(s.consumed);
        s.consumed += used;
        if mode == ViewMode::Running {
            Self::trace_lead(&mut s, used, log);
            if s.phase == Phase::Ai {
                Self::spectator_window(&mut s, used, queue, log);
            }
        }
        let consumed = s.consumed;
        while s
            .traces
            .front()
            .is_some_and(|t| t.published && t.frame <= consumed)
        {
            let trace = s.traces.pop_front().unwrap();
            crate::perf::playback_latency(trace.stamp.at);
            // From the press when its window message gave the moment.
            crate::input_delay::record(trace.stamp.start().elapsed());
            log.write(&format!("INPUT TRACE played id={} kind={} frame={} played_tick={played} capture_to_playback_us={} {}; frame playback, not measured movement/projectile onset", trace.stamp.id, trace.stamp.label, trace.frame, trace.stamp.at.elapsed().as_micros(), trace.breakdown(Instant::now())));
        }
        if mode == ViewMode::Running
            && before == 0
            && s.running
                .is_some_and(|t| t.elapsed() > Duration::from_millis(250))
        {
            // Bounded samples include empty queues: do not claim every empty
            // queue is a hitch without observing the host's rendered motion.
            if s.viewer_calls.is_multiple_of(60) {
                log.write(&format!(
                    "PACING empty_queue played_tick={played} produced={} consumed={} mode={mode:?}",
                    s.produced, s.consumed
                ));
            }
        }
        // Spectator start consumes its initial frame in Running mode. Record
        // it so a later F11 takeover/pause never bootstraps a second frame.
        if mode == ViewMode::Running && used > 0 {
            s.bootstrap_applied = true;
        }
        if mode == ViewMode::Bootstrap && used > 0 {
            s.bootstrap_applied = true;
            log.write(&format!("NATIVE INITIAL_FRAME applied={used} played_tick={played} queue_remaining={after}; zero-gameplay advance is NOT assumed"));
        }
        if mode == ViewMode::Paused {
            if used != 0 || s.bootstrap_applied && played != previous_played {
                Self::release(&mut s, "Playback advanced while held", log);
            } else if s.bootstrap_applied && !s.pause_acknowledged {
                s.pause_acknowledged = true;
                log.write(&format!(
                    "NATIVE PAUSE_ACK played_tick={played}; held update consumed zero frames"
                ));
            }
        }
        if used > Self::frame_limit(&s) || s.consumed > s.produced + 1 {
            Self::release(&mut s, "Unexpected publication/playback frame counts", log);
            return;
        }
        // The queue left now (plus a tick the worker may be sending) bounds
        // what later frames can play; once it is under the current lead, the
        // lead alone bounds it again.
        let lead = Self::effective_lead(&s);
        let queue = s.produced.saturating_sub(s.consumed);
        s.peak_lead = lead.max(queue + 1);
        if let Some((from, frames)) = s.drain {
            let frames = frames + 1;
            s.drain = Some((from, frames));
            if queue <= lead {
                s.drain = None;
                log.write(&format!(
                    "SPECTATOR drained lead {from} -> {lead} queue={queue} after {frames} frames"
                ));
            }
        }
    }
    /// After a lead change: one running frame played `used` ticks.
    fn trace_lead(s: &mut State, used: usize, log: &Logger) {
        let dropped = s.dropped;
        let Some(trace) = s.lead_trace.as_mut() else {
            return;
        };
        trace.played.push(used);
        if trace.played.len() < TRACE_FRAMES {
            return;
        }
        let played: String = trace
            .played
            .iter()
            .map(|n| (*n).min(9).to_string())
            .collect();
        log.write(&format!(
            "TIMING after lead {} -> {}: ticks per frame {played}; owed up to {:.2} ticks; dropped {:.2} ticks",
            trace.change.0,
            trace.change.1,
            trace.owed_peak,
            dropped - trace.dropped_from
        ));
        s.lead_trace = None;
    }
    /// Viewer, each frame: a running match whose worker has published
    /// nothing for crate::worker_watch::STALL is reported once (not while
    /// paused, and not while the worker legitimately waits for playback).
    fn watch_worker(s: &mut State, log: &Logger) {
        let now = Instant::now();
        if !matches!(s.phase, Phase::Running | Phase::Ai) || s.produced > s.consumed {
            s.progress = Some(now);
            // A reported stall stays reported (and its stack logged) while
            // the player pauses or hands back a match that is still frozen.
            if s.stalled.is_none() {
                return;
            }
        }
        let since = *s.progress.get_or_insert(now);
        if s.stalled.is_none() && now.duration_since(since) >= crate::worker_watch::STALL {
            s.stalled = Some(since);
            // A finished match ends its worker; the result screen can take
            // longer than the stall time to appear. That is not a stall.
            if s.worker
                .is_some_and(|worker| !crate::native_adapter::thread_alive(worker))
            {
                s.stack_logged = Some((now, 3));
                log.write(&format!(
                    "WORKER ENDED the match worker thread has exited (normal when a match finishes); played_tick={} produced={} consumed={} phase={:?}",
                    s.played_tick, s.produced, s.consumed, s.phase
                ));
                return;
            }
            let (step, player) = crate::worker_watch::last();
            let (begun, last_player) = crate::worker_watch::progress();
            log.write(&format!(
                "WORKER STALL no frame for {} ms; played_tick={} produced={} consumed={} phase={:?} last_step={step:?} player={player:?} players_begun={begun} last_player={last_player:?}",
                now.duration_since(since).as_millis(),
                s.played_tick,
                s.produced,
                s.consumed,
                s.phase
            ));
        }
        // The worker's call stack, three times two seconds apart: the same
        // stack each time is a wait, a changing one is a loop.
        let due = match s.stack_logged {
            None => true,
            Some((at, count)) => count < 3 && now.duration_since(at) >= Duration::from_secs(2),
        };
        if let (Some(_), true, Some(worker)) = (s.stalled, due, s.worker) {
            let count = s.stack_logged.map_or(1, |(_, count)| count + 1);
            s.stack_logged = Some((now, count));
            log.write(&match crate::native_adapter::thread_stack(worker) {
                Ok(frames) => format!(
                    "WORKER STALL stack {count}/3 step={:?} frames={frames:?}",
                    crate::worker_watch::last().0
                ),
                Err(why) => format!("WORKER STALL stack {count}/3 unavailable: {why}"),
            });
        }
    }
    pub fn trace_dispatch(
        &self,
        key: MatchKey,
        stamp: crate::input_trace::Stamp,
        input: &mod_api_stable::InputV1,
        log: &Logger,
    ) {
        let Ok(mut s) = self.state.lock() else { return };
        if s.key != Some(key)
            || s.worker != Some(crate::platform_input::thread_id())
            || s.phase != Phase::Running
            || (s.trace_count >= 300
                && !crate::perf::capture_enabled()
                && !crate::input_delay::shown())
        {
            return;
        }
        s.trace_count = s.trace_count.saturating_add(1);
        // A stalled viewer cannot grow the diagnostics queue without limit.
        if s.traces.len() >= 64 {
            s.traces.pop_front();
        }
        let frame = s.produced + 1;
        let ahead = s.produced.saturating_sub(s.consumed);
        s.traces.push_back(crate::input_trace::FrameTrace {
            stamp,
            frame,
            published: false,
            dispatched: Instant::now(),
            ahead,
        });
        log.write(&format!(
            "INPUT TRACE dispatched id={} kind={} frame={frame} capture_age_us={} input={input:?}",
            stamp.id,
            stamp.label,
            stamp.at.elapsed().as_micros()
        ));
    }
    pub fn permit_native_trace(&self) -> bool {
        let Ok(mut s) = self.state.lock() else {
            return false;
        };
        if s.phase != Phase::Running
            || s.worker != Some(crate::platform_input::thread_id())
            || s.native_trace_count >= 600
        {
            return false;
        }
        s.native_trace_count += 1;
        true
    }
    pub fn allows_input(&self, key: MatchKey) -> bool {
        // Direction freshness is enforced by Movement with a hold command,
        // not by relinquishing input ownership. The publication/client guard
        // still explicitly releases after a two-second heartbeat loss.
        self.state.lock().is_ok_and(|s| {
            matches!(s.phase, Phase::Running | Phase::Paused)
                && s.key == Some(key)
                && s.worker == Some(crate::platform_input::thread_id())
                && s.battlefield
                && s.selected
        })
    }
    /// Read-only HUD/result observation continues on the original worker after
    /// Return to AI, but stops at battlefield exit and excludes later re-sims.
    pub fn accepts_sample(&self, key: MatchKey) -> bool {
        self.state.lock().is_ok_and(|s| {
            s.key == Some(key)
                && s.battlefield
                && s.worker == Some(crate::platform_input::thread_id())
        })
    }
    pub fn client_early_input(&self) -> bool {
        self.state.lock().is_ok_and(|s| {
            s.phase == Phase::Running && s.pending_action.is_none() && Self::client_owned(&s, None)
        })
    }
    pub fn client_running(&self) -> bool {
        self.state.lock().is_ok_and(|s| {
            s.phase == Phase::Running
                && s.battlefield
                && s.selected
                && s.client == Some(crate::platform_input::thread_id())
        })
    }
    /// Bound client only; never intercept another viewer or a released session.
    pub fn client_controls(&self, view: Option<usize>) -> bool {
        self.state
            .lock()
            .is_ok_and(|s| s.phase != Phase::Ai && Self::client_owned(&s, view))
    }
    /// AI handoff retains pacing and the same viewer, but releases manual input.
    pub fn client_session(&self, view: Option<usize>) -> bool {
        self.state
            .lock()
            .is_ok_and(|s| Self::client_owned(&s, view))
    }
    fn client_owned(s: &State, view: Option<usize>) -> bool {
        matches!(
            s.phase,
            Phase::Ready | Phase::Running | Phase::Paused | Phase::Ai
        ) && s.battlefield
            && s.selected
            && s.client == Some(crate::platform_input::thread_id())
            && view.is_none_or(|view| s.view == Some(view))
            && s.heartbeat
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    }
    pub fn describe(&self) -> String {
        let Ok(s) = self.state.lock() else {
            return "Native coordinator unavailable".into();
        };
        if !self.enabled {
            return "LT: observation only; native adapter disabled".into();
        }
        match s.phase {
            Phase::Armed => format!(
                "LT {}: native adapter armed; choose your lane before match",
                env!("CARGO_PKG_VERSION")
            ),
            Phase::Loading if !s.boundary_seen => format!(
                "Waiting for live worker hook | worker calls={} viewer calls={} | F12 cancels",
                s.worker_calls, s.viewer_calls
            ),
            Phase::Loading if !s.pause_acknowledged => format!(
                "Worker held; awaiting playback stop confirmation | published={} applied={}",
                s.produced, s.consumed
            ),
            Phase::Loading => {
                "Playback hold acknowledged; waiting for battlefield and your champion".into()
            }
            Phase::Ready => format!(
                "Ready: click Start control | native tick={} | F12 emergency release",
                s.played_tick
            ),
            Phase::Running => format!(
                "Control running {:.1}s | generated={} shown={} | Pause / Return to AI",
                s.running.map_or(0., |t| t.elapsed().as_secs_f32()),
                s.produced,
                s.consumed
            ),
            Phase::Paused => {
                "Control paused | Camera and Tab available | Resume / Return to AI".into()
            }
            Phase::Ai => "AI control | F11 or Take control returns to your champion".into(),
            Phase::Released => format!("Control inactive: {}", s.reason),
        }
    }
}

#[cfg(test)]
mod pacing_off_tests;
#[cfg(test)]
mod tests;
