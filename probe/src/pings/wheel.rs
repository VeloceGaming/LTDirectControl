//! The ping key on the client thread (1.7.1-dev17; built like the emote
//! wheel since 1.7.1-dev1), the author's spec section 10.1, League's model:
//!
//! - **G enters ping mode; the mouse pings.** A tap arms it until the next
//!   left press or a cancel; holding the key keeps it for as long as the
//!   key is down. The key alone never opens the wheel and never fires. In
//!   ping mode the cursor is the ping ring (the on-target ring over a unit
//!   the click would ping) and a small pin with the glyph it would give
//!   follows it; the left button is reserved (`left_reserved`), never a
//!   selection or a move.
//! - **Left click** (press and release within [`DEAD`]): the target ping on
//!   "that", the unit under the press point, else Take here on the ground
//!   there (`intent::click`).
//! - **Left press and drag** past [`DEAD`]: the wheel at the press point
//!   (`gesture.rs`: eight slots by direction, League's layout since
//!   1.7.2-dev7; the two-level marking menu until dev6, superseded
//!   2026-11-05), about "here"; the left release fires the slot pointed at
//!   (`intent::wheel`). A release in the hub cancels.
//! - **Cancel:** right click, Esc, a command key, a press over the HUD, or
//!   [`ARMED_FOR`] after the key was released without a press. Every
//!   threshold is a drag distance; no hold time anywhere.
//! - **The key released after a ping** made while it was held ends ping
//!   mode at once (1.7.2-dev8). Superseded 2026-11-05: until dev7 the 3 s
//!   counted from that release too, so the ping cursor stayed after the
//!   ping (seen in game by the author on 0.7.1, 1.7.2-dev7).
//!
//! A ping goes to the worker (`ping_orders`, the fight call
//! `signal_call::request`, the team strategy `plan_call`); the pin shows
//! its order's glyph (`mark.rs`) and the answer stack the teammates'
//! answers (`stack.rs`). A repeat of the same ping while its pin lives
//! refreshes the pin and asks nothing new of those who answered. On my
//! way's hold ends when the player arrives or stops coming ([`COMING_EVERY`]).
//!
//! A target ping names only what the team sees (`pings::team_sees`): a
//! click on an enemy the team cannot see is a fog ping at that point.
//!
//! **V, the retreat ping** (1.7.1-dev19, spec section 12.4, League's
//! caution ping): enters ping mode exactly as G does, the one difference
//! being the left click, which fires Retreat at the click point (the
//! wheel's Retreat; a unit under the cursor only gives the point, no
//! "that" reading). Its preview shows the leave glyph. A drag in V's mode
//! opens the same wheel. The last key pressed sets the mode.
//!
//! Superseded 2026-11-04: dev15's tap-then-click and hold-for-the-wheel;
//! dev16's key-driven wheel (hold the key and move) and its four slots.
use super::gesture::{Gesture, Selection};
use super::intent::{self, Choice, Clicked, Enemy, Glyph, Here, Order, Place, Slot, Team};
use super::mark::{self, Mark, On};
use super::places;
use super::stack::{self, Stack};
use super::subject;
use super::wheel_draw::{self, Hover};
use crate::{
    camera::{CameraFrame, Rect},
    client::{Client, ClientObservations},
    draw_list::DrawList,
    map_path::Grid,
    native_adapter::{ping_orders, signal_call as call},
    native_timing::MatchKey,
    plan_call,
    platform_input::Keys,
    Logger,
};
use mod_api_stable::StableClient;
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

pub const PATH: &str = "ingame.lt_pings";
// Superseded 2026-11-04 (1.7.1-dev21, spec section 14.2): `Shape`, the
// strokes and discs another part of the mod had the window draw (research
// builds: the lever keys' choice marks; none in public builds), with them.
/// The emote wheel's "the cursor has moved" distance (screen pixels; the
/// ping wheel's own threshold is [`DEAD`]).
pub const MOVE_PX: f32 = 2.;
/// Ping mode is cancelled after this long without a press, counted from
/// the key's release.
pub const ARMED_FOR: Duration = Duration::from_secs(3);
/// On my way's hold (1.7.1-dev17): checked this often; it ends when the
/// player is within [`COMING_NEAR`] map units of the laner it was sent to
/// (his unit), when the player's distance to the lane's centre line no
/// longer shrinks between two checks, or after [`COMING_FOR`] (the worker's
/// own cap, `ping_orders::HOLD_SECS`).
pub const COMING_EVERY: Duration = Duration::from_secs(2);
pub const COMING_FOR: Duration = Duration::from_secs(ping_orders::HOLD_SECS);
pub const COMING_NEAR: f32 = 200.;
/// The stack's place (1.7.1-dev16, interim until the author names the
/// in-match log it met in dev15): its top left at (6, 224) of the ingame
/// layout, below the game's lower centre banner (`ingame.center_log`, its
/// messages at y 164 and 214, x 198 to 798), and its bottom (at most 590
/// since 1.7.1-dev21) under 770, above the chat list (`ingame.chat_list`,
/// from y 780). The kill feed (`ingame.kills`, right-aligned near x 848 to
/// 978) is far from it either way. Since 1.7.1-dev21 (spec section 14.1:
/// the row widened to 208 for the Tab panel's portraits) its right edge is
/// x 214, so the lower banner's left end (x 198) can touch its top rows
/// while a message shows; dev16 to dev20 ended at x 190.
const STACK_AT: (f32, f32) = (6., 224.);
#[cfg_attr(not(test), allow(dead_code))]
const STACK_FLOOR: f32 = 780.;

/// The ping wheel is open: the emote wheel stays shut meanwhile.
static WHEEL_OPEN: AtomicBool = AtomicBool::new(false);
pub fn wheel_open() -> bool {
    WHEEL_OPEN.load(Ordering::Relaxed)
}
/// The left click is the ping's (armed, or the firing click still held).
static LEFT_RESERVED: AtomicBool = AtomicBool::new(false);
pub fn left_reserved() -> bool {
    LEFT_RESERVED.load(Ordering::Relaxed)
}
/// The armed cursor: 0 none, 1 the ping ring, 2 over a unit it would ping.
static ARMED: AtomicU8 = AtomicU8::new(0);
/// The cursor style while armed: Some(over a unit the click would ping).
pub fn armed_cursor() -> Option<bool> {
    match ARMED.load(Ordering::Relaxed) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub generation: u64,
    pub key: MatchKey,
    pub player: usize,
}
#[derive(Clone, Copy)]
pub struct Context {
    pub identity: Option<Identity>,
    pub controlling: bool,
    pub running: bool,
    /// The shop or the settings window is open.
    pub blocked: bool,
    pub emote_open: bool,
    /// A skill or attack-move is being aimed.
    pub aiming: bool,
}
/// Where the key went down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// The world point under the cursor on the field.
    Field((u64, u64)),
    /// The world point under the cursor on the minimap.
    Minimap((u64, u64)),
}
impl Anchor {
    fn world(self) -> (u64, u64) {
        match self {
            Anchor::Field(w) | Anchor::Minimap(w) => w,
        }
    }
}
/// The wheel while the left button is held.
#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    gesture: Gesture,
    anchor: Anchor,
    opened: Instant,
}
impl Wheel {
    /// The slot a release fires (None: the hub).
    fn fired(&self) -> Option<Slot> {
        Slot::at(self.gesture.selection().slot()?)
    }
}
/// A left press waiting to leave the dead zone: where, and its anchor.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    at: (f32, f32),
    anchor: Anchor,
}
/// A press that moves this far opens the wheel at the press point (the
/// author's 24 px); released inside, it is the quick ping.
pub const DEAD: f32 = 24.;
#[derive(Default)]
struct State {
    identity: Option<Identity>,
    eligible: bool,
    previous_key: bool,
    previous_cancel: bool,
    previous_left: bool,
    wheel: Option<Wheel>,
    /// Ping mode (the armed state), since then (refreshed while the key is
    /// held).
    armed: Option<Instant>,
    /// The key is held since an edge this match saw.
    key_held: bool,
    /// A press inside the dead zone.
    press: Option<Press>,
    drain: bool,
    /// The left button is the ping's until released.
    reserve: bool,
    /// Ping mode came from the retreat key (V): its click is Retreat.
    retreat: bool,
    /// A ping (a click or the wheel) was made while the key was held: ping
    /// mode ends at the key's release, without [`ARMED_FOR`] (1.7.2-dev8).
    pinged: bool,
}
/// Either ping key is down (G, or V, the retreat ping).
fn ping_key(k: Keys) -> bool {
    k.ping || k.ping_retreat
}
fn finite(p: &(f32, f32)) -> bool {
    p.0.is_finite() && p.1.is_finite()
}
/// The drawn centre: the press point, moved inward near the screen edges
/// so the ring stays on screen. Fixed when the wheel opens, so
/// the gesture is measured from it before anything is drawn.
pub fn wheel_center(p: (f32, f32)) -> (f32, f32) {
    let (rx, ry) = (wheel_draw::REACH_X, wheel_draw::REACH_Y);
    (p.0.clamp(rx, 1920. - rx), p.1.clamp(ry, 1080. - ry))
}
fn held_command(k: Keys) -> bool {
    k.escape
        || k.right
        || k.left
        || k.attack_click
        || k.attack_move
        || k.stop
        || k.recall
        || k.abilities.into_iter().any(|b| b)
}
/// A command key that cancels ping mode (the clicks are handled apart).
fn armed_command(k: Keys) -> bool {
    k.attack_move || k.stop || k.recall || k.abilities.into_iter().any(|b| b)
}
/// What one frame of input did.
#[derive(Debug, Default)]
struct Input {
    /// Capture the frame's clicks.
    capture: bool,
    /// The wheel at a release on a slot.
    fired: Option<Wheel>,
    /// The wheel closed without firing, with its last state, for its fade.
    cancelled: Option<Wheel>,
    /// The ping key entered ping mode.
    armed: bool,
    /// Ping mode ended without a ping, and why (the log's words).
    disarmed: Option<&'static str>,
    /// The quick ping, at this point (the press point).
    click: Option<(f32, f32)>,
}
impl State {
    /// A press: out of the dead zone it opens the wheel at the press point
    /// (whether or not the button is still down: distance, never time);
    /// released inside, the quick ping. An open wheel follows the cursor.
    fn follow_press(&mut self, k: Keys, now: Instant, out: &mut Input) {
        // A press: out of the dead zone opens the wheel at the press
        // point (whether or not the button is still down: distance,
        // never time); released inside, the quick ping.
        if let (Some(p), None) = (self.press, self.wheel) {
            let far = k
                .cursor
                .filter(finite)
                .is_some_and(|q| (q.0 - p.at.0).hypot(q.1 - p.at.1) > DEAD);
            if far {
                self.press = None;
                self.wheel = Some(Wheel {
                    gesture: Gesture::new(p.at, wheel_center(p.at)),
                    anchor: p.anchor,
                    opened: now,
                });
            } else if !k.left {
                self.press = None;
                out.click = Some(p.at);
                self.armed = self.key_held.then_some(now);
                self.pinged = self.key_held;
            }
        }
        if let Some(w) = self.wheel.as_mut() {
            match k.cursor.filter(finite) {
                Some(p) => w.gesture.update(p),
                None => {
                    out.cancelled = self.wheel.take();
                    out.disarmed = Some("blocked");
                    self.armed = None;
                }
            }
        }
    }

    /// League's input model (1.7.1-dev17, spec section 10.1). The ping key
    /// enters ping mode (a tap arms it, holding keeps it); it never opens
    /// the wheel. In it a left click is the quick ping on what is under the
    /// press point; a left press that moves past [`DEAD`] opens the wheel at
    /// the press point, the drag selects and the release fires, also when
    /// the move and the release come in the same frame. Right click, Esc, a
    /// command key, a press over the HUD or [`ARMED_FOR`] after the key's
    /// release cancel.
    ///
    /// Physical edges are tracked even while blocked: a key held through a
    /// takeover, a respawn or a closing window never opens anything.
    /// `open` gives the anchor of a press (None over the HUD); `pingable`
    /// says whether a click there pings (the field or the minimap).
    fn input(
        &mut self,
        k: Keys,
        c: Context,
        now: Instant,
        open: impl Fn((f32, f32)) -> Option<Anchor>,
        pingable: impl Fn((f32, f32)) -> bool,
    ) -> Input {
        if self.identity != c.identity {
            *self = Self {
                identity: c.identity,
                previous_key: ping_key(k),
                previous_cancel: k.right || k.attack_click,
                previous_left: k.left,
                ..Self::default()
            };
        }
        let eligible = c.identity.is_some() && c.controlling && k.focused;
        let available = eligible && c.running && !c.blocked && !c.aiming && !c.emote_open;
        let key_edge = ping_key(k) && !self.previous_key && self.eligible;
        let right_edge = (k.right || k.attack_click) && !self.previous_cancel;
        let left_edge = k.left && !self.previous_left;
        // The key held since an edge this match saw (never one held
        // through a block).
        let key_held = ping_key(k) && (key_edge || self.key_held);
        self.previous_key = ping_key(k);
        self.previous_cancel = k.right || k.attack_click;
        self.previous_left = k.left;
        self.eligible = available;
        let was_open = self.wheel.is_some();
        let active = self.armed.is_some() || self.wheel.is_some() || self.press.is_some();
        let mut out = Input::default();
        let cancel = if !available || k.shop || k.start || k.release {
            Some("blocked")
        } else if k.escape {
            Some("esc")
        } else if right_edge {
            Some("right_click")
        } else if armed_command(k) {
            Some("command")
        } else {
            None
        };
        self.key_held = key_held && cancel.is_none();
        if let Some(why) = cancel.filter(|_| active) {
            out.cancelled = self.wheel.take();
            self.press = None;
            self.armed = None;
            out.disarmed = Some(why);
            if right_edge {
                // The cancelling right click is not a move order.
                self.drain = true;
            }
        } else if cancel.is_none() {
            if key_edge {
                out.armed = self.armed.is_none();
                self.pinged = false;
                // G wins when both go down together.
                self.retreat = k.ping_retreat && !k.ping;
            }
            // Held: ping mode; at the release, the 3 s count when nothing
            // was pinged meanwhile, else it ends at once.
            if self.key_held {
                self.armed = Some(now);
            }
            if left_edge && self.armed.is_some() && self.wheel.is_none() && self.press.is_none() {
                let press = k
                    .cursor
                    .filter(|p| finite(p) && pingable(*p))
                    .and_then(|p| {
                        Some(Press {
                            at: p,
                            anchor: open(p)?,
                        })
                    });
                match press {
                    Some(p) => {
                        self.press = Some(p);
                        self.reserve = true;
                    }
                    // Over the HUD: the click is the HUD's.
                    None => {
                        self.armed = None;
                        out.disarmed = Some("hud");
                    }
                }
            }
            self.follow_press(k, now, &mut out);
            // The left release: a slot fires; the hub cancels. Ping mode
            // ends with the press (it stays while the key is held).
            if let Some(w) = self.wheel.filter(|_| !k.left) {
                self.wheel = None;
                self.armed = self.key_held.then_some(now);
                self.pinged = self.key_held;
                if w.fired().is_some() {
                    out.fired = Some(w);
                } else {
                    out.cancelled = Some(w);
                    out.disarmed = Some("no_slot");
                }
            }
            let idle = self.wheel.is_none() && self.press.is_none() && !self.key_held;
            if self.pinged && idle && self.armed.is_some() {
                // Pinged while held: the key's release ends ping mode.
                self.armed = None;
                self.pinged = false;
                out.disarmed = Some("key_released");
            } else if let Some(since) = self.armed.filter(|_| idle) {
                if now.saturating_duration_since(since) >= ARMED_FOR {
                    self.armed = None;
                    out.disarmed = Some("timeout");
                }
            }
        }
        if self.reserve && !k.left {
            self.reserve = false;
        }
        // Clicks and skills pressed while choosing are drained, not
        // replayed as orders on the next frame.
        if was_open || self.wheel.is_some() {
            self.drain = true;
        }
        out.capture = available && (self.drain || self.wheel.is_some() || self.reserve);
        if self.wheel.is_none() && !ping_key(k) && !held_command(k) || !eligible {
            self.drain = false;
        }
        out
    }
    /// The left click belongs to the ping (ping mode, or its press held).
    fn reserved(&self) -> bool {
        self.armed.is_some() || self.reserve
    }
}

/// The order a ping sent, for the stack's answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ref {
    Fight(u64),
    Order(u64),
    /// A team strategy window, with whose rows the stack shows.
    Plan(u64, intent::Mask),
    /// A take at a pit the mod walks (1.7.1-dev22): the walk's rows.
    Walk(u64),
    /// A take at a pit made the team's own call (1.7.3-dev6): one answer
    /// for the team, by teammate.
    Call(u64, intent::Mask),
    /// A Retreat (1.7.13-dev3): the walk-back moves every teammate it
    /// addresses whatever the driven window answers, so the rows say yes.
    /// Superseded 2026-12-02: the driven window's rows, "no" for a teammate
    /// busy on a hunt while the walk-back still moved him (seen in game).
    Retreat(intent::Mask),
}
impl Ref {
    fn answers(self) -> [Option<ping_orders::Status>; 5] {
        match self {
            Ref::Fight(serial) => call::fight_answers(serial).unwrap_or_default(),
            Ref::Order(serial) => ping_orders::answers(serial),
            Ref::Plan(serial, to) => plan_call::answers(serial, to),
            Ref::Walk(serial) => super::walk::answers(serial),
            Ref::Call(serial, to) => crate::native_adapter::team_call::answers(serial, to),
            Ref::Retreat(to) => {
                std::array::from_fn(|i| to[i].then_some(ping_orders::Status::Accepted))
            }
        }
    }
}
/// The latest ping, for repeats: its choice, its order's reference, and
/// the enemy a fight call names.
#[derive(Clone, Copy, Debug)]
struct Last {
    choice: Choice,
    reference: Option<Ref>,
    enemy: Option<usize>,
}
/// On my way's hold while the player is on the way.
#[derive(Clone, Copy, Debug)]
struct Coming {
    serial: u64,
    lane: u8,
    to: intent::Mask,
    since: Instant,
    /// The last check and the player's distance to the lane then.
    last: Instant,
    gap: Option<f32>,
}
/// A wheel being drawn after it closed: the fire's pulse, the fade.
struct Closing {
    wheel: Wheel,
    hover: Hover,
    at: Instant,
    fired: Option<Selection>,
}

#[derive(Default)]
pub struct Pings {
    state: State,
    /// The wall grid, loaded once per opening: a mark snaps onto open
    /// ground.
    grid: Option<Arc<Grid>>,
    serial: u64,
    hover: Hover,
    closing: Option<Closing>,
    mark: Option<Mark>,
    last: Option<Last>,
    stack: Option<Stack>,
    coming: Option<Coming>,
    /// A driven window or a team strategy window was sent: ended when
    /// control is released.
    driving: bool,
    /// The latest Take call's window from its ping (1.7.11-dev2: until 20 s
    /// after a spawn within the gate): its rows stay up while they wait.
    call_wait: Duration,
    /// The place at the open wheel's press point (its tooltip).
    place: Option<Place>,
    /// The armed preview's glyph this frame.
    preview: Option<Glyph>,
    /// The stack's box last frame (not a battlefield click).
    bounds: Option<crate::draw_list::Rect>,
    /// The champion icon each portrait node holds, and the last attempt.
    faces: HashMap<&'static str, String>,
    face_tried: HashMap<&'static str, (String, Instant)>,
    /// Research builds: when a shown row without a name was last logged.
    #[cfg(feature = "research")]
    face_missing: HashMap<&'static str, Instant>,
    cache: crate::ui_writes::PropCache,
    spawn_attempt: Option<Instant>,
    ready: bool,
    shown: bool,
    pub(crate) list: DrawList,
}
impl Pings {
    pub fn input_pending(&self) -> bool {
        self.state.wheel.is_some()
            || self.state.previous_key
            || self.state.drain
            || self.state.reserved()
            || self.state.press.is_some()
    }
}

/// Each teammate's answer glyph and opacity, and his champion's position.
type Heads = ([Option<(Glyph, f32)>; 5], [Option<(u64, u64)>; 5]);
/// What the window shows this frame.
struct Frame {
    camera: Option<CameraFrame>,
    show: bool,
    mark_at: Option<(u64, u64)>,
    /// Each teammate's answer over his champion, and where he is.
    heads: Heads,
    cursor: Option<(f32, f32)>,
    /// The stack's portraits: the target's champion, each teammate's.
    faces: Option<(Option<String>, [Option<String>; 5])>,
    now: Instant,
}

/// The window's single image nodes, outside the wheel: the pin and its
/// glyph, the minimap pin, the armed preview, then the stack's.
const PIN_NODES: [&str; 6] = [
    "pin",
    "pin_glyph",
    "mini",
    "mini_glyph",
    "preview",
    "preview_glyph",
];

impl crate::prewarm::Prespawn for Pings {
    fn built(&self, ctx: &StableClient<'_>) -> bool {
        ctx.ui_exists(PATH)
    }
    /// The template's root is hidden; the first frame that shows it writes
    /// as after a build.
    fn prespawn(&mut self, ctx: &mut StableClient<'_>, log: &Logger) -> bool {
        let ok = self.spawn(ctx);
        log.write(&format!("PING UI spawned ahead ok={ok}"));
        ok
    }
}

impl Client {
    /// The key's input; fires at a release or an armed click. Runs after
    /// the emote wheel's input and adds its capture to the shared flag.
    fn ping_input(&self, o: &mut ClientObservations, keys: &mut Keys, battlefield: bool) {
        let c = self.ping_context(o, battlefield);
        if o.pings.state.identity != c.identity {
            // Another match or athlete: the old windows end.
            self.end_windows(o);
            o.pings.mark = None;
            o.pings.closing = None;
            o.pings.stack = None;
            o.pings.last = None;
            o.pings.coming = None;
            o.pings.place = None;
        }
        let now = crate::clock::now();
        let opening = o.pings.state.wheel.is_none();
        let mut state = std::mem::take(&mut o.pings.state);
        let input = state.input(
            *keys,
            c,
            now,
            |p| self.ping_anchor(p),
            |p| self.ping_clicked(p).is_some(),
        );
        o.pings.state = state;
        let opened = opening && (o.pings.state.wheel.is_some() || input.fired.is_some());
        if opened {
            o.pings.grid = self.movement.navigation().map(Arc::new);
            let anchor = o.pings.state.wheel.or(input.fired).map(|w| w.anchor);
            o.pings.place = anchor.map(|a| self.ping_place(a.world()));
        }
        if let Some(w) = o.pings.state.wheel.as_ref() {
            o.pings.hover.update(w.gesture.selection(), now);
        } else if opening && input.fired.is_none() {
            o.pings.hover = Hover::default();
        }
        WHEEL_OPEN.store(o.pings.state.wheel.is_some(), Ordering::Relaxed);
        LEFT_RESERVED.store(o.pings.state.reserved(), Ordering::Relaxed);
        // The armed cursor and preview: what the click would give here.
        let armed = o.pings.state.armed.is_some();
        let clicked = armed
            .then(|| keys.cursor.and_then(|p| self.ping_clicked(p)))
            .flatten();
        let retreat = o.pings.state.retreat;
        let choice = if retreat {
            clicked.map(|_| Choice {
                glyph: Glyph::Leave,
                order: Order::Mark,
            })
        } else {
            clicked.and_then(|(on, _)| intent::click(on, &self.ping_team()))
        };
        // V names no unit: the ping ring alone.
        let names = !retreat
            && matches!(
                clicked.map(|c| c.0),
                Some(Clicked::Enemy(_) | Clicked::Monster(..) | Clicked::Tower(..))
            );
        ARMED.store(
            match (armed && clicked.is_some(), names) {
                (false, _) => 0,
                (true, false) => 1,
                (true, true) => 2,
            },
            Ordering::Relaxed,
        );
        o.pings.preview = choice.map(|c| c.glyph);
        keys.emote_capture |= input.capture;
        crate::ui_state::EMOTE_CAPTURE.store(keys.emote_capture, Ordering::Relaxed);
        if input.armed {
            self.logger.write(if retreat {
                "PING armed (retreat): the next left click pings retreat"
            } else {
                "PING armed: the next left click pings"
            });
        }
        if let Some(why) = input.disarmed {
            self.logger
                .write(&format!("PING armed ping cancelled: {why}"));
        }
        if let Some(w) = input.cancelled {
            o.pings.closing = Some(Closing {
                wheel: w,
                hover: o.pings.hover,
                at: now,
                fired: None,
            });
            o.pings.hover = Hover::default();
        }
        if c.identity.is_none() {
            return;
        }
        if let Some(p) = input.click.filter(|_| retreat) {
            // V: Retreat at the click point, whatever is under it.
            if let Some(at) = self.ping_anchor(p).map(|a| a.world()) {
                let place = self.ping_place(at);
                let here = Here {
                    place,
                    near_me: None,
                };
                let choice = intent::wheel(here, Slot::Retreat, &self.ping_team());
                self.fire(o, choice, On::Point(at), at, "click", "retreat", now);
            }
        } else if let Some(p) = input.click {
            if let Some((on, at)) = self.ping_clicked(p) {
                match intent::click(on, &self.ping_team()) {
                    Some(choice) => {
                        let pin = match on {
                            Clicked::Enemy(e) => On::Unit(e.entity),
                            _ => On::Point(at),
                        };
                        self.fire(o, choice, pin, at, "click", &on.text(), now);
                    }
                    None => self
                        .logger
                        .write(&format!("PING click {} order=none (reserved)", on.text())),
                }
            }
        }
        let Some(w) = input.fired else {
            return;
        };
        let sel = w.gesture.selection();
        o.pings.closing = Some(Closing {
            wheel: w,
            hover: o.pings.hover,
            at: now,
            fired: Some(sel),
        });
        o.pings.hover = Hover::default();
        if let Some(slot) = w.fired() {
            let at = w.anchor.world();
            let place = o.pings.place.unwrap_or_else(|| self.ping_place(at));
            let team = self.ping_team();
            let here = Here {
                place,
                near_me: self.near_me(&team),
            };
            let choice = intent::wheel(here, slot, &team);
            let gesture = format!("slot={}", slot.log_name());
            let pin = match (choice.order, slot) {
                (Order::Fight(entity), _) => On::Unit(entity),
                // Assist me with nobody near: the mark at the player.
                (_, Slot::AssistMe) => On::Point(team.me_at().unwrap_or(place.at())),
                _ => On::Point(place.at()),
            };
            self.fire(o, choice, pin, at, &gesture, &place.text(), now);
        }
    }
}

mod context;
mod send;
mod window;
#[cfg(test)]
use window::template;

#[cfg(test)]
mod tests;
