//! Watching the worker: the stall report, the dispatch trace and the one-line
//! description of the session state used in logs.
use super::*;
impl NativeTiming {
    /// Viewer, each frame: a running match whose worker has published
    /// nothing for crate::worker_watch::STALL is reported once (not while
    /// paused, and not while the worker legitimately waits for playback).
    pub(super) fn watch_worker(s: &mut State, log: &Logger) {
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
