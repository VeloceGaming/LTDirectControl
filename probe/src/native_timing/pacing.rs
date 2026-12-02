//! Frame pacing: how far the simulation may run ahead of the screen, the lead
//! while watching the AI at each speed, the owed playback time, and the
//! frame-time trace.
use super::*;
/// The game's viewer adds each frame's time to a clock and plays one queued
/// tick per tick of it; when the queue runs empty the rest stays in the
/// clock (read from the code), so time owed while the worker was one tick
/// ahead used to come back as two ticks in every frame once the lead rose.
/// Given the clock and the owed time (both in ticks) before a running frame:
/// whole ticks the last frame could not play move to `owed`, owed time
/// above [`MAX_OWED`] is dropped, and at most [`PAYBACK`] returns to the
/// clock. Returns (clock, owed, dropped).
pub(super) fn smooth(clock: f32, owed: f32) -> (f32, f32, f32) {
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
pub(super) fn lead_for(current: usize, ticks: f32) -> usize {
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
pub(super) fn spectator_lead(frame_lead: usize, multiplier: f32) -> usize {
    let times = spectator_multiplier(multiplier).ceil() as usize;
    (times * frame_lead.clamp(1, MAX_LEAD)).clamp(1, MAX_SPECTATOR_LEAD)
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

impl NativeTiming {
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
    /// Ticks the worker may run ahead now: the frame lead, times the game's
    /// speed multiplier (rounded up) in the AI phase.
    pub(super) fn effective_lead(s: &State) -> usize {
        if s.phase == Phase::Ai {
            spectator_lead(s.lead, s.spectator)
        } else {
            s.lead
        }
    }
    /// The most ticks one frame may play before the session is released:
    /// never fewer than before this build ([`MAX_LEAD`]), and never fewer
    /// than can be queued ([`State::peak_lead`]).
    pub(super) fn frame_limit(s: &State) -> usize {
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
    pub(super) fn spectator_window(s: &mut State, used: usize, queue: usize, log: &Logger) {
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
    /// Running or AI phase: the worker may simulate another tick while the
    /// queue is under the effective lead.
    pub(super) fn may_produce(s: &mut State) -> bool {
        let lead = Self::effective_lead(s);
        let may = s.produced.saturating_sub(s.consumed) < lead;
        if may {
            // The next tick may fill the queue up to this lead.
            s.peak_lead = s.peak_lead.max(lead);
        }
        may
    }
    pub(super) fn check_limits(s: &mut State, log: &Logger) {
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
    pub(super) fn frame_at(&self, now: Instant, tps: usize, log: &Logger) -> usize {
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
    pub(super) fn trace_lead(s: &mut State, used: usize, log: &Logger) {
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
}
