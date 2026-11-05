//! The ping wheel's drawing (1.7.2-dev7, League of Legends' layout; the
//! emote wheel's way since 1.7.1-dev14), the author's mock
//! design/pings/mock-wheel-league.png (drawn by mock-wheel-league.py, its
//! geometry and colours; game pixels 1:1):
//!
//! - the hub ([`HUB_BOX`]'s picture, the 26 px disc) and eight 45° slots
//!   around it with one 3 px gap everywhere, around the hub too. The four
//!   main slots (right, down, left, up: the personal pings) are open at
//!   the border, solid out to [`R_OUT`] and fading out by [`R_OPEN`]; the
//!   four sub slots between them (the team's calls) are closed at
//!   [`R_OUT`] and more see-through. Each slot is its own picture in a
//!   [`SLOT_BOX`] square centred on the wheel, normal and hot (framed
//!   yellow), crossfading;
//! - each slot's glyph at four screen pixels per art pixel ([`GLYPH`]),
//!   at [`R_GLYPH`] on the slot's centre angle; the pointed-at one grows to
//!   [`HOT_GLYPH`] and the others dim to half;
//! - the tooltip strip beside the chosen slot, outside the ring, the only
//!   words: the slot's name and, on a second line, the place it reads
//!   ([`tooltip`]);
//! - the stroke's faint ink trail (drawn lines, the emote wheel's line
//!   primitive, drawn by the window).
//!
//! All as image nodes of the ping window drawn the way the emote wheel
//! draws (`emotes.rs`): PNG pictures with their colours baked in
//! (`tools/generate_ping_assets.py`), each node's place, size, source and
//! `color: #ffffffAA` (its fade) written every frame. Pure: the wheel's
//! state in, node properties out.
//!
//! The drawing only follows the gesture: the motion here (fade in, the
//! hovered crossfade, the fire's pulse) never gates a selection or a fire.
//!
//! Superseded 2026-11-05 (1.7.2-dev7): dev17 to 1.7.2-dev6's two-level
//! drawing (design/pings/mock-wheel-2level.png): the ring 34..100 px in two
//! halves with their personal and team markers (39 px glyphs), dimmed to
//! half while the fan was open, and the fan's four 72 px slots drawn only
//! after the cursor held still 100 ms within 5 px (`SHOW_PAUSE`, `STILL`),
//! growing from its centre (`FAN_GROW`). Before that, dev14 to dev16's four
//! fixed sectors 62..148 px, the centre disc and the sub-menu of variants.
use super::gesture::{self, Selection, SLOTS};
use super::intent::{Glyph, Slot};
use std::time::{Duration, Instant};

// ---- Timing ----
// The wheel's timings (the author's values after dev13, 2026-11-04; to
// tune in play). Drawing only.

/// The wheel fades in over this long, from the press.
pub const FADE_IN: Duration = Duration::from_millis(60);
/// On fire the chosen slot pulses 1.0, 1.12, 1.0 over this long, while the
/// wheel fades out.
pub const PULSE: Duration = Duration::from_millis(150);
/// A cancelled wheel fades out over this long.
pub const CANCEL_FADE: Duration = Duration::from_millis(80);
/// The hovered fill crossfades over this long.
pub const HOVER: Duration = Duration::from_millis(80);

// ---- Geometry (screen pixels; `tools/generate_ping_assets.py` draws the
// same, its record keeps the values and a test compares) ----

/// The wheel node: a 600 px box centred on the wheel, room for a slot
/// picture at its pulse.
pub const NODE: f32 = 600.;
/// The hub's picture: a 220 px box centred on the wheel (the 26 px disc).
pub const HUB_BOX: f32 = 220.;
/// A slot's picture: a 400 px box centred on the wheel (the open main
/// slots out to [`R_OPEN`] and the sub slots' shadow).
pub const SLOT_BOX: f32 = 400.;
/// The one gap between the slots and around the hub, and the ring's inner
/// edge: baked into the pictures; only the fit check reads them here.
#[cfg(test)]
const GAP: f32 = 3.;
#[cfg(test)]
const R_IN: f32 = gesture::HUB + GAP;
/// The ring: out to the sub slots' edge, the main slots fading out by
/// `R_OPEN`.
pub const R_OUT: f32 = 164.;
pub const R_OPEN: f32 = 190.;
/// The glyphs: centred this far out on each slot's centre angle, this
/// size (four screen pixels per art pixel), the pointed-at one this much
/// bigger.
pub const R_GLYPH: f32 = 116.;
pub const GLYPH: f32 = 52.;
pub const HOT_GLYPH: f32 = 1.12;
/// The glyphs not pointed at while one is.
const DIMMED: f32 = 0.5;
/// How far the wheel's centre keeps from the screen's edges: the ring to
/// its sub slots' edge and a little more (the main slots' fade may leave
/// the screen). The tooltip keeps itself on screen. Superseded 2026-11-05
/// (1.7.2-dev7): across, the two-level rim + motion + dead zone + 8 (144);
/// up and down, the rim + 8 (108).
pub const REACH_X: f32 = R_OUT + 8.;
pub const REACH_Y: f32 = R_OUT + 8.;
/// Each slot's picture name, in the gesture's slot order (right, then
/// clockwise on screen).
pub const DIRECTIONS: [&str; SLOTS] = [
    "right",
    "down_right",
    "down",
    "down_left",
    "left",
    "up_left",
    "up",
    "up_right",
];

/// A ping picture by its file stem.
pub fn source(stem: &str) -> String {
    format!("asset/lt_direct_control/ui/pings/{stem}")
}
/// A glyph's name in the file stems.
pub fn stem(g: Glyph) -> &'static str {
    match g {
        Glyph::Go => "go",
        Glyph::Defend => "defend",
        Glyph::Missing => "missing",
        Glyph::Take => "take",
        Glyph::Contest => "contest",
        Glyph::Leave => "leave",
        Glyph::Push => "push",
        Glyph::Coming => "coming",
        Glyph::Accepted => "accepted",
        Glyph::Busy => "busy",
        Glyph::Declined => "declined",
        Glyph::Assist => "assist",
        Glyph::Poke => "poke",
        Glyph::AllIn => "allin",
    }
}
/// A glyph's picture at 52, 26 or 13 px.
pub fn glyph(g: Glyph, size: u32) -> String {
    format!("glyph{size}_{}", stem(g))
}
/// Slot `n`'s picture, normal or hot.
pub fn slot_picture(n: usize, hot: bool) -> String {
    format!("slot_{}{}", DIRECTIONS[n], if hot { "_hot" } else { "" })
}
/// The point `r` from the centre on slot `n`'s centre angle.
pub fn on_slot(n: usize, r: f32) -> (f32, f32) {
    let a = gesture::angle(n).to_radians();
    (r * a.cos(), r * a.sin())
}

/// `color` with its alpha times `a`.
pub fn faded(color: u32, a: f32) -> u32 {
    let alpha = ((color & 0xff) as f32 * a.clamp(0., 1.)).round() as u32;
    (color & 0xffff_ff00) | alpha
}
pub fn ratio(since: Duration, span: Duration) -> f32 {
    (since.as_secs_f32() / span.as_secs_f32()).clamp(0., 1.)
}
/// The pulse's scale at `t` since the fire: up to 1.12 and back.
pub fn pulse(t: Duration) -> f32 {
    1. + 0.12 * (std::f32::consts::PI * ratio(t, PULSE)).sin()
}

/// An image node's properties: shown at `rect` with opacity `a`, or hidden.
pub fn image(rect: Option<(f32, f32, f32, f32)>, a: f32, src: &str) -> String {
    match rect.filter(|_| a > 0.004) {
        Some((x, y, w, h)) => format!(
            "visible: true; x: {x:.1}px; y: {y:.1}px; width: {w:.1}px; height: {h:.1}px; color: #ffffff{:02x}; source: {};",
            (a.clamp(0., 1.) * 255.).round() as u32,
            serde_json::to_string(&source(src)).unwrap_or_default()
        ),
        None => "visible: false;".to_owned(),
    }
}
/// A square of `size` centred on `c`.
pub fn square(c: (f32, f32), size: f32) -> (f32, f32, f32, f32) {
    (c.0 - size / 2., c.1 - size / 2., size, size)
}

/// The hovered state of each slot, crossfading (0: normal, 1: hot).
/// Drawing state only.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hover {
    slots: [f32; SLOTS],
    at: Option<Instant>,
}
impl Hover {
    /// Move toward the selection (one call per frame).
    pub fn update(&mut self, sel: Selection, now: Instant) {
        let step = self.at.map_or(1., |t| ratio(now.duration_since(t), HOVER));
        self.at = Some(now);
        for (n, v) in self.slots.iter_mut().enumerate() {
            let target = f32::from(u8::from(sel.slot() == Some(n)));
            *v += (target - *v) * step;
        }
    }
}

/// What the wheel shows this frame.
pub struct View {
    pub center: (f32, f32),
    pub selection: Selection,
    pub hover: Hover,
    /// The wheel opened.
    pub opened: Instant,
    /// Closing: since when, and the selection fired (None: cancelled).
    pub closing: Option<(Instant, Option<Selection>)>,
    pub now: Instant,
}

/// The wheel's nodes, relative to the window, in [`nodes`]' order (also
/// the draw order): the slots, their hot pictures, the hub, the glyphs.
pub const NODES: [&str; 26] = [
    "wheel",
    "wheel.slot0",
    "wheel.slot1",
    "wheel.slot2",
    "wheel.slot3",
    "wheel.slot4",
    "wheel.slot5",
    "wheel.slot6",
    "wheel.slot7",
    "wheel.slothot0",
    "wheel.slothot1",
    "wheel.slothot2",
    "wheel.slothot3",
    "wheel.slothot4",
    "wheel.slothot5",
    "wheel.slothot6",
    "wheel.slothot7",
    "wheel.hub",
    "wheel.glyph0",
    "wheel.glyph1",
    "wheel.glyph2",
    "wheel.glyph3",
    "wheel.glyph4",
    "wheel.glyph5",
    "wheel.glyph6",
    "wheel.glyph7",
];
const SLOT_NODE: usize = 1;
const HOT_NODE: usize = SLOT_NODE + SLOTS;
const HUB_NODE: usize = HOT_NODE + SLOTS;
const GLYPH_NODE: usize = HUB_NODE + 1;
const _: () = assert!(GLYPH_NODE + SLOTS == NODES.len());

/// The wheel's opacity at `now`, and the fired selection's pulse.
fn opacity(v: &View) -> (f32, Option<(Selection, f32)>) {
    let open = ratio(v.now.duration_since(v.opened), FADE_IN);
    match v.closing {
        Some((at, fired)) => {
            let t = v.now.duration_since(at);
            (
                open * (1. - ratio(t, closing_span(fired.is_some()))),
                fired.map(|s| (s, pulse(t))),
            )
        }
        None => (open, None),
    }
}
/// How long a closing wheel is drawn: the pulse on a fire, the fade on a
/// cancel.
pub fn closing_span(fired: bool) -> Duration {
    if fired {
        PULSE
    } else {
        CANCEL_FADE
    }
}

/// Every wheel node's properties this frame (`NODES` order: each written
/// every frame, shown or hidden), or None when nothing shows.
pub fn nodes(v: &View) -> Option<[String; NODES.len()]> {
    let (a, fired) = opacity(v);
    if a <= 0.004 {
        return None;
    }
    // Inside the wheel node, whose centre is (300, 300).
    let half = NODE / 2.;
    let c = (half, half);
    let mut out: [String; NODES.len()] = std::array::from_fn(|_| "visible: false;".to_owned());
    out[0] = format!(
        "visible: true; x: {:.0}px; y: {:.0}px;",
        v.center.0 - half,
        v.center.1 - half
    );
    let hot = v.hover.slots;
    for n in 0..SLOTS {
        // The fired slot pulses: its picture and its glyph scale together
        // about the wheel's centre, so the glyph still fits its slot.
        let k = fired
            .filter(|(s, _)| *s == Selection::Slot(n))
            .map_or(1., |(_, k)| k);
        let h = hot[n];
        let others = (0..SLOTS)
            .filter(|&j| j != n)
            .map(|j| hot[j])
            .fold(0., f32::max);
        let picture = Some(square(c, SLOT_BOX * k));
        out[SLOT_NODE + n] = image(picture, a * (1. - h), &slot_picture(n, false));
        out[HOT_NODE + n] = image(picture, a * h, &slot_picture(n, true));
        if let Some(slot) = Slot::at(n) {
            let p = on_slot(n, R_GLYPH * k);
            let size = GLYPH * (1. + (HOT_GLYPH - 1.) * h) * k;
            out[GLYPH_NODE + n] = image(
                Some(square((c.0 + p.0, c.1 + p.1), size)),
                a * (1. - DIMMED * others),
                &glyph(slot.glyph(), 52),
            );
        }
    }
    out[HUB_NODE] = image(Some(square(c, HUB_BOX)), a, "hub");
    Some(out)
}
/// The stroke's ink trail: segments from the press point, faint.
pub const TRAIL_COLOR: u32 = 0xeeecec59;
pub const TRAIL_WIDTH: f32 = 2.;

/// The tooltip's strip (drawn) and its two labels, one per line (spec
/// section 11.3): a fixed width, no text measured; a long translation may
/// clip, nothing overlaps. Each line [`TIP_LINE`] high, [`TIP_PAD`] inside
/// the strip on every side.
pub const TIP_WIDTH: f32 = 176.;
pub const TIP_LINE: f32 = 22.;
pub const TIP_PAD: f32 = 8.;
/// A label's width inside the strip.
pub const TIP_LABEL: f32 = TIP_WIDTH - 2. * TIP_PAD;
pub const TIP_FILL: u32 = 0x1c1a18ee;
pub const TIP_FRAME: u32 = 0x4b4a49ff;
/// The place word's colour (the mock's green, the go glyph's).
pub const TIP_PLACE: u32 = 0x5bd16eff;
/// The labels' font size.
pub const TIP_SIZE: f32 = 14.;
/// The tooltip's anchor: on the chosen slot's centre angle at the main
/// slots' open border; the strip sits [`TIP_SIDE`] beside it (on the right
/// for the slots right of the vertical and on it, mirrored on the left)
/// and [`TIP_UP`] above, as in the mock.
pub const TIP_AT: f32 = R_OPEN;
pub const TIP_SIDE: f32 = 14.;
pub const TIP_UP: f32 = 4.;
/// The tooltip: the strip's box and the two labels' top left corners
/// (screen pixels), beside the chosen slot outside the ring, kept on the
/// 1920 x 1080 layout. Superseded 2026-11-05 (1.7.2-dev7): beside the fan's
/// slot square, outward of its half. Superseded 2026-11-04 (dev18): dev17's
/// one line with widths estimated from the letters, which overlapped in
/// Chinese and Japanese.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    pub strip: (f32, f32, f32, f32),
    pub name: (f32, f32),
    pub place: Option<(f32, f32)>,
}
/// `place`: the slot reads a place (the second line).
pub fn tooltip(v: &View, place: bool) -> Option<Tip> {
    let shown = v.closing.and_then(|c| c.1).unwrap_or(v.selection);
    let n = shown.slot()?;
    let d = on_slot(n, TIP_AT);
    let p = (v.center.0 + d.0, v.center.1 + d.1);
    let lines = if place { 2. } else { 1. };
    let (w, height) = (TIP_WIDTH, TIP_PAD * 2. + TIP_LINE * lines);
    // Outward of the anchor; where that leaves the screen, its other side.
    let (right, left) = (p.0 + TIP_SIDE, p.0 - TIP_SIDE - w);
    let fits = |x: f32| x >= 0. && x + w <= 1920.;
    let (outward, inward) = if d.0 < -0.5 {
        (left, right)
    } else {
        (right, left)
    };
    let x = if fits(outward) { outward } else { inward };
    let x = x.clamp(0., 1920. - w);
    let y = (p.1 - TIP_UP).clamp(0., 1080. - height);
    Some(Tip {
        strip: (x, y, w, height),
        name: (x + TIP_PAD, y + TIP_PAD),
        place: place.then_some((x + TIP_PAD, y + TIP_PAD + TIP_LINE)),
    })
}

/// Every source a property string names is a generated picture (tests).
#[cfg(test)]
pub(crate) fn assert_generated(props: &str) {
    let record: serde_json::Value =
        serde_json::from_str(include_str!("../../../tools/records/ping-assets.json")).unwrap();
    for src in props.split("source: ").skip(1) {
        let name = src.split('"').nth(1).unwrap().rsplit('/').next().unwrap();
        let key = format!("ui/pings/{name}.png");
        assert!(record["files"].get(&key).is_some(), "{key}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_motion_fades_pulses_and_ends() {
        assert_eq!(faded(0xffd54aff, 0.5), 0xffd54a80);
        assert!((pulse(Duration::ZERO) - 1.).abs() < 1e-6);
        assert!((pulse(PULSE / 2) - 1.12).abs() < 1e-3);
        let t = Instant::now();
        let mut h = Hover::default();
        h.update(Selection::Slot(4), t);
        assert_eq!(h.slots[4], 1., "the first frame lands");
        h.update(Selection::Slot(0), t + HOVER / 2);
        assert!((h.slots[0] - 0.5).abs() < 0.01 && (h.slots[4] - 0.5).abs() < 0.01);
        h.update(Selection::Centre, t + HOVER * 2);
        assert!(h.slots.iter().all(|&v| v == 0.));
        assert_eq!(image(None, 1., "pin"), "visible: false;");
        assert!(image(Some((1., 2., 3., 4.)), 0.5, "pin").contains("color: #ffffff80;"));
    }
    fn view(sel: Selection, t: Instant) -> View {
        let mut hover = Hover::default();
        hover.update(sel, t);
        View {
            center: (960., 540.),
            selection: sel,
            hover,
            opened: t,
            closing: None,
            now: t + FADE_IN,
        }
    }
    #[test]
    fn every_node_names_a_generated_picture_and_a_closed_wheel_shows_nothing() {
        let t = Instant::now();
        // Up (Retreat) pointed at.
        let all = nodes(&view(Selection::Slot(6), t)).unwrap();
        all.iter().for_each(|p| assert_generated(p));
        assert_eq!(all[SLOT_NODE + 6], "visible: false;", "the normal one off");
        assert!(
            all[HOT_NODE + 6].contains("slot_up_hot") && all[HOT_NODE + 6].contains("#ffffffff")
        );
        assert!(
            all[SLOT_NODE].contains("slot_right\"") && all[HOT_NODE].contains("visible: false")
        );
        assert!(all[HUB_NODE].contains("\"asset/lt_direct_control/ui/pings/hub\""));
        // Each picture's box is centred on the wheel node's centre.
        assert!(all[SLOT_NODE].contains("x: 100.0px; y: 100.0px; width: 400.0px;"));
        // The glyphs: up's at 116 px above the centre, 1.12 x; the others
        // at half opacity, 52 px.
        let up = GLYPH * HOT_GLYPH;
        let at = format!(
            "x: {:.1}px; y: {:.1}px; width: {up:.1}px;",
            300. - up / 2.,
            300. - R_GLYPH - up / 2.
        );
        assert!(all[GLYPH_NODE + 6].contains(&at), "{}", all[GLYPH_NODE + 6]);
        assert!(
            all[GLYPH_NODE + 6].contains("glyph52_leave")
                && all[GLYPH_NODE + 6].contains("#ffffffff")
        );
        assert!(
            all[GLYPH_NODE + 1].contains("glyph52_allin")
                && all[GLYPH_NODE + 1].contains("#ffffff80")
        );
        assert!(
            all[GLYPH_NODE].contains("glyph52_coming") && all[GLYPH_NODE].contains("width: 52.0px")
        );
        // Nothing pointed at: every glyph full, every slot normal.
        let plain = nodes(&view(Selection::Centre, t)).unwrap();
        for n in 0..SLOTS {
            assert!(plain[GLYPH_NODE + n].contains("#ffffffff"), "{n}");
            assert!(plain[SLOT_NODE + n].contains(&slot_picture(n, false)));
            assert_eq!(plain[HOT_NODE + n], "visible: false;");
        }
        // The fire's pulse: the fired slot and its glyph scale together.
        let mut v = view(Selection::Slot(1), t);
        v.closing = Some((v.now, Some(Selection::Slot(1))));
        v.now += PULSE / 2;
        let fired = nodes(&v).unwrap();
        assert!(
            fired[HOT_NODE + 1].contains("width: 448.0px"),
            "{}",
            fired[HOT_NODE + 1]
        );
        assert!(
            fired[HOT_NODE].contains("visible: false")
                && fired[SLOT_NODE].contains("width: 400.0px")
        );
        let mut v = view(Selection::Centre, t);
        v.closing = Some((v.now, None));
        assert!(nodes(&v).is_some());
        v.now += CANCEL_FADE;
        assert!(nodes(&v).is_none());
    }
    /// The mock's check: every glyph square at its hot size inside its slot,
    /// clear of the ring's edges and of the gap by 3 and 2 px.
    #[test]
    fn every_glyph_fits_its_slot_at_hot_size() {
        for n in 0..SLOTS {
            let (cx, cy) = on_slot(n, R_GLYPH);
            let h = GLYPH / 2. * HOT_GLYPH;
            for (dx, dy) in [(-h, -h), (-h, h), (h, -h), (h, h)] {
                let (x, y) = (cx + dx, cy + dy);
                let r = x.hypot(y);
                assert!((R_IN + 3. ..=R_OUT - 3.).contains(&r), "slot {n} r {r}");
                for (b, side) in [
                    (gesture::angle(n) - 22.5, 1.),
                    (gesture::angle(n) + 22.5, -1.),
                ] {
                    let t = f32::to_radians(b);
                    let into = side * (y * t.cos() - x * t.sin());
                    assert!(into >= GAP / 2. + 2., "slot {n} edge {b}: {into}");
                }
            }
        }
    }
    #[test]
    fn the_pictures_geometry_is_the_drawings() {
        let record: serde_json::Value =
            serde_json::from_str(include_str!("../../../tools/records/ping-assets.json")).unwrap();
        let w = &record["wheel"];
        for (key, value) in [
            ("hub", gesture::HUB),
            ("gap", GAP),
            ("r_in", R_IN),
            ("r_out", R_OUT),
            ("r_open", R_OPEN),
            ("slot_box", SLOT_BOX),
            ("hub_box", HUB_BOX),
        ] {
            assert_eq!(w[key].as_f64(), Some(f64::from(value)), "{key}");
        }
        for n in 0..SLOTS {
            for hot in [false, true] {
                let size = &record["sizes"][slot_picture(n, hot)];
                assert_eq!(size[0].as_f64(), Some(f64::from(SLOT_BOX)), "{n}");
            }
        }
        assert_eq!(record["sizes"]["hub"][0].as_f64(), Some(f64::from(HUB_BOX)));
        const { assert!(SLOT_BOX * 1.12 <= NODE && R_OPEN + 2. <= SLOT_BOX / 2.) };
    }
    #[test]
    fn the_tooltip_sits_beside_the_chosen_slot_and_on_screen() {
        let t = Instant::now();
        // Up: right of the anchor 190 px above the centre, 4 px higher.
        let v = view(Selection::Slot(6), t);
        let tip = tooltip(&v, true).unwrap();
        assert_eq!(
            (tip.strip.0, tip.strip.1),
            (960. + TIP_SIDE, 540. - TIP_AT - TIP_UP)
        );
        // Two lines, one above the other, a fixed width: no words in.
        let place = tip.place.unwrap();
        assert_eq!((place.0, place.1 - tip.name.1), (tip.name.0, TIP_LINE));
        assert_eq!(tip.strip.2, TIP_WIDTH);
        assert_eq!(tooltip(&v, false).unwrap().strip.3, TIP_PAD * 2. + TIP_LINE);
        // Left: on the anchor's left, clear of the ring.
        let tip = tooltip(&view(Selection::Slot(4), t), false).unwrap();
        assert!(tip.strip.0 + tip.strip.2 <= 960. - TIP_AT);
        // Near the left edge: the other side; near the top: kept on screen.
        let mut v = view(Selection::Slot(4), t);
        v.center = (REACH_X, REACH_Y);
        let tip = tooltip(&v, true).unwrap();
        assert!(tip.strip.0 >= 0. && tip.strip.0 + tip.strip.2 <= 1920.);
        assert!(tip.strip.1 >= 0.);
        v.selection = Selection::Slot(6);
        assert!(tooltip(&v, true).unwrap().strip.1 >= 0.);
        // Nothing chosen: no tooltip; a fired slot keeps its tooltip.
        assert!(tooltip(&view(Selection::Centre, t), false).is_none());
        let mut v = view(Selection::Centre, t);
        v.closing = Some((v.now, Some(Selection::Slot(2))));
        assert!(tooltip(&v, false).is_some());
        const { assert!(REACH_X >= R_OUT && REACH_Y >= R_OUT) };
    }
}
