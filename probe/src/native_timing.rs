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
    /// Viewer: whether a frame in `mode` goes to the game's update untouched
    /// (no frame-clock write, no dt trim, no playback-field override). Only
    /// running frames of a match bound with `perf_pacing_off` on; the
    /// start hold and pause still hold the viewer as always.
    pub fn untouched(&self, mode: ViewMode) -> bool {
        mode == ViewMode::Running && self.pacing_off()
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
}

#[cfg(test)]
mod pacing_off_tests;

mod pacing;
#[cfg(test)]
pub(crate) use pacing::playback_plan;
#[cfg(test)]
use pacing::{lead_for, smooth, spectator_lead, spectator_multiplier};

mod watch;

#[cfg(test)]
mod tests;
