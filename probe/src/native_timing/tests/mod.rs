//! Tests for `native_timing.rs`, one file per topic; shared helpers here.
mod pacing;
mod session;
use super::*;
use crate::test_support::logger;
fn active() -> NativeTiming {
    let t = NativeTiming::new(true);
    let mut s = t.state.lock().unwrap();
    s.installed = true;
    s.phase = Phase::Loading;
    s.key = Some((1, 2, 3));
    s.client = Some(crate::platform_input::thread_id());
    drop(s);
    t
}

// 1.5.1-dev1: the AI phase follows the game's speed field.

/// A bound session in the AI phase, owned by this test thread as both
/// client and worker.
fn spectating() -> NativeTiming {
    let t = NativeTiming::running_test_worker((1, 2, 3));
    {
        let mut s = t.state.lock().unwrap();
        s.phase = Phase::Ai;
        s.client = Some(crate::platform_input::thread_id());
        s.view = Some(100);
        s.boundary_seen = true;
        s.bootstrap_applied = true;
    }
    t
}
/// The game's viewer as the stage-one design assumes it (guess): the
/// frame clock gains the capped frame time times the speed field, which
/// the override forces to 1 outside the AI phase, and one queued tick is
/// played per whole tick of clock. The worker fills the queue first.
struct Viewer {
    now: Instant,
    clock: f32,
    played: usize,
}
impl Viewer {
    fn new() -> Self {
        Self {
            now: Instant::now(),
            clock: 0.,
            played: 0,
        }
    }
    /// One frame of `us` microseconds; returns ticks played.
    fn frame(&mut self, t: &NativeTiming, us: u64, speed: f32, log: &Logger) -> usize {
        {
            let mut s = t.state.lock().unwrap();
            s.heartbeat = Some(Instant::now());
            while NativeTiming::may_produce(&mut s) {
                s.produced += 1;
            }
        }
        t.spectator_fields(0, 0, speed.to_bits(), 0, log);
        let speed = if t.playback_plan().force_speed {
            1.
        } else {
            speed
        };
        self.now += Duration::from_micros(us);
        let lead = t.frame_at(self.now, 60, log);
        self.clock = t.smooth_clock(self.clock);
        let dt = (us as f32 / 1e6).min(lead.max(2) as f32 / 60.);
        self.clock += dt * 60. * speed;
        let queued = {
            let s = t.state.lock().unwrap();
            s.produced - s.consumed
        };
        let n = (self.clock.floor() as usize).min(queued);
        self.clock -= n as f32;
        self.played += n;
        t.after_view(ViewMode::Running, queued, queued - n, self.played, log);
        n
    }
}
fn take_control(t: &NativeTiming, log: &Logger) {
    t.request_action(true);
    let action = t.take_action().unwrap();
    assert_eq!(action, SessionAction::TakeControl);
    t.apply_action(action, log);
}
/// Runs the viewer's frame timing at 60 fps for `secs` seconds while the
/// game plays `ticks_per_frame` ticks a frame, switching the speed field
/// to the `(frame, speed)` values on the way. Returns slow reports.
fn rate_windows(start: f32, ticks_per_frame: &[(usize, f32)], switches: &[(usize, f32)]) -> u32 {
    let log = logger("spectator-rate");
    let t = spectating();
    t.spectator_fields(0, 0, start.to_bits(), 0, &log);
    let mut now = Instant::now();
    let mut owed = 0f32;
    let mut per_frame = ticks_per_frame[0].1;
    for frame in 0..=1200 {
        if let Some(&(_, speed)) = switches.iter().find(|(f, _)| *f == frame) {
            t.spectator_fields(0, 0, speed.to_bits(), 0, &log);
        }
        if let Some(&(_, n)) = ticks_per_frame.iter().find(|(f, _)| *f == frame) {
            per_frame = n;
        }
        owed += per_frame;
        let whole = owed.floor();
        owed -= whole;
        {
            let mut s = t.state.lock().unwrap();
            s.consumed += whole as usize;
            s.produced = s.consumed;
        }
        t.frame_at(now, 60, &log);
        now += Duration::from_micros(16_667);
    }
    let reports = t.state.lock().unwrap().slow_reports;
    reports
}
