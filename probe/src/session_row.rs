//! The in-match button row (1.7.9-dev9; design
//! `design/hud/row-locked/LOCKED.md`, local: mockup 10, Gemini's "Neon"
//! base with the blue AI key and Swap in the row).
//!
//! One panel at the bottom left in the deck's family: five raised keys side
//! by side in one dark well (Pause, Return control to AI, Camera, Swap,
//! Settings), a divider, then the vision choice as three keys in a second
//! well. Ink keys for everyday tools; the blue key (a robot head) hands
//! control to the AI; yellow only for the one thing to press now (Resume
//! while paused, Swap while its column is open). On/off keys stay down
//! (a locked camera, an open column). The chosen vision key is paper with
//! brackets in its team's colour. Tooltips name the action with the key
//! as a cap.
//!
//! Motion: a key lifts 2 px on hover and sinks 2 px while held; a click
//! flashes its rim for 80 ms and sends four sparks for 160 ms; the vision
//! brackets fly in from 10 px out over 150 ms; the swap column appears at
//! once. `build` is a pure function of [`RowView`]; `session_ui.rs` fills
//! the view, times the motion and handles the clicks.
use crate::draw_list::{Align, DrawList, Rect, TextStyle};
use crate::hud_look::{INK, PAPER, YELLOW};

/// The panel: 52 px tall, its bottom on the island's line (screen y 1070).
pub const H: f32 = 52.;
const KEY: f32 = 36.;
const PITCH: f32 = 38.;
const Z: i32 = 1100;
const PANEL: u32 = 0x1c1a18ff;
const HI: u32 = 0x34312eff;
const LO: u32 = 0x0f0e0dff;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Pause,
    Ai,
    Camera,
    Swap,
    Settings,
    /// Own team, the other team, all.
    Vision(usize),
    /// A tile of the open swap column, by lane.
    Lane(usize),
}
const ACTIONS: [Control; 5] = [
    Control::Pause,
    Control::Ai,
    Control::Camera,
    Control::Swap,
    Control::Settings,
];

/// One tile of the swap column.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SwapTile {
    pub lane: usize,
    /// The athlete you control.
    pub chosen: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowView {
    pub shown: bool,
    /// The panel's top-left corner on screen.
    pub at: (f32, f32),
    pub paused: bool,
    pub camera_locked: bool,
    /// The vision chosen: 0 own, 1 other, 2 all.
    pub vision: usize,
    /// The vision brackets' distance out while flying in (even px).
    pub spread: f32,
    /// The swap column's tiles (open when not empty), top to bottom.
    pub swap: Vec<SwapTile>,
    pub hover: Option<Control>,
    pub held: Option<Control>,
    /// The last click and how far through its 160 ms (0..1).
    pub click: Option<(Control, f32)>,
    /// The tooltip: lines of text and key caps, at the hovered control.
    pub tip: Option<Vec<Vec<TipPart>>>,
}
/// A piece of a tooltip line.
#[derive(Clone, Debug, PartialEq)]
pub enum TipPart {
    Text(String),
    Cap(String),
}

/// The panel's width.
pub fn width() -> f32 {
    let (vx, vw) = vision_well();
    vx + vw + 6.
}
fn action_well() -> (f32, f32) {
    (6., 2. + ACTIONS.len() as f32 * PITCH)
}
fn divider() -> f32 {
    let (ax, aw) = action_well();
    ax + aw + 4.
}
fn vision_well() -> (f32, f32) {
    (divider() + 8., 2. + 3. * PITCH)
}
/// A key's well slot (36 x 40) relative to the panel.
fn slot(c: Control) -> Option<Rect> {
    let x = match c {
        Control::Vision(i) if i < 3 => vision_well().0 + 2. + i as f32 * PITCH,
        Control::Lane(_) | Control::Vision(_) => return None,
        _ => action_well().0 + 2. + ACTIONS.iter().position(|a| *a == c)? as f32 * PITCH,
    };
    Some((x, 6., KEY, 40.))
}
/// The swap column's frame relative to the panel, for `n` tiles.
fn column(n: usize) -> Rect {
    let (sx, _, _, _) = slot(Control::Swap).unwrap();
    let h = 8. + n as f32 * 40.;
    (sx - 6., -8. - h, 48., h)
}
/// A tile of the swap column (36 x 36), relative to the panel.
fn tile(n: usize, i: usize) -> Rect {
    let (cx, cy, _, _) = column(n);
    (cx + 6., cy + 4. + i as f32 * 40., 36., 36.)
}
/// A control's rectangle on screen (where it is clicked).
pub fn rect(v: &RowView, c: Control) -> Option<Rect> {
    let (x, y, w, h) = match c {
        Control::Lane(lane) => {
            let i = v.swap.iter().position(|t| t.lane == lane)?;
            tile(v.swap.len(), i)
        }
        _ => slot(c)?,
    };
    Some((v.at.0 + x, v.at.1 + y, w, h))
}
/// The control under `p`.
pub fn control_at(v: &RowView, p: (f32, f32)) -> Option<Control> {
    let inside = |(x, y, w, h): Rect| p.0 >= x && p.0 < x + w && p.1 >= y && p.1 < y + h;
    let lanes = v.swap.iter().map(|t| Control::Lane(t.lane));
    ACTIONS
        .into_iter()
        .chain((0..3).map(Control::Vision))
        .chain(lanes)
        .find(|c| rect(v, *c).is_some_and(inside))
}
/// What the row covers on screen: the panel with its shadow, and the open
/// column.
pub fn bounds(v: &RowView) -> [Rect; 2] {
    let (x, y) = v.at;
    let col = if v.swap.is_empty() {
        (0., 0., 0., 0.)
    } else {
        let (cx, cy, cw, ch) = column(v.swap.len());
        (x + cx, y + cy, cw + 4., ch + 4.)
    };
    [(x, y, width() + 4., H + 4.), col]
}
/// The swap column's portraits on screen (32 x 32, inside each tile), for
/// the tree nodes `session_ui` places.
pub fn portrait(v: &RowView, i: usize) -> (f32, f32) {
    let (x, y, _, _) = tile(v.swap.len(), i);
    (v.at.0 + x + 2., v.at.1 + y + 2.)
}

/// A key's colours: face, lit top and left edge, bottom edge.
#[derive(Clone, Copy)]
struct Palette {
    face: u32,
    edge: u32,
    bottom: u32,
}
const INK_KEY: Palette = Palette {
    face: 0x2c2926ff,
    edge: 0x4a4540ff,
    bottom: 0x171513ff,
};
const INK_HOVER: Palette = Palette {
    face: 0x3c3834ff,
    edge: PAPER,
    bottom: 0x1c1a18ff,
};
const INK_HELD: Palette = Palette {
    face: 0x22201dff,
    edge: 0x34312eff,
    bottom: 0x121110ff,
};
const YELLOW_KEY: Palette = Palette {
    face: YELLOW,
    edge: 0xfffaa8ff,
    bottom: 0x786a00ff,
};
const BLUE_KEY: Palette = Palette {
    face: 0x5b73ffff,
    edge: 0x96a6ffff,
    bottom: 0x26328cff,
};
const BLUE_HOVER: Palette = Palette {
    face: 0x6e84ffff,
    edge: PAPER,
    bottom: 0x26328cff,
};
const VISION_OFF: Palette = Palette {
    face: 0x252220ff,
    edge: 0x3a3632ff,
    bottom: 0x141210ff,
};
const VISION_ON: Palette = Palette {
    face: PAPER,
    edge: 0xffffffff,
    bottom: 0x7d7a76ff,
};
/// The teams' marks and the chosen vision's brackets: own, other, all.
const TEAM: [u32; 3] = [0x53b8e4ff, 0xff642eff, PAPER];

/// An icon's asset path (the draw list keeps static names).
fn ui(name: &str) -> &'static str {
    match name {
        "row_pause_idle" => "asset/lt_direct_control/ui/row_pause_idle",
        "row_pause_paper" => "asset/lt_direct_control/ui/row_pause_paper",
        "row_resume_ink" => "asset/lt_direct_control/ui/row_resume_ink",
        "row_camera_idle" => "asset/lt_direct_control/ui/row_camera_idle",
        "row_camera_paper" => "asset/lt_direct_control/ui/row_camera_paper",
        "row_camera_yellow" => "asset/lt_direct_control/ui/row_camera_yellow",
        "row_swap_idle" => "asset/lt_direct_control/ui/row_swap_idle",
        "row_swap_paper" => "asset/lt_direct_control/ui/row_swap_paper",
        "row_swap_ink" => "asset/lt_direct_control/ui/row_swap_ink",
        "row_settings_idle" => "asset/lt_direct_control/ui/row_settings_idle",
        "row_settings_paper" => "asset/lt_direct_control/ui/row_settings_paper",
        "row_eye_off" => "asset/lt_direct_control/ui/row_eye_off",
        "row_eye_paper" => "asset/lt_direct_control/ui/row_eye_paper",
        "row_eye_ink" => "asset/lt_direct_control/ui/row_eye_ink",
        "row_robot_paper" => "asset/lt_direct_control/ui/row_robot_paper",
        _ => "asset/lt_direct_control/ui/row_robot_paper",
    }
}
/// An icon's size on screen (its art at 2 px a pixel).
fn icon_size(name: &str) -> (f32, f32) {
    match name {
        n if n.starts_with("row_pause") => (18., 18.),
        n if n.starts_with("row_resume") => (20., 18.),
        n if n.starts_with("row_camera") => (22., 18.),
        n if n.starts_with("row_swap") => (22., 20.),
        n if n.starts_with("row_settings") => (22., 22.),
        n if n.starts_with("row_eye") => (22., 14.),
        // The robot head (Return control to AI).
        _ => (22., 18.),
    }
}

/// A raised key in its slot: lifted 2 px on hover, sunk 2 px while held or
/// latched; the icon centred on its face. Returns the face's top.
#[allow(clippy::too_many_arguments)]
fn key(
    list: &mut DrawList,
    (x, y, w, _): Rect,
    p: Palette,
    lift: f32,
    edge: Option<u32>,
    icon: &str,
    z: i32,
) -> f32 {
    let top = y + 2. + lift;
    let h = if lift > 0. { 34. } else { 36. };
    list.rect((x, top, w, h), z, 0., p.face);
    let edge = edge.unwrap_or(p.edge);
    list.rect((x, top, w, 2.), z + 1, 0., edge);
    list.rect((x, top, 2., h), z + 1, 0., edge);
    list.rect((x, top + h - 4., w, 4.), z + 1, 0., p.bottom);
    let (iw, ih) = icon_size(icon);
    let ix = x + ((w - iw) / 4.).floor() * 2.;
    let iy = top + ((h - 4. - ih) / 4.).floor() * 2.;
    list.sprite(ui(icon), (ix, iy), z + 2, true);
    top
}
/// Corner brackets around a key (2 px thick, 8 px arms), `spread` further
/// out while flying in.
fn brackets(list: &mut DrawList, (x, y, w, h): Rect, spread: f32, color: u32, z: i32) {
    let s = 2. + spread;
    let (bx, by, bw, bh) = (x - s, y - s, w + 2. * s, h + 2. * s);
    for (cx, cy, dx, dy) in [
        (bx, by, 1., 1.),
        (bx + bw, by, -1., 1.),
        (bx, by + bh, 1., -1.),
        (bx + bw, by + bh, -1., -1.),
    ] {
        let hx = if dx > 0. { cx } else { cx - 8. };
        let hy = if dy > 0. { cy } else { cy - 2. };
        list.rect((hx, hy, 8., 2.), z, 0., color);
        let vx = if dx > 0. { cx } else { cx - 2. };
        let vy = if dy > 0. { cy } else { cy - 8. };
        list.rect((vx, vy, 2., 8.), z, 0., color);
    }
}
/// Four pixel sparks flying out of a key's corners (`t` 0..1).
fn sparks(list: &mut DrawList, (x, y, w, h): Rect, t: f32, color: u32, z: i32) {
    let reach = (2. + 5. * t.clamp(0., 1.)).round() * 2.;
    for (sx, sy, dx, dy) in [
        (x, y, -1., -1.),
        (x + w, y, 1., -1.),
        (x, y + h, -1., 1.),
        (x + w, y + h, 1., 1.),
    ] {
        list.rect(
            (sx + dx * reach - 2., sy + dy * reach - 2., 4., 4.),
            z,
            0.,
            color,
        );
    }
}
fn cut(list: &mut DrawList, (x, y, w, h): Rect, n: f32, z: i32, color: u32) {
    list.rect((x + n, y, w - 2. * n, h), z, 0., color);
    list.rect((x, y + n, w, h - 2. * n), z, 0., color);
}
/// A tooltip's box width.
fn tip_layout(lines: &[Vec<TipPart>]) -> f32 {
    let widths: Vec<f32> = lines
        .iter()
        .map(|line| {
            line.iter()
                .map(|p| match p {
                    TipPart::Text(t) => crate::hud_style::width(t, 13.).ceil(),
                    TipPart::Cap(k) => cap_width(k) + 6.,
                })
                .sum()
        })
        .collect();
    let w = widths.iter().copied().fold(0., f32::max) + 22.;
    (w / 2.).ceil() * 2.
}
fn cap_width(key: &str) -> f32 {
    let w = (crate::hud_style::width(key, 12.) + 10.).ceil().max(18.);
    w + w % 2.
}

/// The three vision keys: the chosen one lit and bracketed in its team's
/// colour.
fn vision_keys(v: &RowView, list: &mut DrawList, (x, y): (f32, f32)) {
    for (i, team) in TEAM.iter().enumerate() {
        let (sx, sy, sw, sh) = slot(Control::Vision(i)).unwrap();
        let r = (x + sx, y + sy, sw, sh);
        let chosen = v.vision == i;
        let hot = v.hover == Some(Control::Vision(i));
        let (palette, icon, lift) = if chosen {
            (VISION_ON, "row_eye_ink", 0.)
        } else if hot {
            (INK_HOVER, "row_eye_paper", -2.)
        } else {
            (VISION_OFF, "row_eye_off", 0.)
        };
        let top = key(list, r, palette, lift, None, icon, Z + 1);
        if i < 2 {
            list.rect((r.0 + 4., top + 6., 2., 20.), Z + 4, 0., *team);
        }
        if chosen {
            brackets(list, (r.0, top, KEY, 36.), v.spread, *team, Z + 5);
        }
    }
}

/// The swap column above its key (while open): the athlete you control
/// bracketed, the others dimmed (the portraits are tree nodes between).
fn swap_column(v: &RowView, list: &mut DrawList, (x, y): (f32, f32), swap_open: bool) {
    // The swap column above its key: the athlete you control bracketed,
    // the others dimmed (the portraits are tree nodes between).
    if swap_open {
        let (cx, cy, cw, ch) = column(v.swap.len());
        let c = (x + cx, y + cy, cw, ch);
        cut(list, (c.0 + 4., c.1 + 4., c.2, c.3), 4., Z - 3, INK);
        cut(list, c, 4., Z - 2, PAPER);
        cut(
            list,
            (c.0 + 2., c.1 + 2., c.2 - 4., c.3 - 4.),
            2.,
            Z - 1,
            PANEL,
        );
        for (i, t) in v.swap.iter().enumerate() {
            let (tx, ty, tw, th) = tile(v.swap.len(), i);
            let r = (x + tx, y + ty, tw, th);
            list.rect(r, Z, 0., INK);
            let hot = v.hover == Some(Control::Lane(t.lane));
            if t.chosen {
                brackets(list, r, 0., YELLOW, Z + 9);
            } else if hot {
                list.rect((r.0, r.1, tw, 2.), Z + 9, 0., PAPER);
            } else {
                // Above the portrait nodes (z 1104).
                list.rect((r.0 + 2., r.1 + 2., 32., 32.), Z + 8, 0., 0x0b0a095a);
            }
        }
    }
}

/// The tooltip: the deck's box, left-aligned to the hovered control, its
/// text with key caps.
fn tooltip(v: &RowView, list: &mut DrawList, (x, y): (f32, f32)) {
    // The tooltip: the deck's box, left-aligned to the hovered control.
    if let (Some(lines), Some(c)) = (&v.tip, v.hover) {
        let (cx, cy, _, _) = rect(v, c).unwrap_or((x, y, 0., 0.));
        let tw = tip_layout(lines);
        let th = 10. + 22. * lines.len() as f32;
        let top = cy.min(y) - 8. - th;
        let left = cx.min(1920. - tw - 8.).max(0.);
        list.rect((left + 4., top + 4., tw, th), Z + 20, 0., INK);
        list.rect((left, top, tw, th), Z + 21, 0., PAPER);
        list.rect((left + 2., top + 2., tw - 4., th - 4.), Z + 22, 0., PANEL);
        list.rect((left + 2., top + 2., tw - 4., 2.), Z + 23, 0., YELLOW);
        for (n, line) in lines.iter().enumerate() {
            let ly = top + 6. + 22. * n as f32;
            let ink = if n == 0 { PAPER } else { 0xa8a29eff };
            let mut lx = left + 11.;
            for part in line {
                match part {
                    TipPart::Text(t) => {
                        let tw = crate::hud_style::width(t, 13.).ceil();
                        list.text(
                            t,
                            (lx, ly, tw + 4., 20.),
                            Z + 23,
                            TextStyle::medium(13., Align::Start),
                            ink,
                        );
                        lx += tw;
                    }
                    TipPart::Cap(k) => {
                        let w = cap_width(k);
                        lx += 3.;
                        list.rect((lx, ly + 2., w, 16.), Z + 23, 0., PAPER);
                        list.rect((lx, ly + 16., w, 2.), Z + 24, 0., 0x7d7a76ff);
                        list.text(
                            k,
                            (lx, ly + 2., w, 14.),
                            Z + 24,
                            TextStyle::numeric(12., Align::Center),
                            INK,
                        );
                        lx += w + 3.;
                    }
                }
            }
        }
    }
}

pub fn build(v: &RowView, list: &mut DrawList) {
    if !v.shown {
        return;
    }
    let (x, y) = v.at;
    let w = width();
    // The panel: hard shadow, paper edge, panel, a lit top and a dark bottom.
    cut(list, (x + 4., y + 4., w, H), 4., Z - 3, INK);
    cut(list, (x, y, w, H), 4., Z - 2, PAPER);
    cut(list, (x + 2., y + 2., w - 4., H - 4.), 2., Z - 1, PANEL);
    list.rect((x + 4., y + 2., w - 8., 2.), Z, 0., HI);
    list.rect((x + 4., y + H - 4., w - 8., 2.), Z, 0., LO);
    let (ax, aw) = action_well();
    list.rect((x + ax, y + 6., aw, 40.), Z, 0., INK);
    let d = divider();
    list.rect((x + d, y + 10., 2., H - 20.), Z, 0., HI);
    list.rect((x + d + 2., y + 10., 2., H - 20.), Z, 0., INK);
    let (vx, vw) = vision_well();
    list.rect((x + vx, y + 6., vw, 40.), Z, 0., INK);
    let swap_open = !v.swap.is_empty();
    for c in ACTIONS {
        let (sx, sy, sw, sh) = slot(c).unwrap();
        let r = (x + sx, y + sy, sw, sh);
        let hot = v.hover == Some(c);
        let held = v.held == Some(c);
        let flash = v.click.is_some_and(|(k, t)| k == c && t < 0.5);
        let latched = match c {
            Control::Camera => v.camera_locked,
            Control::Swap => swap_open,
            _ => false,
        };
        let lift = if held || flash || latched && !hot {
            2.
        } else if hot {
            -2.
        } else {
            0.
        };
        let ink_state = if held || flash {
            INK_HELD
        } else if hot {
            INK_HOVER
        } else {
            INK_KEY
        };
        let (palette, icon, edge) = match c {
            Control::Pause if v.paused => (YELLOW_KEY, "row_resume_ink", None),
            Control::Pause => (
                ink_state,
                if hot || held {
                    "row_pause_paper"
                } else {
                    "row_pause_idle"
                },
                None,
            ),
            Control::Ai => (
                if hot { BLUE_HOVER } else { BLUE_KEY },
                "row_robot_paper",
                None,
            ),
            Control::Camera if v.camera_locked => (INK_KEY, "row_camera_yellow", Some(YELLOW)),
            Control::Camera => (
                ink_state,
                if hot || held {
                    "row_camera_paper"
                } else {
                    "row_camera_idle"
                },
                None,
            ),
            Control::Swap if swap_open => (YELLOW_KEY, "row_swap_ink", None),
            Control::Swap => (
                ink_state,
                if hot || held {
                    "row_swap_paper"
                } else {
                    "row_swap_idle"
                },
                None,
            ),
            _ => (
                ink_state,
                if hot || held {
                    "row_settings_paper"
                } else {
                    "row_settings_idle"
                },
                None,
            ),
        };
        let top = key(list, r, palette, lift, edge, icon, Z + 1);
        if c == Control::Camera && v.camera_locked {
            list.rect((r.0 + KEY - 10., top + 4., 6., 6.), Z + 4, 0., YELLOW);
        }
        if let Some((_, t)) = v.click.filter(|(k, _)| *k == c) {
            if t < 0.5 {
                // The rim flash (80 ms of the 160).
                let face = (r.0, top, KEY, 34.);
                for e in [
                    (face.0, face.1, KEY, 2.),
                    (face.0, face.1 + 32., KEY, 2.),
                    (face.0, face.1, 2., 34.),
                    (face.0 + KEY - 2., face.1, 2., 34.),
                ] {
                    list.rect(e, Z + 4, 0., PAPER);
                }
            }
            let spark = match c {
                Control::Ai => BLUE_KEY.edge,
                Control::Pause if v.paused => YELLOW_KEY.edge,
                _ => PAPER,
            };
            sparks(list, r, t, spark, Z + 5);
        }
    }
    vision_keys(v, list, (x, y));
    swap_column(v, list, (x, y), swap_open);
    tooltip(v, list, (x, y));
}

/// A translated tooltip string split into text and key caps: each
/// `{name}` becomes the cap of the matching key (none when it is unbound),
/// and a " · " before a cap is dropped (the cap stands for it).
pub fn tip_parts(text: &str, keys: &[(&str, &str)]) -> Vec<Vec<TipPart>> {
    text.lines()
        .map(|line| {
            let mut parts = Vec::new();
            let mut rest = line;
            while let Some(open) = rest.find('{') {
                let Some(close) = rest[open..].find('}') else {
                    break;
                };
                let name = &rest[open + 1..open + close];
                let before = rest[..open].trim_end_matches([' ', '·']);
                let key = keys.iter().find(|(k, _)| *k == name).map(|(_, v)| *v);
                if !before.is_empty() {
                    parts.push(TipPart::Text(before.to_owned()));
                }
                if let Some(k) = key.filter(|k| !k.is_empty()) {
                    parts.push(TipPart::Cap(k.to_owned()));
                }
                rest = rest[open + close + 1..].trim_start_matches(' ');
                if !rest.is_empty() {
                    parts.push(TipPart::Text(String::from(" ")));
                }
            }
            if !rest.is_empty() {
                parts.push(TipPart::Text(rest.to_owned()));
            }
            // Merge a lone space into the following text.
            let mut merged: Vec<TipPart> = Vec::new();
            for p in parts {
                match (merged.last_mut(), p) {
                    (Some(TipPart::Text(a)), TipPart::Text(b)) => a.push_str(&b),
                    (_, p) => merged.push(p),
                }
            }
            merged
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row() -> RowView {
        RowView {
            shown: true,
            at: (8., 1018.),
            ..Default::default()
        }
    }
    #[test]
    fn the_row_matches_the_locked_layout() {
        // 332 x 52, its bottom on the island's line.
        assert_eq!(width(), 332.);
        let v = row();
        assert_eq!(v.at.1 + H, 1070.);
        // Five keys 2 px apart in one well, three in the other, all on
        // even pixels and inside the panel.
        let rects: Vec<Rect> = ACTIONS
            .into_iter()
            .chain((0..3).map(Control::Vision))
            .map(|c| rect(&v, c).unwrap())
            .collect();
        for (x, y, w, h) in &rects {
            for n in [x, y, w, h] {
                assert_eq!(n % 2., 0., "{rects:?}");
            }
            assert!(*x >= v.at.0 + 6. && x + w <= v.at.0 + width() - 6.);
        }
        for pair in rects[..5].windows(2) {
            assert_eq!(pair[1].0 - (pair[0].0 + pair[0].2), 2.);
        }
        // The hit test finds each key.
        for c in ACTIONS {
            let (x, y, w, h) = rect(&v, c).unwrap();
            assert_eq!(control_at(&v, (x + w / 2., y + h / 2.)), Some(c));
        }
    }
    #[test]
    fn the_swap_column_opens_above_its_key() {
        let mut v = row();
        v.swap = (0..5)
            .map(|lane| SwapTile {
                lane,
                chosen: lane == 2,
            })
            .collect();
        let key = rect(&v, Control::Swap).unwrap();
        let first = rect(&v, Control::Lane(0)).unwrap();
        let last = rect(&v, Control::Lane(4)).unwrap();
        assert!(first.1 < last.1 && last.1 + last.3 < key.1);
        assert_eq!(
            control_at(&v, (last.0 + 4., last.1 + 4.)),
            Some(Control::Lane(4))
        );
    }
    #[test]
    fn tooltips_turn_keys_into_caps() {
        assert_eq!(
            tip_parts("Pause · {key}", &[("key", "F11")]),
            vec![vec![
                TipPart::Text("Pause".into()),
                TipPart::Cap("F11".into())
            ]]
        );
        assert_eq!(
            tip_parts(
                "Lock camera · {key}\nHold {follow} to follow",
                &[("key", "Y"), ("follow", "Space")]
            ),
            vec![
                vec![
                    TipPart::Text("Lock camera".into()),
                    TipPart::Cap("Y".into())
                ],
                vec![
                    TipPart::Text("Hold".into()),
                    TipPart::Cap("Space".into()),
                    TipPart::Text(" to follow".into())
                ]
            ]
        );
        // Unbound: the cap is left out.
        assert_eq!(
            tip_parts("Pause · {key}", &[("key", "")]),
            vec![vec![TipPart::Text("Pause".into())]]
        );
    }
    #[test]
    fn every_drawn_image_is_shipped() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut list = DrawList::default();
        let mut views = vec![row()];
        for (paused, locked, hover) in [
            (true, true, Some(Control::Pause)),
            (false, false, Some(Control::Camera)),
            (false, false, Some(Control::Swap)),
            (false, false, Some(Control::Settings)),
            (false, false, Some(Control::Vision(1))),
        ] {
            let mut v = row();
            v.paused = paused;
            v.camera_locked = locked;
            v.hover = hover;
            views.push(v);
        }
        let mut open = row();
        open.swap = vec![SwapTile {
            lane: 0,
            chosen: true,
        }];
        views.push(open);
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
