//! The state plate's draw list (1.7.9-dev9; design
//! `design/hud/plates-locked/LOCKED.md`, local): a slim plate under the
//! game's clock in the HUD family (a paper border with small cut corners, a
//! hard shadow), one of two:
//!
//! - **Paused:** a raised yellow key with the pause sign, then a white key
//!   cap with the key that resumes (the start binding, F11 by default).
//! - **Dead:** a crimson chamber with an outlined skull, ember rising from
//!   the bottom as respawn nears, then the seconds (yellow from 3 s).
//!
//! Motion: the plate slides 4 px down as it appears (`slide`), and each
//! second the count drops in 2 px (`tick`). `state_plate.rs` computes the
//! values; everything here is drawn.
use crate::draw_list::{Align, DrawList, TextStyle};
use crate::hud_look::{INK, PAPER, YELLOW};

/// The plate's top in `ingame`, and its height.
pub const PLATE_Y: f32 = 96.;
pub const PLATE_H: f32 = 44.;
/// Above the game's clock area, as before.
const Z: i32 = 1118;
const PANEL: u32 = 0x1c1a18ff;
/// What the plate says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Paused,
    Dead,
}
/// One frame of a shown plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlateView {
    /// The plate's left edge (`ingame` units) and width ([`width`]).
    pub x: f32,
    pub width: f32,
    pub kind: Kind,
    /// How far above its place the plate still is while it appears (px).
    pub slide: f32,
    /// While dead: how much of the respawn wait has passed (0..1), when
    /// its length is known.
    pub fill: Option<f32>,
    /// The key cap's width (Paused), [`cap_width`].
    pub cap: f32,
    /// The respawn count, when shown, and how far above its place it still
    /// is as it drops in (px).
    pub count: Option<usize>,
    pub tick: f32,
}
/// The key cap's width for `key`: at least 54, whole even pixels.
pub fn cap_width(key: &str) -> f32 {
    let w = (crate::hud_style::width(key, 13.) + 20.).ceil().max(54.);
    w + w % 2.
}
/// The plate's width: a yellow key and a cap (Paused, `cap` wide), the
/// chamber and the count (Dead), or the chamber alone.
pub fn width(kind: Kind, cap: f32, count: bool) -> f32 {
    match kind {
        Kind::Paused => 6. + 38. + 6. + cap + 6.,
        Kind::Dead if count => 112.,
        Kind::Dead => 52.,
    }
}
/// A rectangle with its corners cut by 2 px: two rectangles.
fn cut(list: &mut DrawList, (x, y, w, h): crate::draw_list::Rect, z: i32, color: u32) {
    list.rect((x + 2., y, w - 4., h), z, 0., color);
    list.rect((x, y + 2., w, h - 4.), z, 0., color);
}
/// The plate's commands, its `ingame` corner at `origin`; `key` is the
/// cap's text.
pub fn build(v: &PlateView, key: &str, origin: (f32, f32), list: &mut DrawList) {
    let (x, y) = (origin.0 + v.x, origin.1 + PLATE_Y - v.slide);
    let (w, h) = (v.width, PLATE_H);
    cut(list, (x + 2., y + 4., w, h), Z, INK);
    cut(list, (x, y, w, h), Z + 1, PAPER);
    list.rect((x + 2., y + 2., w - 4., h - 4.), Z + 2, 0., PANEL);
    match v.kind {
        Kind::Paused => {
            // The yellow key: lit top and left, deep bottom, the pause sign.
            let (kx, ky) = (x + 6., y + 6.);
            list.rect((kx, ky, 38., 32.), Z + 3, 0., YELLOW);
            list.rect((kx, ky, 38., 2.), Z + 4, 0., 0xfff999ff);
            list.rect((kx, ky, 2., 32.), Z + 4, 0., 0xfff999ff);
            list.rect((kx, ky + 28., 38., 4.), Z + 4, 0., 0xb39f00ff);
            list.sprite(
                "asset/lt_direct_control/ui/plate_pause",
                (kx + 13., ky + 6.),
                Z + 5,
                true,
            );
            // The white key cap with the key that resumes.
            let cx = kx + 38. + 6.;
            list.rect((cx, ky, v.cap, 32.), Z + 3, 0., PAPER);
            list.rect((cx, ky, v.cap, 2.), Z + 4, 0., 0xffffffff);
            list.rect((cx, ky + 28., v.cap, 4.), Z + 4, 0., 0x999590ff);
            list.text(
                key,
                (cx, ky + 2., v.cap, 26.),
                Z + 5,
                TextStyle::numeric(13., Align::Center),
                PANEL,
            );
        }
        Kind::Dead => {
            // The crimson chamber, ember rising from the bottom with a lip.
            let (cx, cy) = (x + 6., y + 4.);
            list.rect((cx, cy, 40., 36.), Z + 3, 0., 0x4a140aff);
            list.rect((cx, cy, 40., 2.), Z + 4, 0., 0x2b0a05ff);
            list.rect((cx, cy, 2., 36.), Z + 4, 0., 0x2b0a05ff);
            if let Some(fill) = v.fill {
                let eh = (36. * fill.clamp(0., 1.) / 2.).round() * 2.;
                if eh > 0. {
                    list.rect((cx, cy + 36. - eh, 40., eh), Z + 5, 0., 0xff6a2aff);
                    list.rect((cx, cy + 36. - eh, 40., 2.), Z + 6, 0., 0xffa86eff);
                }
            }
            list.sprite(
                "asset/lt_direct_control/ui/plate_skull_outline",
                (cx + 7., cy + 6.),
                Z + 7,
                true,
            );
            list.sprite(
                "asset/lt_direct_control/ui/plate_skull_fill",
                (cx + 7., cy + 6.),
                Z + 8,
                true,
            );
            if let Some(count) = v.count {
                list.rect((cx + 40., cy, 2., 36.), Z + 3, 0., 0x11100eff);
                list.text_fmt(
                    format_args!("{count}"),
                    (cx + 42., cy - v.tick, 58., 36.),
                    Z + 5,
                    TextStyle::pixel(crate::pixel_font::Set::B, Align::Center),
                    if count <= 3 { YELLOW } else { PAPER },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(kind: Kind, key: &str, count: Option<usize>) -> PlateView {
        let cap = cap_width(key);
        let w = width(kind, cap, count.is_some());
        PlateView {
            x: (960. - w / 2.).round(),
            width: w,
            kind,
            slide: 0.,
            fill: Some(0.5),
            cap,
            count,
            tick: 0.,
        }
    }
    #[test]
    fn the_plate_is_centred_clear_of_the_kill_callouts_and_grows_with_its_key() {
        // The shadow's bottom stays above the kill callouts (y 150).
        const { assert!(PLATE_Y + PLATE_H + 4. < 150.) };
        for v in [
            view(Kind::Paused, "F11", None),
            view(Kind::Paused, "Ctrl+Home", None),
            view(Kind::Dead, "", Some(12)),
            view(Kind::Dead, "", None),
        ] {
            assert!((v.x + v.width / 2. - 960.).abs() <= 1.);
            assert_eq!(v.width % 2., 0.);
        }
        assert_eq!(view(Kind::Paused, "F11", None).width, 110.);
        assert!(cap_width("Ctrl+Home") > cap_width("F11"));
        assert_eq!(view(Kind::Dead, "", Some(3)).width, 112.);
    }
    #[test]
    fn every_drawn_image_is_shipped() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut list = DrawList::default();
        for v in [
            view(Kind::Paused, "F11", None),
            view(Kind::Dead, "", Some(5)),
        ] {
            list.clear();
            build(&v, "F11", (0., 0.), &mut list);
            for cmd in list.commands() {
                if let crate::draw_list::Cmd::Sprite { asset, .. } = cmd {
                    let name = asset.trim_start_matches("asset/lt_direct_control/");
                    assert!(root.join(format!("{name}.png")).is_file(), "{name}");
                }
            }
        }
    }
}
