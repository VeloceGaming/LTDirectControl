//! Tests for `wheel.rs`.
use super::*;
fn context() -> Context {
    Context {
        identity: Some(Identity {
            generation: 1,
            key: (1, 2, 3),
            player: 4,
        }),
        controlling: true,
        running: true,
        blocked: false,
        emote_open: false,
        aiming: false,
    }
}
fn keys(ping: bool, left: bool, p: (f32, f32)) -> Keys {
    Keys {
        ping,
        left,
        cursor: Some(p),
        focused: true,
        ..Keys::default()
    }
}
/// V held or not, the left button, the cursor.
fn v(held: bool, left: bool, p: (f32, f32)) -> Keys {
    Keys {
        ping_retreat: held,
        ..keys(false, left, p)
    }
}
#[test]
fn v_enters_ping_mode_as_g_does_and_its_click_is_retreat() {
    let t = Instant::now();
    // A tap then a click: the quick ping, in retreat mode.
    let mut s = ready();
    assert!(input(&mut s, v(true, false, (500., 500.)), t).armed);
    input(&mut s, v(false, false, (500., 500.)), t);
    assert!(s.retreat && s.armed.is_some() && s.wheel.is_none());
    input(&mut s, v(false, true, (700., 300.)), t);
    let out = input(&mut s, v(false, false, (702., 301.)), t);
    assert_eq!(out.click, Some((700., 300.)));
    assert!(s.retreat);
    // A drag in V's mode opens the same wheel and fires its slots.
    let mut s = ready();
    input(&mut s, v(true, false, (500., 500.)), t);
    input(&mut s, v(false, false, (500., 500.)), t);
    input(&mut s, v(false, true, (500., 500.)), t);
    input(&mut s, v(false, true, (640., 500.)), t);
    assert!(s.wheel.is_some(), "the wheel");
    let out = input(&mut s, v(false, false, (520., 640.)), t);
    assert_eq!(out.fired.and_then(|w| w.fired()), Some(Slot::AssistMe));
    // Esc and right click cancel V's mode as G's.
    for cancel in [
        Keys {
            escape: true,
            ..v(false, false, (500., 500.))
        },
        Keys {
            right: true,
            ..v(false, false, (500., 500.))
        },
    ] {
        let mut s = ready();
        input(&mut s, v(true, false, (500., 500.)), t);
        input(&mut s, v(false, false, (500., 500.)), t);
        let out = input(&mut s, cancel, t);
        assert!(
            out.disarmed.is_some() && s.armed.is_none(),
            "{:?}",
            out.disarmed
        );
    }
    // G after V: the generic ping again.
    let mut s = ready();
    input(&mut s, v(true, false, (500., 500.)), t);
    input(&mut s, v(false, false, (500., 500.)), t);
    input(&mut s, keys(true, false, (500., 500.)), t);
    assert!(!s.retreat);
}
fn field(p: (f32, f32)) -> Option<Anchor> {
    Some(Anchor::Field((p.0 as u64, p.1 as u64)))
}
fn anywhere(_: (f32, f32)) -> bool {
    true
}
fn input(s: &mut State, k: Keys, at: Instant) -> Input {
    s.input(k, context(), at, field, anywhere)
}
fn ready() -> State {
    let mut s = State::default();
    input(&mut s, keys(false, false, (500., 500.)), Instant::now());
    s
}
/// A tap of the key: ping mode.
fn tapped() -> State {
    let mut s = ready();
    let t = Instant::now();
    assert!(input(&mut s, keys(true, false, (500., 500.)), t).armed);
    input(&mut s, keys(false, false, (500., 500.)), t);
    assert!(s.armed.is_some() && s.wheel.is_none());
    s
}
/// A left-button stroke in ping mode, one frame per point, then the
/// release; the release's result.
fn drag(s: &mut State, path: &[(f32, f32)]) -> Input {
    let t = Instant::now();
    for p in path {
        input(s, keys(false, true, *p), t);
    }
    input(s, keys(false, false, *path.last().unwrap()), t)
}
#[test]
fn in_ping_mode_a_click_is_the_quick_ping_and_a_drag_the_wheel() {
    // A click: the quick ping at the press point, reserved until the
    // button is up; held still for any length it is still a click.
    let mut s = tapped();
    let t = Instant::now();
    let out = input(&mut s, keys(false, true, (700., 300.)), t);
    assert!(out.click.is_none() && out.capture && s.reserved());
    let out = input(
        &mut s,
        keys(false, true, (710., 305.)),
        t + Duration::from_secs(9),
    );
    assert!(
        s.wheel.is_none() && out.click.is_none(),
        "inside the dead zone"
    );
    let out = input(
        &mut s,
        keys(false, false, (712., 306.)),
        t + Duration::from_secs(9),
    );
    assert_eq!(out.click, Some((700., 300.)));
    assert!(
        s.armed.is_none() && !s.reserved(),
        "the press ends ping mode"
    );
    // A drag right: On my way.
    let mut s = tapped();
    let out = drag(&mut s, &[(500., 500.), (530., 500.), (640., 510.)]);
    let w = out.fired.unwrap();
    assert_eq!(w.anchor, Anchor::Field((500, 500)));
    assert_eq!(w.fired(), Some(Slot::OnMyWay));
    assert!(s.armed.is_none());
    // Up and right: Take here; a turn on the way does not count, only
    // where the release is.
    let mut s = tapped();
    let out = drag(&mut s, &[(500., 500.), (360., 500.), (600., 400.)]);
    assert_eq!(out.fired.unwrap().fired(), Some(Slot::TakeHere));
    // Back to the hub and released: cancelled, nothing fires.
    let mut s = tapped();
    let out = drag(&mut s, &[(500., 500.), (560., 500.), (505., 500.)]);
    assert!(out.fired.is_none() && out.cancelled.is_some());
    assert_eq!(out.disarmed, Some("no_slot"));
}
#[test]
fn a_fast_stroke_fires_from_the_path_alone_even_in_one_frame() {
    // Press, then the move and the release in the same frame: the wheel
    // opens, takes the direction and fires.
    let mut s = tapped();
    let t = Instant::now();
    input(&mut s, keys(false, true, (500., 500.)), t);
    input(&mut s, keys(false, true, (640., 500.)), t);
    let out = input(&mut s, keys(false, false, (680., 640.)), t);
    assert_eq!(out.fired.and_then(|w| w.fired()), Some(Slot::AllIn));
    // Up with the release in the same frame: Retreat; down: Assist me.
    let mut s = tapped();
    input(&mut s, keys(false, true, (500., 500.)), t);
    let out = input(&mut s, keys(false, false, (505., 300.)), t);
    assert_eq!(out.fired.and_then(|w| w.fired()), Some(Slot::Retreat));
    let mut s = tapped();
    input(&mut s, keys(false, true, (500., 500.)), t);
    let out = input(&mut s, keys(false, false, (490., 560.)), t);
    assert_eq!(out.fired.and_then(|w| w.fired()), Some(Slot::AssistMe));
    // One frame from press to release, straight out on the left: Enemy
    // missing (superseded 2026-11-05: until dev6 no corner, nothing).
    let mut s = tapped();
    input(&mut s, keys(false, true, (500., 500.)), t);
    let out = input(&mut s, keys(false, false, (300., 500.)), t);
    assert_eq!(out.fired.and_then(|w| w.fired()), Some(Slot::EnemyMissing));
    // Right then back toward the wheel, still right of the hub: On my
    // way (until dev6 the fan's back part, nothing).
    let mut s = tapped();
    input(&mut s, keys(false, true, (500., 500.)), t);
    input(&mut s, keys(false, true, (660., 500.)), t);
    let out = input(&mut s, keys(false, false, (540., 500.)), t);
    assert_eq!(out.fired.and_then(|w| w.fired()), Some(Slot::OnMyWay));
    // Short of the old rim, down-left: Defend here (until dev6 a half
    // with no slot, nothing).
    let mut s = tapped();
    input(&mut s, keys(false, true, (500., 500.)), t);
    let out = input(&mut s, keys(false, false, (460., 540.)), t);
    assert_eq!(out.fired.and_then(|w| w.fired()), Some(Slot::DefendHere));
    // Up-left: Poke. Out and back into the hub: nothing fires.
    let mut s = tapped();
    input(&mut s, keys(false, true, (500., 500.)), t);
    let out = input(&mut s, keys(false, false, (420., 420.)), t);
    assert_eq!(out.fired.and_then(|w| w.fired()), Some(Slot::Poke));
    let mut s = tapped();
    input(&mut s, keys(false, true, (500., 500.)), t);
    input(&mut s, keys(false, true, (600., 500.)), t);
    let out = input(&mut s, keys(false, false, (510., 490.)), t);
    assert!(out.fired.is_none() && out.click.is_none());
    assert_eq!(out.disarmed, Some("no_slot"));
}
#[test]
fn the_key_never_opens_the_wheel_and_holding_it_keeps_ping_mode() {
    let mut s = ready();
    let t = Instant::now();
    input(&mut s, keys(true, false, (500., 500.)), t);
    input(&mut s, keys(true, false, (500., 700.)), t);
    assert!(s.wheel.is_none() && s.armed.is_some());
    // Held past 3 s: still ping mode; a click, and ping mode stays.
    let later = t + ARMED_FOR * 2;
    assert!(input(&mut s, keys(true, false, (500., 700.)), later)
        .disarmed
        .is_none());
    input(&mut s, keys(true, true, (600., 600.)), later);
    let out = input(&mut s, keys(true, false, (600., 600.)), later);
    assert_eq!(out.click, Some((600., 600.)));
    assert!(s.armed.is_some(), "held: ping mode stays");
    // Released after that click: ping mode ends at once (1.7.2-dev8),
    // the ping cursor with it.
    let out = input(&mut s, keys(false, false, (600., 600.)), later);
    assert_eq!(out.disarmed, Some("key_released"));
    assert!(s.armed.is_none());
    // Held and released with no ping: the 3 s count from the release.
    input(&mut s, keys(true, false, (600., 600.)), later);
    input(&mut s, keys(false, false, (600., 600.)), later);
    assert!(s.armed.is_some(), "a tap keeps ping mode for 3 s");
    let out = input(&mut s, keys(false, false, (600., 600.)), later + ARMED_FOR);
    assert_eq!(out.disarmed, Some("timeout"));
}
#[test]
fn ping_mode_cancels_on_right_click_esc_a_command_the_hud_or_three_seconds() {
    let t = Instant::now();
    for (mode, why) in ["right_click", "esc", "command", "timeout", "hud"]
        .into_iter()
        .enumerate()
    {
        let mut s = tapped();
        let mut k = keys(false, false, (500., 500.));
        let mut at = t;
        match mode {
            0 => k.right = true,
            1 => k.escape = true,
            2 => k.stop = true,
            3 => at = t + ARMED_FOR + Duration::from_millis(600),
            _ => k.left = true,
        }
        let out = if mode == 4 {
            s.input(k, context(), at, field, |_| false)
        } else {
            input(&mut s, k, at)
        };
        assert_eq!(out.disarmed, Some(why), "mode {mode}");
        assert!(s.armed.is_none() && out.click.is_none());
        if mode == 0 {
            assert!(out.capture, "the cancelling right click is drained");
        }
        if mode == 4 {
            assert!(!s.reserved(), "the HUD click is the HUD's");
        }
    }
    // A right click while dragging cancels the wheel.
    let mut s = tapped();
    input(&mut s, keys(false, true, (500., 500.)), t);
    input(&mut s, keys(false, true, (640., 500.)), t);
    let mut k = keys(false, true, (680., 470.));
    k.right = true;
    let out = input(&mut s, k, t);
    assert!(out.cancelled.is_some() && s.wheel.is_none());
}
#[test]
fn near_an_edge_the_wheel_moves_inward_and_the_gesture_follows_it() {
    let (rx, ry) = (wheel_draw::REACH_X, wheel_draw::REACH_Y);
    assert_eq!(wheel_center((10., 500.)), (rx, 500.));
    for p in [(0., 0.), (1920., 1080.)] {
        let c = wheel_center(p);
        assert!(c.0 - rx >= 0. && c.0 + rx <= 1920.);
        assert!(c.1 - ry >= 0. && c.1 + ry <= 1080.);
    }
    // Pressed at the left edge: the wheel's centre at x 172, the press
    // outside its hub. Released without going through the hub:
    // nothing; through the hub, then up: Retreat.
    let mut s = tapped();
    let out = drag(&mut s, &[(10., 500.), (60., 500.), (120., 520.)]);
    assert!(out.fired.is_none() && out.disarmed == Some("no_slot"));
    let mut s = tapped();
    let out = drag(
        &mut s,
        &[(10., 500.), (60., 500.), (170., 502.), (175., 380.)],
    );
    let w = out.fired.unwrap();
    assert_eq!(
        w.anchor,
        Anchor::Field((10, 500)),
        "the order is about the press point"
    );
    assert_eq!(w.fired(), Some(Slot::Retreat));
}
#[test]
fn nothing_opens_while_blocked_or_not_controlling() {
    for mode in 0..5 {
        let mut s = ready();
        let mut c = context();
        match mode {
            0 => c.blocked = true,
            1 => c.emote_open = true,
            2 => c.controlling = false,
            3 => c.aiming = true,
            _ => c.running = false,
        }
        let t = Instant::now();
        s.input(keys(false, false, (500., 500.)), c, t, field, anywhere);
        s.input(keys(true, false, (500., 500.)), c, t, field, anywhere);
        s.input(keys(true, true, (500., 500.)), c, t, field, anywhere);
        s.input(keys(true, true, (700., 500.)), c, t, field, anywhere);
        assert!(s.wheel.is_none() && s.armed.is_none(), "mode {mode}");
    }
    // A key held through a block does not arm.
    let mut s = ready();
    let mut c = context();
    c.blocked = true;
    s.input(
        keys(true, false, (500., 500.)),
        c,
        Instant::now(),
        field,
        anywhere,
    );
    input(&mut s, keys(true, false, (500., 500.)), Instant::now());
    assert!(s.armed.is_none());
    input(&mut s, keys(false, false, (500., 500.)), Instant::now());
    input(&mut s, keys(true, false, (500., 500.)), Instant::now());
    assert!(s.armed.is_some());
}
#[test]
fn the_stack_stays_clear_of_the_banners_and_the_chat_list() {
    assert!(STACK_AT.0 + stack::ROW.0 <= 214.);
    assert!(STACK_AT.1 >= 214. + 10.);
    assert!(STACK_AT.1 + stack::HEIGHT < 770. && 770. < STACK_FLOOR);
}
#[test]
fn the_template_holds_every_node() {
    let t = template();
    assert!(t.contains("#capture:"));
    for node in wheel_draw::NODES.iter().skip(1) {
        let id = format!("#{}:image", node.trim_start_matches("wheel."));
        assert!(t.contains(&id), "{id}");
    }
    for id in PIN_NODES
        .iter()
        .chain(stack::NODES.iter())
        .chain(mark::HEAD_NODES.iter())
    {
        assert!(t.contains(&format!("#{id}:image")), "{id}");
    }
    assert!(t.contains("#tip_name:label") && t.contains("#tip_place:label"));
    assert!(t.contains("color: #5bd16eff"));
    assert_eq!(t.matches('{').count(), t.matches('}').count());
}
