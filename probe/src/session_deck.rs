//! The spectating deck and the character select (1.7.9-dev5, dev6).
//!
//! While the AI plays your athlete (and while a match loads) the mod shows
//! one small deck in the game's own bottom row, right after its ten
//! portraits ([`Mode::Row`]): a raised yellow key with a gamepad and the
//! start key's cap (Take control), and the chosen athlete's face. Yellow
//! corner brackets frame that athlete's tile in the game's row. The start
//! panel, the Take control row, the swap column and the AI plate are gone
//! from those phases (the author: they were invasive and not seamless with
//! the game's spectator interface). Design: mockup 6
//! (`design/hud/spectate-mock-6-combined*.png`, local), Gemini's "hot-seat
//! deck" (the gamepad action, the brackets) with the arcade plate (a raised
//! key, the face, a pixel key cap).
//!
//! While a match waits for you ("Ask every match") the same family becomes
//! a character select at the bottom centre ([`Mode::Select`], dev6, mockup
//! 8): the yellow Start key, your five athletes' faces (the chosen one
//! raised and bracketed, the others dimmed), then a blue Watch key with an
//! eye and the release key's cap. The mod's Settings open only while you
//! control (they pause the match), so neither form has a gear.
//!
//! Motion (dev6): a key lifts 2 px on hover and sinks 2 px while held; a
//! click flashes it and four pixel sparks fly from its corners; a light
//! sweep crosses Start every 6 s; the brackets fly in from wide when the
//! chosen athlete changes; a hovered face lifts; the eye blinks on hover.
//!
//! Pixel art on the game's 2 px grid: every edge, line and offset here is a
//! whole even number of pixels. `build` is a pure function of [`DeckView`],
//! like the other drawn windows; `session_ui.rs` fills the view, times the
//! motion and handles the clicks.
use crate::draw_list::{Align, DrawList, Rect, TextStyle};
use crate::hud_look::{INK, PAPER, YELLOW};

/// The deck's height: the select's (mockup 8) and the row's (4 px less, so
/// it and its shadow fit under the game's row at the screen's bottom).
pub const H: f32 = 52.;
pub const H_ROW: f32 = 48.;
const CAP_W: f32 = 28.;
const CAP_TEXT: f32 = 13.;
/// A key: glyph (22 px) at 6, the cap at 44, 6 px after the cap.
const KEY_GLYPH: f32 = 44.;
/// A face tile (36, the portrait 32 inside), the tiles' step, the select's
/// gaps around the faces and at the deck's ends.
pub const TILE: f32 = 36.;
const STEP: f32 = 42.;
const GAP: f32 = 8.;
const END: f32 = 6.;
/// Above the game's bottom row; faces (tree nodes) above the deck's
/// drawing; the dimming and tooltip above the faces.
const Z: i32 = 1100;
pub const FACE_Z: i32 = 1106;

const PANEL_HI: u32 = 0x34312eff;
const PANEL_LO: u32 = 0x0f0e0dff;
const MUTE: u32 = 0x7d7a76ff;
const GREY: u32 = 0x424856ff;
const GREY_HI: u32 = 0x686f7dff;
const DIM: u32 = 0x0b0a095a;
const SHADE: u32 = 0x0b0a098c;
/// The light sweep's stripes: solid near-white (the yellow key's flash
/// colour). A see-through white over the yellow was drawn but not seen in
/// game (1.7.9-dev7's log; too little contrast on the brightest colour).
const SWEEP: u32 = 0xfffccdff;

/// A key's colours: face, lit edges, deep bottom edge, click flash.
#[derive(Clone, Copy)]
struct Palette {
    body: u32,
    hi: u32,
    deep: u32,
    flash: u32,
}
const YELLOW_KEY: Palette = Palette {
    body: YELLOW,
    hi: 0xfffaa8ff,
    deep: 0x786a00ff,
    flash: 0xfffccdff,
};
const BLUE_KEY: Palette = Palette {
    body: 0x5b73ffff,
    hi: 0x96a6ffff,
    deep: 0x26328cff,
    flash: 0xc4cdffff,
};
const GREY_KEY: Palette = Palette {
    body: GREY,
    hi: GREY_HI,
    deep: INK,
    flash: GREY,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// In the game's bottom row: the key and the face.
    #[default]
    Row,
    /// The character select at the bottom centre: Start, five faces, Watch.
    Select,
}

/// One key's state this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Key {
    /// The key's name on its cap.
    pub cap: String,
    /// Hovered: lifted 2 px, the tooltip shows.
    pub hot: bool,
    /// Held down: sunk 2 px.
    pub held: bool,
    /// Just clicked: the flash colour, and the sparks' flight (0..1).
    pub flash: bool,
    pub spark: Option<f32>,
    /// The light sweep (0..1 while it runs).
    pub sweep: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckView {
    pub shown: bool,
    pub mode: Mode,
    /// Row: the deck's top-left corner. Select: the bottom-centre point the
    /// deck stands on (`ingame` centre x, bottom y).
    pub at: (f32, f32),
    /// The match is loading: the key is grey with an hourglass.
    pub waiting: bool,
    pub start: Key,
    /// Select only.
    pub watch: Key,
    /// The eye: 0 open, 1 half, 2 shut.
    pub eye: u8,
    /// Select: how many faces, the chosen and the hovered one.
    pub faces: usize,
    pub chosen: Option<usize>,
    pub hover_face: Option<usize>,
    /// Row: the chosen athlete's tile in the game's row.
    pub tile: Option<Rect>,
    /// The brackets' distance out while flying in (px, even).
    pub spread: f32,
    /// Row: the chosen athlete is dead (the face dimmed).
    pub dead: bool,
    /// A tooltip and the x it starts at.
    pub tip: Option<(String, f32)>,
}

/// The cap's width for key `text`: whole even pixels.
pub fn cap_width(text: &str) -> f32 {
    let w = (crate::hud_style::width(text, CAP_TEXT) + 16.)
        .ceil()
        .max(CAP_W);
    w + w % 2.
}
fn key_width(cap: &str) -> f32 {
    KEY_GLYPH + cap_width(cap) + 6.
}
/// The deck's height, and the keys' and faces' inset from its top.
pub fn height(v: &DeckView) -> f32 {
    match v.mode {
        Mode::Row => H_ROW,
        Mode::Select => H,
    }
}
fn inset(v: &DeckView) -> f32 {
    (height(v) - 40.) / 2.
}
/// The deck's width.
pub fn width(v: &DeckView) -> f32 {
    match v.mode {
        Mode::Row => END + key_width(&v.start.cap) + GAP + TILE + END,
        Mode::Select => {
            END + key_width(&v.start.cap)
                + GAP
                + faces_width(v)
                + GAP
                + key_width(&v.watch.cap)
                + END
        }
    }
}
fn faces_width(v: &DeckView) -> f32 {
    let n = v.faces.clamp(1, 5) as f32;
    TILE + (n - 1.) * STEP
}
/// The deck's top-left corner.
pub fn origin(v: &DeckView) -> (f32, f32) {
    match v.mode {
        Mode::Row => v.at,
        Mode::Select => {
            let x = (v.at.0 - width(v) / 2.).round();
            (x - x.rem_euclid(2.), v.at.1 - 14. - H)
        }
    }
}
/// The Start (or Take control) key's well: where it is clicked.
pub fn start_rect(v: &DeckView) -> Rect {
    let (x, y) = origin(v);
    (x + END, y + inset(v), key_width(&v.start.cap), 40.)
}
/// The Watch key's well (Select).
pub fn watch_rect(v: &DeckView) -> Rect {
    let (x, y) = origin(v);
    let w = key_width(&v.watch.cap);
    (x + width(v) - END - w, y + inset(v), w, 40.)
}
/// Face `i`'s tile (Select), lifted when chosen (4) or hovered (2).
pub fn face_rect(v: &DeckView, i: usize) -> Rect {
    let (x, y) = origin(v);
    let lift = if v.chosen == Some(i) {
        4.
    } else if v.hover_face == Some(i) {
        2.
    } else {
        0.
    };
    (
        x + END + key_width(&v.start.cap) + GAP + i as f32 * STEP,
        y + inset(v) + 2. - lift,
        TILE,
        TILE,
    )
}
/// The Row deck's face tile.
pub fn row_face(v: &DeckView) -> Rect {
    let (x, y) = origin(v);
    (
        x + END + key_width(&v.start.cap) + GAP,
        y + inset(v) + 2.,
        TILE,
        TILE,
    )
}
/// A tooltip's width for `text`: whole even pixels.
pub fn tip_width(text: &str) -> f32 {
    let w = (crate::hud_style::width(text, 13.) + 22.).ceil();
    w + w % 2.
}
/// The deck's footprint with its shadow, and the tooltip's.
pub fn bounds(v: &DeckView) -> [Rect; 2] {
    let (x, y) = origin(v);
    let tip = v.tip.as_ref().map_or((0., 0., 0., 0.), |(t, tx)| {
        (*tx, y - 34., tip_width(t), 30.)
    });
    [(x, y - 6., width(v) + 4., height(v) + 10.), tip]
}

/// A rectangle with its corners cut by `n` px: two rectangles.
fn cut(list: &mut DrawList, (x, y, w, h): Rect, n: f32, z: i32, color: u32) {
    list.rect((x + n, y, w - 2. * n, h), z, 0., color);
    list.rect((x, y + n, w, h - 2. * n), z, 0., color);
}

/// A raised key in its well (40 px): the body lifts 2 on hover, sinks 2
/// while held or just clicked; lit top and left, a deep bottom edge; the
/// glyph at 6 and the cap at 44.
fn key(list: &mut DrawList, (x, y, w, _): Rect, k: &Key, p: Palette, glyph: &'static str) {
    list.rect((x, y, w, 40.), Z + 3, 0., INK);
    let down = k.held || k.flash;
    let lift = if down {
        2.
    } else if k.hot {
        -2.
    } else {
        0.
    };
    let top = y + 2. + lift;
    list.rect(
        (x, top, w, 34.),
        Z + 4,
        0.,
        if k.flash { p.flash } else { p.body },
    );
    if !down {
        list.rect((x, top, w, 2.), Z + 5, 0., p.hi);
        list.rect((x, top, 2., 34.), Z + 5, 0., p.hi);
    }
    list.rect((x, top + 30., w, 4.), Z + 5, 0., p.deep);
    if let Some(t) = k.sweep.filter(|_| !down) {
        // A slanted band of light crossing the key, clipped to it.
        let band = x - 16. + (t * (w + 32.) / 2.).round() * 2.;
        for i in 0..7 {
            let sx = (band + (6 - i) as f32 * 2.).max(x);
            let ex = (band + (6 - i) as f32 * 2. + 10.).min(x + w);
            if ex > sx {
                list.rect(
                    (sx, top + 2. + 4. * i as f32, ex - sx, 4.),
                    Z + 6,
                    0.,
                    SWEEP,
                );
            }
        }
    }
    list.sprite(glyph, (x + 6., top + 10.), Z + 7, true);
    let cw = cap_width(&k.cap);
    let cx = x + KEY_GLYPH;
    list.rect((cx, top + 4., cw, 26.), Z + 7, 0., INK);
    let grey = p.body == GREY;
    list.rect(
        (cx + 2., top + 6., cw - 4., 20.),
        Z + 8,
        0.,
        if grey { MUTE } else { PAPER },
    );
    list.rect(
        (cx + 2., top + 26., cw - 4., 2.),
        Z + 8,
        0.,
        if grey { GREY } else { MUTE },
    );
    list.text(
        &k.cap,
        (cx + 2., top + 6., cw - 4., 20.),
        Z + 9,
        TextStyle::numeric(CAP_TEXT, Align::Center),
        INK,
    );
    // Four pixel sparks flying out of the key's corners.
    if let Some(t) = k.spark {
        let reach = (2. + 5. * t.clamp(0., 1.)).round() * 2.;
        for (sx, sy, dx, dy) in [
            (x, top, -1., -1.),
            (x + w, top, 1., -1.),
            (x, top + 34., -1., 1.),
            (x + w, top + 34., 1., 1.),
        ] {
            list.rect(
                (sx + dx * reach - 2., sy + dy * reach - 2., 4., 4.),
                Z + 9,
                0.,
                p.hi,
            );
        }
    }
}

/// Corner brackets around a tile, with a notch at the top; `spread` px
/// further out while flying in.
fn brackets(list: &mut DrawList, (tx, ty, tw, th): Rect, spread: f32, color: u32) {
    let s = 3. + spread;
    let (bx, by, bw, bh) = (tx - s, ty - s, tw + 2. * s, th + 2. * s);
    let (l, t) = (10., 2.);
    for (cx, cy, dx, dy) in [
        (bx, by, 1., 1.),
        (bx + bw, by, -1., 1.),
        (bx, by + bh, 1., -1.),
        (bx + bw, by + bh, -1., -1.),
    ] {
        let hx = if dx > 0. { cx } else { cx - l };
        let hy = if dy > 0. { cy } else { cy - t };
        list.rect((hx, hy, l, t), Z + 9, 0., color);
        let vx = if dx > 0. { cx } else { cx - t };
        let vy = if dy > 0. { cy } else { cy - l };
        list.rect((vx, vy, t, l), Z + 9, 0., color);
    }
    let mid = bx + bw / 2.;
    list.rect((mid - 5., by, 10., 2.), Z + 9, 0., color);
    list.rect((mid - 1., by + 2., 2., 2.), Z + 9, 0., color);
}

pub fn build(v: &DeckView, list: &mut DrawList) {
    if !v.shown {
        return;
    }
    let (x, y) = origin(v);
    let w = width(v);
    let h = height(v);
    let grey = v.waiting;
    // Start lights the deck's edge; the blue Watch key stands on its own.
    let lit = v.start.hot || v.start.held;
    let edge = if grey {
        GREY_HI
    } else if lit {
        YELLOW
    } else {
        PAPER
    };
    // The deck: hard shadow, light edge, panel, a lit top and a shaded bottom.
    cut(list, (x + 4., y + 4., w, h), 4., Z, INK);
    cut(list, (x, y, w, h), 4., Z + 1, edge);
    cut(
        list,
        (x + 2., y + 2., w - 4., h - 4.),
        2.,
        Z + 2,
        crate::hud_look::panel(),
    );
    list.rect((x + 4., y + 2., w - 8., 2.), Z + 3, 0., PANEL_HI);
    list.rect((x + 4., y + h - 4., w - 8., 2.), Z + 3, 0., PANEL_LO);
    let start = start_rect(v);
    if grey {
        key(
            list,
            start,
            &v.start,
            GREY_KEY,
            "asset/lt_direct_control/ui/deck_hourglass",
        );
    } else {
        key(
            list,
            start,
            &v.start,
            YELLOW_KEY,
            "asset/lt_direct_control/ui/deck_pad_ink",
        );
    }
    match v.mode {
        Mode::Row => {
            // The face's well (the portrait is the tree node `deck_face`).
            let (fx, fy, fw, fh) = row_face(v);
            list.rect((fx, fy, fw, fh), Z + 3, 0., INK);
            list.rect((fx + 2., fy + 2., 32., 32.), Z + 4, 0., 0x242834ff);
            if v.dead {
                list.rect((fx + 2., fy + 2., 32., 32.), FACE_Z + 1, 0., SHADE);
            }
            if let Some(tile) = v.tile {
                brackets(list, tile, v.spread, if grey { GREY_HI } else { YELLOW });
            }
        }
        Mode::Select => {
            for i in 0..v.faces.min(5) {
                let (fx, fy, fw, fh) = face_rect(v, i);
                list.rect((fx, fy, fw, fh), Z + 3, 0., INK);
                list.rect((fx + 2., fy + 2., 32., 32.), Z + 4, 0., 0x242834ff);
                if v.chosen == Some(i) {
                    brackets(list, (fx, fy, fw, fh), v.spread, YELLOW);
                } else if v.hover_face == Some(i) {
                    list.rect((fx, fy, fw, 2.), FACE_Z + 1, 0., PAPER);
                } else {
                    list.rect((fx + 2., fy + 2., 32., 32.), FACE_Z + 1, 0., DIM);
                }
            }
            let eye = match v.eye {
                1 => "asset/lt_direct_control/ui/deck_eye_half",
                2 => "asset/lt_direct_control/ui/deck_eye_shut",
                _ => "asset/lt_direct_control/ui/deck_eye",
            };
            key(list, watch_rect(v), &v.watch, BLUE_KEY, eye);
        }
    }
    // The tooltip above the deck: a light edge, a yellow top line.
    if let Some((tip, tx)) = &v.tip {
        let tw = tip_width(tip);
        let (px, py) = (*tx, y - 34.);
        list.rect((px, py, tw, 30.), Z + 10, 0., PAPER);
        list.rect(
            (px + 2., py + 2., tw - 4., 26.),
            Z + 11,
            0.,
            crate::hud_look::panel(),
        );
        list.rect((px + 2., py + 2., tw - 4., 2.), Z + 12, 0., YELLOW);
        list.text(
            tip,
            (px + 11., py + 4., tw - 13., 24.),
            Z + 12,
            TextStyle::medium(13., Align::Start),
            PAPER,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(cap: &str) -> DeckView {
        DeckView {
            shown: true,
            at: (432., 1028.),
            start: Key {
                cap: cap.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    fn select() -> DeckView {
        DeckView {
            shown: true,
            mode: Mode::Select,
            at: (960., 1080.),
            start: Key {
                cap: "O".into(),
                ..Default::default()
            },
            watch: Key {
                cap: "F12".into(),
                ..Default::default()
            },
            faces: 5,
            chosen: Some(0),
            ..Default::default()
        }
    }
    #[test]
    fn the_row_deck_fits_the_game_rows_gap_and_grows_with_a_long_key() {
        let v = row("O");
        let [deck, _] = bounds(&v);
        // The gap ends at the game's info toggle, x ~ 612 at 1920 x 1080.
        assert!(deck.0 + deck.2 <= 612.5, "{deck:?}");
        // Centred on the row (y 1035, 36 tall) but its shadow inside the
        // screen: session_ui places it no lower than 1080 - H_ROW - 4.
        assert!(deck.1 + deck.3 <= 1080., "{deck:?}");
        for v in [row("O"), row("F11")] {
            let (_, y) = origin(&v);
            let centre = |(_, ry, _, rh): Rect| ry + rh / 2.;
            assert_eq!(centre(start_rect(&v)), y + H_ROW / 2.);
            assert_eq!(centre(row_face(&v)), y + H_ROW / 2.);
        }
        assert!(row_face(&row("Ctrl+Home")).0 > row_face(&v).0);
    }
    #[test]
    fn everything_sits_on_the_two_pixel_grid_and_the_select_is_symmetric() {
        for v in [row("O"), row("F11"), select()] {
            let (x, y) = origin(&v);
            let mut rects = vec![start_rect(&v), (x, y, width(&v), height(&v))];
            if v.mode == Mode::Select {
                rects.push(watch_rect(&v));
                rects.extend((0..5).map(|i| face_rect(&v, i)));
            } else {
                rects.push(row_face(&v));
            }
            for (rx, ry, rw, rh) in rects {
                for n in [rx, ry, rw, rh] {
                    assert_eq!(n % 2., 0., "{n} in {:?}", v.mode);
                }
            }
        }
        // The same gap before the faces as after them, the deck centred.
        let v = select();
        let (s, w) = (start_rect(&v), watch_rect(&v));
        let (first, last) = (face_rect(&v, 1), face_rect(&v, 4));
        assert_eq!(first.0 - STEP - (s.0 + s.2), GAP);
        assert_eq!(w.0 - (last.0 + last.2), GAP);
        let (x, _) = origin(&v);
        assert!((x + width(&v) / 2. - 960.).abs() <= 1.);
        // Faces and keys are centred in the deck's height.
        let (_, y) = origin(&v);
        let centre = |(_, ry, _, rh): Rect| ry + rh / 2.;
        assert_eq!(centre(face_rect(&v, 3)), y + H / 2.);
        assert_eq!(centre(s), y + H / 2.);
    }
    #[test]
    fn every_drawn_image_is_shipped() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut list = DrawList::default();
        let mut views = vec![row("O"), select()];
        let mut loading = row("O");
        loading.waiting = true;
        views.push(loading);
        for eye in 0..3 {
            let mut v = select();
            v.eye = eye;
            views.push(v);
        }
        for v in views {
            list.clear();
            build(&v, &mut list);
            for cmd in list.commands() {
                if let crate::draw_list::Cmd::Sprite { asset, .. } = cmd {
                    let name = asset.trim_start_matches("asset/lt_direct_control/");
                    assert!(root.join(format!("{name}.png")).is_file(), "{name}");
                }
            }
        }
    }
}
