//! The in-match HUD's look (1.7.7-dev3, "Scorebug"): solid panels with
//! pixel-stepped corners, a 2 px light edge and a hard offset shadow, the
//! palette they share, and the slide every panel makes when the mod's HUD
//! takes over from the game's or hands it back.
//!
//! Design: `design/hud/hud-redesign-3.html` (accepted by the author
//! 2026-11-26). A stepped corner is two overlapping rectangles, so every
//! panel is plain rectangles.
use crate::draw_list::{DrawList, Rect};
use std::time::Instant;

/// Dark ink: shadows, frames around tiles, text on light keys.
pub const INK: u32 = 0x0b0a09ff;
/// The light edge and bright text.
pub const PAPER: u32 = 0xeeececff;
pub const MUTE: u32 = 0x7d7a76ff;
pub const YELLOW: u32 = 0xfdee00ff;
pub const BLUE: u32 = 0x5b73ffff;
pub const RED: u32 = 0xef6471ff;
/// Deaths in K/D/A and the respawn fill.
pub const DEATH: u32 = 0xff6a2aff;
/// The level block.
pub const LEVEL: u32 = 0xb565ffff;
/// The experience strip's track (its fill is `LEVEL`).
pub const EXP_TRACK: u32 = 0x2a0a3aff;
/// Health: top and bottom halves, low health (30 % or less), lost health.
pub const HEALTH: (u32, u32) = (0x70e616ff, 0x2ea900ff);
pub const HEALTH_LOW: (u32, u32) = (0xff5a3cff, 0xc22a1aff);
pub const HURT: u32 = 0x5a1410ff;
/// An empty tile's fill inside its ink frame.
pub const EMPTY_TILE: u32 = 0x2b2825ff;

/// The panels' fill: the background colour the player chose (default
/// #1c1a18), opaque.
pub fn panel() -> u32 {
    crate::ui_theme::rgba(0xff)
}
/// A rectangle with its four corners cut by `n` px: two rectangles.
pub fn step(list: &mut DrawList, (x, y, w, h): Rect, n: f32, z: i32, color: u32) {
    list.rect((x + n, y, w - 2. * n, h), z, 0., color);
    list.rect((x, y + n, w, h - 2. * n), z, 0., color);
}
/// A panel at `r`: the offset shadow, the light edge 2 px outside, then the
/// fill, at z `z`, `z + 1` and `z + 2`.
pub fn slab(list: &mut DrawList, r: Rect, z: i32) {
    slab_faded(list, r, z, 1.);
}
/// [`slab`] at `alpha` (0..1) of its opacity, for a panel that fades.
pub fn slab_faded(list: &mut DrawList, (x, y, w, h): Rect, z: i32, alpha: f32) {
    let a = |c: u32| (c & !255) | ((c & 255) as f32 * alpha.clamp(0., 1.)).round() as u32;
    step(list, (x + 4., y + 4., w, h), 4., z, a(0x0b0a098c));
    step(list, (x - 2., y - 2., w + 4., h + 4.), 5., z + 1, a(PAPER));
    step(list, (x, y, w, h), 4., z + 2, a(panel()));
}
/// A panel's footprint with its edge and shadow, for click areas.
pub fn slab_bounds((x, y, w, h): Rect) -> Rect {
    (x - 2., y - 2., w + 8., h + 8.)
}
thread_local! {
    /// How far down the bottom panels are this frame, in px (`hud_draw`
    /// writes it, the stats wing follows it). Per thread: the client thread
    /// in the game, each test on its own.
    static BOTTOM_SLIDE: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
}
pub fn set_bottom_slide(px: f32) {
    BOTTOM_SLIDE.with(|s| s.set(px));
}
pub fn bottom_slide() -> f32 {
    BOTTOM_SLIDE.with(std::cell::Cell::get)
}
/// How long a panel takes to slide in or out.
pub const SLIDE_SECONDS: f32 = 0.22;
/// A panel's presence: 0 away, 1 in place, moving toward its target over
/// [`SLIDE_SECONDS`]. Client thread, once per frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Presence {
    value: f32,
    last: Option<Instant>,
}
impl Presence {
    /// Step toward `shown` and return the eased value (0..1).
    pub fn step(&mut self, shown: bool) -> f32 {
        let now = crate::clock::now();
        let dt = self
            .last
            .map_or(0., |t| now.saturating_duration_since(t).as_secs_f32());
        self.last = Some(now);
        self.advance(shown, dt)
    }
    fn advance(&mut self, shown: bool, dt: f32) -> f32 {
        let target = f32::from(u8::from(shown));
        let reach = (dt / SLIDE_SECONDS).clamp(0., 1.);
        self.value = if self.value < target {
            (self.value + reach).min(target)
        } else {
            (self.value - reach).max(target)
        };
        self.eased()
    }
    /// The eased value: quick at first, settling at the end (ease-out
    /// cubic) both ways.
    pub fn eased(&self) -> f32 {
        let t = self.value;
        1. - (1. - t).powi(3)
    }
    /// Fully away (nothing to draw).
    pub fn away(&self) -> bool {
        self.value <= 0.
    }
    /// Jump to `shown` without sliding (a new session).
    pub fn set(&mut self, shown: bool) {
        self.value = f32::from(u8::from(shown));
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_panel_slides_in_over_its_time_and_back_out() {
        let mut p = Presence::default();
        assert_eq!(p.advance(true, 0.), 0.);
        assert!(p.away());
        let half = p.advance(true, SLIDE_SECONDS / 2.);
        assert!(
            half > 0.5 && half < 1.,
            "ease-out passes half early: {half}"
        );
        assert_eq!(p.advance(true, SLIDE_SECONDS), 1.);
        // A long frame never overshoots.
        assert_eq!(p.advance(true, 5.), 1.);
        assert!(p.advance(false, SLIDE_SECONDS / 4.) < 1.);
        assert_eq!(p.advance(false, SLIDE_SECONDS), 0.);
        assert!(p.away());
    }
    #[test]
    fn a_slab_is_shadow_edge_and_fill_with_stepped_corners() {
        let mut list = DrawList::default();
        slab(&mut list, (10., 20., 100., 40.), 1000);
        assert_eq!(list.len(), 6);
        assert_eq!(slab_bounds((10., 20., 100., 40.)), (8., 18., 108., 48.));
    }
}
