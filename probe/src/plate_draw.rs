//! The state plate's draw list (1.7.7-dev3, the HUD's panel look): a
//! panel with a colour block for the state (yellow paused, dark red dead,
//! light while the AI drives), then the key that ends the state (the start
//! binding, F11 by default) or the seconds to respawn. While dead the block
//! fills orange from the bottom as respawn nears. Its glyph stays an image
//! node in the tree (its tint fades with the plate, which a baked PNG
//! cannot do); `state_plate.rs` computes the values.
use crate::draw_list::{at, Align, DrawList, Rect, TextStyle};
use crate::hud_look;

/// The plate's root sits at (x, 96) in `ingame`, 44 px high.
pub const PLATE_Y: f32 = 96.;
pub const PLATE_H: f32 = 44.;
/// The colour block at the plate's left end.
pub const BLOCK: f32 = 44.;
/// What the plate says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Paused,
    Dead,
    Ai,
}
/// One frame of a shown plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlateView {
    /// The plate's left edge and width (`ingame` units).
    pub x: f32,
    pub width: f32,
    pub kind: Kind,
    /// The plate's opacity while it fades in or out (0..1).
    pub alpha: f32,
    /// While dead: how much of the respawn wait has passed (0..1), when
    /// its length is known.
    pub fill: Option<f32>,
    /// The key cap is shown.
    pub key: bool,
    /// The key cap's width: 36 px at F11, wider for a wider key (the
    /// plate widens with it and stays centred).
    pub cap: f32,
    /// The respawn count, when shown.
    pub count: Option<usize>,
}
/// The key cap at F11: 36 x 24, 10 px from the top, 14 px text.
pub const KEY: Rect = (0., 10., 36., 24.);
pub const KEY_SIZE: f32 = 14.;
/// `color` at `alpha` of its own opacity.
fn faded(color: u32, alpha: f32) -> u32 {
    (color & !255) | ((color & 255) as f32 * alpha).round() as u32
}
/// The colour block from `top` down to the plate's bottom, its left
/// corners cut as the panel's are (`hud_look::step`, 4 px), so it never
/// shows past the panel's edge.
fn block(list: &mut DrawList, root: (f32, f32), top: f32, color: u32) {
    const CUT: f32 = 4.;
    let h = PLATE_H - top;
    if h <= 0. {
        return;
    }
    list.rect(at(root, (CUT, top, BLOCK - CUT, h)), 1121, 0., color);
    let (from, to) = (top.max(CUT), PLATE_H - CUT);
    if to > from {
        list.rect(at(root, (0., from, CUT, to - from)), 1121, 0., color);
    }
}
/// The plate's commands, its root at `origin` (the `ingame` corner); `key`
/// is the cap's text.
pub fn build(v: &PlateView, key: &str, origin: (f32, f32), list: &mut DrawList) {
    let root = (origin.0 + v.x, origin.1 + PLATE_Y);
    let a = |c: u32| faded(c, v.alpha);
    hud_look::slab_faded(list, at(root, (0., 0., v.width, PLATE_H)), 1118, v.alpha);
    let color = match v.kind {
        Kind::Paused => hud_look::YELLOW,
        Kind::Dead => 0x4a140aff,
        Kind::Ai => hud_look::PAPER,
    };
    block(list, root, 0., a(color));
    if let Some(fill) = v.fill.filter(|_| v.kind == Kind::Dead) {
        let h = (PLATE_H * fill.clamp(0., 1.)).round();
        block(list, root, PLATE_H - h, a(hud_look::DEATH));
    }
    let right = (BLOCK, 0., v.width - BLOCK, PLATE_H);
    if v.key {
        let x = BLOCK + ((v.width - BLOCK - v.cap) / 2.).round();
        let rect = at(root, (x, KEY.1, v.cap, KEY.3));
        list.rect(rect, 1121, 0., a(hud_look::PAPER));
        list.rect(
            at(root, (x, KEY.1 + KEY.3 - 3., v.cap, 3.)),
            1122,
            0.,
            a(hud_look::MUTE),
        );
        list.text(
            key,
            (rect.0, rect.1, rect.2, rect.3 - 2.),
            1123,
            TextStyle::medium(KEY_SIZE, Align::Center),
            a(hud_look::INK),
        );
    }
    if let Some(count) = v.count {
        list.text_fmt(
            format_args!("{count}"),
            at(root, right),
            1123,
            TextStyle::numeric(28., Align::Center),
            a(hud_look::PAPER),
        );
    }
}
