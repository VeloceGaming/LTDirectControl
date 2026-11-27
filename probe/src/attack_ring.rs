//! The attack range ring while A is armed (1.7.9-dev9; design
//! `design/hud/ring-locked/LOCKED.md`, local).
//!
//! The edge carries the information (inside or outside), so the strength is
//! at the edge, as League's ring glows its border: a two-step border (a
//! near-white core for brightness, a coloured step for identity), then three
//! bands fading inward in steps (pixel-art banding instead of a blur), a
//! faint fill, and a 1 px dark hairline outside. No states: it appears and
//! disappears at once. The colour is the player's choice (Settings, Combat
//! & casting), deep cream by default; the core stays near-white for every
//! colour, so each reads the same.
use crate::camera::CameraFrame;
use mod_api_stable::StableClient;

/// The colours offered, in the Settings swatch row's order: (name, 0xRRGGBB).
pub const COLOURS: [(&str, u32); 6] = [
    ("Deep cream", 0xffe88c),
    ("Signal yellow", 0xfdee00),
    ("Silver", 0xbec8d6),
    ("Teal", 0x3cd6c8),
    ("Lavender", 0xc4aaff),
    ("Warm orange", 0xffa046),
];
const CORE: u32 = 0xfffdf1;
const INK: u32 = 0x25231b;
/// Under the HUD, as the old gold ring.
const Z: i32 = 990;

/// The colours' names in the current language, in [`COLOURS`]' order.
pub fn names() -> [&'static str; 6] {
    use crate::lang::tr;
    [
        tr("Deep cream"),
        tr("Signal yellow"),
        tr("Silver"),
        tr("Teal"),
        tr("Lavender"),
        tr("Warm orange"),
    ]
}
/// The colour chosen in Settings (an index into [`COLOURS`]).
pub fn colour() -> u32 {
    let i = crate::settings::current_shared().number("attack_ring_colour") as usize;
    COLOURS.get(i).map_or(COLOURS[0].1, |c| c.1)
}

/// One ring on screen: (radius, line width, 0xRRGGBBAA), outside in.
pub fn rings(radius: f32, rgb: u32) -> [(f32, f32, u32); 6] {
    let a = |rgb: u32, alpha: f32| (rgb << 8) | (alpha * 255.).round() as u32;
    [
        // Hairline outside the core.
        (radius + 0.5, 1., a(INK, 0.4)),
        // The core, then the coloured step.
        (radius - 1., 2., a(CORE, 1.)),
        (radius - 3., 2., a(rgb, 0.9)),
        // Three 3 px bands, edge to edge.
        (radius - 5.5, 3., a(rgb, 0.4)),
        (radius - 8.5, 3., a(rgb, 0.22)),
        (radius - 11.5, 3., a(rgb, 0.1)),
    ]
}
/// The fill's colour (3 %).
pub fn fill(rgb: u32) -> u32 {
    (rgb << 8) | 8
}
/// Points around a circle: more on a bigger ring (a chord's error stays
/// under half a pixel), fewer on a small one.
fn segments(radius: f32) -> usize {
    ((std::f32::consts::TAU * (radius / 1.4).sqrt()).ceil() as usize).clamp(24, 128)
}

/// The ring around `center` (screen) with `radius` (screen px), clipped as
/// the old ring was: a piece is drawn only when both ends are on the
/// battlefield and off the minimap.
pub fn draw(ctx: &mut StableClient<'_>, frame: CameraFrame, center: (f32, f32), radius: f32) {
    if radius < 12. || !center.0.is_finite() || !center.1.is_finite() {
        return;
    }
    let rgb = colour();
    let visible = |p: (f32, f32)| frame.viewport.contains(p) && !frame.minimap.contains(p);
    let r = radius - 13.;
    // The fill only when the whole disc is on the battlefield (a disc
    // cannot be clipped; at a screen edge it is left out).
    if [(-r, 0.), (r, 0.), (0., -r), (0., r)]
        .iter()
        .all(|(dx, dy)| visible((center.0 + dx, center.1 + dy)))
    {
        ctx.draw_circle("UI", center.0, center.1, r, Z, fill(rgb));
    }
    let n = segments(radius);
    for (rr, width, color) in rings(radius, rgb) {
        let point = |j: usize| {
            let t = j as f32 * std::f32::consts::TAU / n as f32;
            (center.0 + rr * t.cos(), center.1 + rr * t.sin())
        };
        for j in 0..n {
            let (a, b) = (point(j), point(j + 1));
            if visible(a) && visible(b) {
                ctx.draw_line("UI", a.0, a.1, b.0, b.1, width, Z, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_bands_meet_edge_to_edge_from_the_hairline_inward() {
        let r = 150.;
        let six = rings(r, COLOURS[0].1);
        // Each ring's inner edge is the next ring's outer edge.
        for pair in six.windows(2) {
            let inner = pair[0].0 - pair[0].1 / 2.;
            let outer = pair[1].0 + pair[1].1 / 2.;
            assert_eq!(inner, outer, "{pair:?}");
        }
        // The core is near-white whatever colour is chosen.
        for (_, rgb) in COLOURS {
            assert_eq!(rings(r, rgb)[1].2 >> 8, CORE);
        }
        // Bands fade inward.
        let alpha: Vec<u32> = six.iter().skip(2).map(|r| r.2 & 0xff).collect();
        assert!(alpha.windows(2).all(|w| w[0] > w[1]), "{alpha:?}");
    }
    #[test]
    fn a_bigger_ring_gets_more_pieces() {
        assert!(segments(60.) < segments(300.));
        assert!(segments(10.) >= 24 && segments(5000.) <= 128);
    }
}
