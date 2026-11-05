//! Diagnostic timestamps only; never influence simulation input or pacing.
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub id: u64,
    /// When the order was queued.
    pub at: Instant,
    pub label: &'static str,
    /// When the button went down, from its window message (1.7.2-dev4,
    /// `mouse_presses`); None for keys and for a press the poll saw first.
    pub pressed: Option<Instant>,
    /// When the message hook handled the press's message: the message
    /// time above is the tick count (steps of about 16 ms), this is precise.
    pub handled: Option<Instant>,
    /// When the mod's update took the press.
    pub seen: Option<Instant>,
}
impl Stamp {
    pub fn new(label: &'static str) -> Self {
        Self::pressed(label, None, None)
    }
    /// A click's stamp: the press moment and the update that took it.
    pub fn pressed(label: &'static str, pressed: Option<Instant>, seen: Option<Instant>) -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        Self {
            id: SERIAL.fetch_add(1, Ordering::Relaxed),
            at: Instant::now(),
            label,
            pressed,
            handled: None,
            seen,
        }
    }
    /// A click's stamp from the update's mouse presses (`mouse_presses`).
    pub fn press(label: &'static str, presses: &crate::platform_input::Presses) -> Self {
        Self {
            handled: presses.handled,
            ..Self::pressed(label, presses.pressed, presses.seen)
        }
    }
    /// Where the measured delay starts: the press when known, else the
    /// moment the order was queued.
    pub fn start(&self) -> Instant {
        self.pressed.unwrap_or(self.at)
    }
}
#[derive(Clone, Copy)]
pub struct FrameTrace {
    pub stamp: Stamp,
    pub frame: usize,
    pub published: bool,
    /// When the simulation tick took the order (the worker's think).
    pub dispatched: Instant,
    /// Frames already queued for the viewer ahead of this one then: the
    /// frame lead's share of the wait.
    pub ahead: usize,
}
impl FrameTrace {
    /// The Verbose breakdown when the frame carrying the order is played
    /// at `shown`: press -> update -> queued -> tick -> shown, in ms.
    pub fn breakdown(&self, shown: Instant) -> String {
        let ms = |from: Option<Instant>, to: Option<Instant>| match (from, to) {
            (Some(from), Some(to)) => {
                format!(
                    "{:.1}",
                    to.saturating_duration_since(from).as_secs_f64() * 1000.
                )
            }
            _ => "?".to_owned(),
        };
        let s = &self.stamp;
        format!(
            "press_to_handled_ms={} handled_to_update_ms={} press_to_update_ms={} update_to_queued_ms={} queued_to_tick_ms={} tick_to_shown_ms={} frames_ahead_at_tick={} press_to_shown_ms={}",
            ms(s.pressed, s.handled),
            ms(s.handled, s.seen),
            ms(s.pressed, s.seen),
            ms(s.seen, Some(s.at)),
            ms(Some(s.at), Some(self.dispatched)),
            ms(Some(self.dispatched), Some(shown)),
            self.ahead,
            ms(Some(s.start()), Some(shown)),
        )
    }
}
/// `d` before `now`, or `now` when the clock cannot go back that far.
pub fn before(now: Instant, d: Duration) -> Instant {
    now.checked_sub(d).unwrap_or(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_breakdown_names_every_step_and_marks_unknown_ones() {
        let shown = Instant::now() + Duration::from_millis(100);
        let mut stamp = Stamp::new("right-click");
        let trace = |stamp| FrameTrace {
            stamp,
            frame: 3,
            published: true,
            dispatched: shown - Duration::from_millis(40),
            ahead: 2,
        };
        let line = trace(stamp).breakdown(shown);
        assert!(
            line.starts_with("press_to_handled_ms=? handled_to_update_ms=? press_to_update_ms=? ")
        );
        assert!(line.contains("tick_to_shown_ms=40.0 frames_ahead_at_tick=2"));
        stamp.pressed = Some(stamp.at - Duration::from_millis(12));
        stamp.seen = Some(stamp.at - Duration::from_millis(2));
        stamp.handled = Some(stamp.at - Duration::from_millis(5));
        let line = trace(stamp).breakdown(shown);
        assert!(line.starts_with("press_to_handled_ms=7.0 handled_to_update_ms=3.0 press_to_update_ms=10.0 update_to_queued_ms=2.0 "));
        assert_eq!(stamp.start(), stamp.pressed.unwrap());
    }
}
