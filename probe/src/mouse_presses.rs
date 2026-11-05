//! Mouse button presses from the window messages (1.7.2-dev4).
//!
//! The mod reads buttons once per frame (`platform_input::poll`, a held or
//! not held state), so a click counts from the update after it, and a
//! press released before that update was never seen (guess, not measured:
//! the author's logs show 30-170 ms frames during hitches). The client
//! thread's message hook (`wheel`) hands each button-down message here,
//! with the moment the button went down and where. Each update takes them
//! (`take`): a press is a click on that very update whether or not the
//! poll shows the button down, and its moment goes into the order's
//! `input_trace::Stamp`, so the "Show input delay" number and the
//! `INPUT TRACE played` breakdown count from the press.
//!
//! Every press is one click: a press the poll already showed as a new
//! press (its message was handled after that poll) is matched with it and
//! not clicked twice. Several presses of one button in one update are one
//! click, at the last press.
use crate::platform_input::{Keys, Presses};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The mouse buttons, by Windows virtual key: left, right, middle, X1, X2.
const BUTTONS: [u8; 5] = [1, 2, 4, 5, 6];
/// A press the poll saw waits this long for its message to match it.
const MATCH_WINDOW: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default)]
struct Button {
    /// Down at the last poll.
    previous: bool,
    /// Messages since the last update.
    pending: u32,
    /// The last of them: when, and where (native UI pixels).
    last: Option<Press>,
    /// New presses the poll saw before their message, and when.
    owed: u32,
    owed_at: Option<Instant>,
}
/// A press: when the button went down, and where (native UI pixels).
type Press = (Instant, Option<(f32, f32)>);
/// One update's presses, by button (`BUTTONS` order).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Taken {
    /// A press only the messages showed: a click the poll did not see.
    pub missed: [bool; 5],
    /// The press moment and point of a button pressed in this update (by
    /// message, or by poll with its message already handled).
    pub press: [Option<Press>; 5],
    /// When the hook handled the latest message of this update (precise;
    /// the message time is the tick count, in steps of about 16 ms).
    pub handled: Option<Instant>,
}
#[derive(Default)]
pub struct Tracker {
    buttons: [Button; 5],
    handled: Option<Instant>,
}
impl Tracker {
    /// The message hook: button `vk` went down at `when`, at `point`.
    pub fn press(&mut self, vk: u8, when: Instant, point: Option<(f32, f32)>) {
        if let Some(i) = BUTTONS.iter().position(|b| *b == vk) {
            let b = &mut self.buttons[i];
            b.pending = b.pending.saturating_add(1);
            b.last = Some((when, point));
            self.handled = Some(Instant::now());
        }
    }
    /// Once per update, with this update's polled keys.
    pub fn take(&mut self, raw: &[bool; 256], now: Instant) -> Taken {
        let mut taken = Taken::default();
        for (i, b) in self.buttons.iter_mut().enumerate() {
            let down = raw[BUTTONS[i] as usize];
            let edge = down && !b.previous;
            b.previous = down;
            if b.owed_at
                .is_some_and(|at| now.saturating_duration_since(at) > MATCH_WINDOW)
            {
                b.owed = 0;
            }
            if edge {
                b.owed += 1;
                b.owed_at = Some(now);
            }
            let matched = b.pending.min(b.owed);
            b.owed -= matched;
            taken.missed[i] = b.pending > matched;
            // A message matching a poll edge of an earlier update came late:
            // that click was already given.
            if edge || taken.missed[i] {
                taken.press[i] = b.last.filter(|_| b.pending > 0);
            }
            b.pending = 0;
            b.last = None;
        }
        let handled = self.handled.take();
        if taken.press.iter().any(Option::is_some) {
            taken.handled = handled;
        }
        taken
    }
}

/// What this update's presses mean for the battlefield orders: a move
/// (or attack-move click) press, a left press, the attack-move chord, the
/// press point and moment. `pressed(command, raw)` is the settings'
/// binding test (`Values::pressed`).
pub fn commands(
    taken: &Taken,
    raw: &[bool; 256],
    pressed: impl Fn(&str, &[bool; 256]) -> bool,
    seen: Instant,
) -> Presses {
    let mut out = Presses {
        seen: Some(seen),
        handled: taken.handled,
        ..Presses::default()
    };
    for (i, vk) in BUTTONS.iter().enumerate() {
        // This button alone makes the command: with it down, and not
        // already without it (a key held for the same command).
        let mut with = *raw;
        with[*vk as usize] = true;
        let mut without = *raw;
        without[*vk as usize] = false;
        let makes = |command: &str| pressed(command, &with) && !pressed(command, &without);
        let right = makes("move") || makes("attack_click");
        let left = *vk == 1;
        if !right && !left {
            continue;
        }
        if taken.missed[i] {
            out.right |= right;
            out.left |= left;
            out.attack_click |= makes("attack_click");
        }
        if let Some((when, point)) = taken.press[i] {
            out.pressed = Some(out.pressed.map_or(when, |p: Instant| p.max(when)));
            out.at = point.or(out.at);
        }
    }
    out
}

static TRACKER: Mutex<Option<Tracker>> = Mutex::new(None);

/// The client's update, once per frame before the battlefield input: the
/// presses since the last call, in `keys.presses`.
pub fn take(keys: &mut Keys) {
    let now = Instant::now();
    let Ok(mut tracker) = TRACKER.lock() else {
        return;
    };
    let taken = tracker
        .get_or_insert_with(Tracker::default)
        .take(&keys.raw.0, now);
    drop(tracker);
    let settings = crate::settings::current_shared();
    keys.presses = commands(&taken, &keys.raw.0, |c, raw| settings.pressed(c, raw), now);
}

/// The message hook, for every message removed from the client thread's
/// queue: a button-down (or double-click) message is a press.
#[cfg(windows)]
pub unsafe fn observe(
    window: *mut std::ffi::c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
) {
    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetClientRect(window: *mut std::ffi::c_void, rect: *mut Rect) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }
    let vk = match message {
        0x201 | 0x203 => 1,
        0x204 | 0x206 => 2,
        0x207 | 0x209 => 4,
        0x20b | 0x20d => match (wparam >> 16) & 0xffff {
            1 => 5,
            2 => 6,
            _ => return,
        },
        _ => return,
    };
    // The message's time is the tick count when the button went down.
    let age = Duration::from_millis(u64::from(GetTickCount().wrapping_sub(time)));
    let when = crate::input_trace::before(Instant::now(), age.min(Duration::from_secs(5)));
    // Client pixels, mapped to the native 1920 x 1080 UI like `poll`.
    let mut rect = Rect::default();
    let point =
        (GetClientRect(window, &mut rect) != 0 && rect.right > rect.left && rect.bottom > rect.top)
            .then(|| {
                let x = (lparam & 0xffff) as u16 as i16 as f32;
                let y = ((lparam >> 16) & 0xffff) as u16 as i16 as f32;
                (
                    x * 1920.0 / (rect.right - rect.left) as f32,
                    y * 1080.0 / (rect.bottom - rect.top) as f32,
                )
            });
    if let Ok(mut tracker) = TRACKER.lock() {
        tracker
            .get_or_insert_with(Tracker::default)
            .press(vk, when, point);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn raw(down: &[u8]) -> [bool; 256] {
        let mut raw = [false; 256];
        for vk in down {
            raw[*vk as usize] = true;
        }
        raw
    }
    #[test]
    fn a_press_released_between_two_polls_is_still_a_click() {
        let mut t = Tracker::default();
        let start = Instant::now();
        t.take(&raw(&[]), start);
        t.press(2, start, Some((100., 200.)));
        let taken = t.take(&raw(&[]), start + Duration::from_millis(150));
        assert!(taken.missed[1]);
        assert_eq!(taken.press[1], Some((start, Some((100., 200.)))));
        // Nothing left over for the next update.
        assert_eq!(
            t.take(&raw(&[]), start + Duration::from_millis(160)),
            Taken::default()
        );
    }
    #[test]
    fn a_press_seen_by_both_the_poll_and_its_message_is_one_click() {
        let mut t = Tracker::default();
        let start = Instant::now();
        // Message handled before the poll: matched in the same update.
        t.press(2, start, None);
        let taken = t.take(&raw(&[2]), start);
        assert!(!taken.missed[1]);
        assert_eq!(taken.press[1], Some((start, None)));
        // Held: no click.
        assert_eq!(t.take(&raw(&[2]), start), Taken::default());
        // The poll first, its message one update later: matched, no click.
        t.take(&raw(&[]), start);
        assert_eq!(t.take(&raw(&[2]), start).missed, [false; 5]);
        t.press(2, start, None);
        assert_eq!(t.take(&raw(&[2]), start), Taken::default());
    }
    #[test]
    fn a_release_and_press_while_held_between_polls_is_a_click() {
        let mut t = Tracker::default();
        let start = Instant::now();
        t.press(1, start, None);
        t.take(&raw(&[1]), start);
        t.press(1, start, None);
        assert!(t.take(&raw(&[1]), start).missed[0]);
    }
    #[test]
    fn a_poll_press_without_a_message_does_not_swallow_a_later_press() {
        let mut t = Tracker::default();
        let start = Instant::now();
        t.take(&raw(&[2]), start); // e.g. a press on the window's frame
        t.take(&raw(&[]), start);
        t.press(2, start, None);
        let later = start + MATCH_WINDOW + Duration::from_millis(1);
        assert!(t.take(&raw(&[]), later).missed[1]);
    }
    #[test]
    fn presses_become_the_commands_their_button_is_bound_to() {
        let start = Instant::now();
        let taken = Taken {
            missed: [true, true, true, false, false],
            press: [
                Some((start, Some((1., 2.)))),
                Some((start + Duration::from_millis(5), Some((3., 4.)))),
                None,
                None,
                None,
            ],
            handled: None,
        };
        // Move on the right button, attack-move click on Shift + right.
        let bound = |command: &str, raw: &[bool; 256]| match command {
            "move" => raw[2] && !raw[0x10],
            "attack_click" => raw[2] && raw[0x10],
            _ => false,
        };
        let p = commands(&taken, &raw(&[]), bound, start);
        assert!(p.right && p.left && !p.attack_click);
        assert_eq!(p.pressed, Some(start + Duration::from_millis(5)));
        let p = commands(&taken, &raw(&[0x10]), bound, start);
        assert!(p.right && p.attack_click);
        // A middle press (camera drag) is no order.
        let middle = Taken {
            missed: [false, false, true, false, false],
            press: [None, None, Some((start, Some((9., 9.)))), None, None],
            handled: None,
        };
        assert_eq!(
            commands(&middle, &raw(&[]), bound, start),
            Presses {
                seen: Some(start),
                ..Presses::default()
            }
        );
    }
}
