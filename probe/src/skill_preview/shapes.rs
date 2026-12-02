//! One function per preview shape: star, lane, chevron, dash, cast cue,
//! blink, cone, wall and the target marker.
use super::*;
/// A four-pointed star of outer radius `outer` px, upright on screen: a
/// filled shape, a dark outline and a white centre (design "Aurum").
pub(super) fn star(d: &mut Drawing, s: &Style, c: Point, outer: f32, color: u32, opacity: f32) {
    let inner = outer * 0.212;
    let points: Vec<Point> = (0..8)
        .map(|i| {
            let r = if i % 2 == 0 { outer } else { inner };
            let a = i as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_2;
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect();
    for (a, b, h) in strips(&points, 1.) {
        d.line(a, b, h, alpha(color, opacity), Z_TOP);
    }
    d.poly(&points, 1.2, alpha(s.ink, 0.55 * opacity), true, Z_TOP);
    d.line(
        (c.0 - 0.8, c.1),
        (c.0 + 0.8, c.1),
        1.6,
        alpha(0xffff_ff00, opacity),
        Z_TOP,
    );
}
/// A chevron pointing along `dir` with its point at `tip`.
pub(super) fn chevron(tip: Point, dir: Point, half: f32) -> [Point; 3] {
    let n = (-dir.1, dir.0);
    let back = (tip.0 - dir.0 * half, tip.1 - dir.1 * half);
    [
        (back.0 - n.0 * half, back.1 - n.1 * half),
        tip,
        (back.0 + n.0 * half, back.1 + n.1 * half),
    ]
}
/// Dash (the author's design K, "Bullet", `design/previews/dash-k.svg`,
/// 1.5.2-dev3): one connected shape from the caster to where the dash ends.
/// In world units, scaled by `scale` (screen px per world unit) like every
/// other preview: a body `dash_body_width` wide in three equal strips laid
/// end to end, brightening toward the front, between two dark edges; then a
/// nose `min(dash_nose_length, dash_nose_share x L)` long in four equal steps
/// narrowing to a white point, each over a dark step a little wider. The
/// same rule for every length: no separate mark for short dashes.
pub(super) fn dash(d: &mut Drawing, s: &Style, caster: Point, end: Point, ink: Ink, scale: f32) {
    let Some(dir) = unit_vector(caster, end) else {
        return;
    };
    if scale <= f32::EPSILON {
        return;
    }
    let length = (end.0 - caster.0).hypot(end.1 - caster.1) / scale;
    let nose = s.dash_nose_length.min(s.dash_nose_share * length);
    let body = length - nose;
    // A point `t` world units along the dash, `off` to its side.
    let at = |t: f32, off: f32| {
        (
            caster.0 + (dir.0 * t - dir.1 * off) * scale,
            caster.1 + (dir.1 * t + dir.0 * off) * scale,
        )
    };
    for side in [-1., 1.] {
        let off = side * s.dash_edge_offset;
        d.line(
            at(0., off),
            at(body, off),
            s.dash_edge_width * scale,
            alpha(s.ink, s.dash_edge_opacity),
            Z_INK,
        );
    }
    let strips = [
        s.dash_body_opacity_1,
        s.dash_body_opacity_2,
        s.dash_body_opacity_3,
    ];
    for (i, opacity) in strips.into_iter().enumerate() {
        let (from, to) = (body * i as f32 / 3., body * (i + 1) as f32 / 3.);
        d.line(
            at(from, 0.),
            at(to, 0.),
            s.dash_body_width * scale,
            alpha(ink.col, opacity),
            Z_FILL,
        );
    }
    for i in 0..4 {
        let (from, to) = (
            body + nose * i as f32 / 4.,
            body + nose * (i + 1) as f32 / 4.,
        );
        let width = s.dash_body_width * (4 - i) as f32 / 4.;
        d.line(
            at(from, 0.),
            at(to, 0.),
            (width + s.dash_nose_ink_extra) * scale,
            alpha(s.ink, s.dash_nose_ink_opacity),
            Z_INK,
        );
        let (color, z) = if i == 3 {
            (ink.white, Z_CORE)
        } else {
            (ink.col, Z_MAIN)
        };
        d.line(
            at(from, 0.),
            at(to, 0.),
            width * scale,
            alpha(color, s.dash_nose_opacity),
            z,
        );
    }
}
/// A skill whose area is not understood shows only how it is cast (the
/// author's option A, 2026-10-20, replacing the crosshair): a thin arrow
/// from the caster to `at` for a direction cast, a small ring where it lands
/// for a point cast. Neither claims a width or an area.
pub(super) fn cast_cue(
    d: &mut Drawing,
    s: &Style,
    caster: Point,
    at: Point,
    direction: bool,
    ink: Ink,
) {
    let color = alpha(ink.col, s.guide_opacity);
    if direction {
        let Some(dir) = unit_vector(caster, at) else {
            return;
        };
        let start = (
            caster.0 + dir.0 * s.dash_start,
            caster.1 + dir.1 * s.dash_start,
        );
        if (at.0 - start.0) * dir.0 + (at.1 - start.1) * dir.1 <= 0. {
            return;
        }
        d.line(start, at, s.guide_width, color, Z_MAIN);
        // Arrowhead: two strokes back from the tip, 30 degrees off the line.
        let head = s.guide_ring + s.guide_tick;
        for side in [-30f32, 30.] {
            let back = turned((-dir.0, -dir.1), side);
            d.line(
                at,
                (at.0 + back.0 * head, at.1 + back.1 * head),
                s.guide_width,
                color,
                Z_MAIN,
            );
        }
    } else {
        let ring = arc_points(at, s.guide_ring, s.guide_ring, 0., std::f32::consts::TAU);
        d.poly(&ring, s.guide_width, color, true, Z_MAIN);
        d.disc(at, s.guide_width, color);
    }
}
/// Blink: a four-part destination aperture, a core dot and a white pin.
pub(super) fn blink(d: &mut Drawing, s: &Style, p: Point, ink: Ink) {
    let quarter = std::f32::consts::FRAC_PI_2;
    for i in 0..4 {
        let a = i as f32 * quarter + s.blink_gap;
        let part = arc_points(p, s.blink_rx, s.blink_ry, a, a + quarter - 2. * s.blink_gap);
        d.rim(s, &part, s.blink_width, ink.col, ink.white, false);
    }
    d.disc(p, s.blink_core_radius, alpha(ink.col, s.blink_core_fill));
    let pin = alpha(ink.white, 1.);
    d.line(
        (p.0, p.1 - s.blink_pin_height),
        (p.0, p.1 + s.blink_pin_height),
        s.blink_pin_stroke,
        pin,
        Z_TOP,
    );
    d.line(
        (p.0 - s.blink_pin_width, p.1),
        (p.0 + s.blink_pin_width, p.1),
        s.blink_pin_stroke,
        pin,
        Z_TOP,
    );
    let y = p.1 - s.blink_tick_offset;
    d.line(
        (p.0 - s.blink_tick_half, y),
        (p.0 + s.blink_tick_half, y),
        s.blink_tick_width,
        alpha(ink.col, 1.),
        Z_TOP,
    );
}
/// Cone: filled sector, rim, centre spine and a faint inner arc.
pub(super) fn cone_area(d: &mut Drawing, s: &Style, points: &[Point], ink: Ink) {
    d.fill(s, points, ink.col, s.area_fill);
    d.rim(s, points, s.rim_width, ink.col, ink.white, true);
    let (Some(&c), Some(&mid)) = (points.first(), points.get(1 + (points.len() - 1) / 2)) else {
        return;
    };
    if let Some(dir) = unit_vector(c, mid) {
        let reach = (mid.0 - c.0).hypot(mid.1 - c.1);
        let i = s.cone_spine_inset.min(reach / 3.);
        d.line(
            (c.0 + dir.0 * i, c.1 + dir.1 * i),
            (c.0 + dir.0 * (reach - i), c.1 + dir.1 * (reach - i)),
            s.cone_spine_width,
            alpha(ink.col, s.cone_spine_opacity),
            Z_TOP,
        );
    }
    let inner: Vec<Point> = points[1..]
        .iter()
        .map(|p| {
            (
                c.0 + (p.0 - c.0) * s.cone_inner_arc,
                c.1 + (p.1 - c.1) * s.cone_inner_arc,
            )
        })
        .collect();
    d.poly(
        &inner,
        s.cone_inner_width,
        alpha(ink.white, s.cone_inner_opacity),
        false,
        Z_CORE,
    );
}
/// Wall (an upright rectangle in the game's data): one wide strip as fill,
/// rim, bright short ends and a centre grip.
pub(super) fn wall(d: &mut Drawing, s: &Style, center: Point, half: (f32, f32), ink: Ink) {
    let (hx, hy) = half;
    let (x0, y0, x1, y1) = (center.0 - hx, center.1 - hy, center.0 + hx, center.1 + hy);
    let fill = alpha(ink.col, s.area_fill);
    let ends = if hx >= hy {
        d.line((x0, center.1), (x1, center.1), 2. * hy, fill, Z_FILL);
        [((x0, y0), (x0, y1)), ((x1, y0), (x1, y1))]
    } else {
        d.line((center.0, y0), (center.0, y1), 2. * hx, fill, Z_FILL);
        [((x0, y0), (x1, y0)), ((x0, y1), (x1, y1))]
    };
    d.rim(
        s,
        &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)],
        s.rim_width,
        ink.col,
        ink.white,
        true,
    );
    for (a, b) in ends {
        d.line(
            a,
            b,
            s.wall_end_width,
            alpha(ink.col, s.wall_end_opacity),
            Z_TOP,
        );
    }
    grip(d, s, center, ink, s.wall_grip_size);
}
/// Unit target: a team-coloured ground arc under the unit (its outline is
/// the hover outline) and the ability marker above it: yellow, orange
/// beyond range, gray while unavailable.
pub(super) fn target_marker(
    d: &mut Drawing,
    s: &Style,
    feet: Point,
    top: Point,
    team: u32,
    marker: u32,
) {
    let g = s.target_arc_gap;
    let pi = std::f32::consts::PI;
    let front = arc_points(feet, s.target_rx, s.target_ry, g, pi - g);
    d.poly(
        &front,
        s.target_front_width,
        alpha(team, s.target_front_opacity),
        false,
        Z_MAIN,
    );
    let back = arc_points(feet, s.target_rx, s.target_ry, pi + g, 2. * pi - g);
    d.poly(
        &back,
        s.target_back_width,
        alpha(team, s.target_back_opacity),
        false,
        Z_MAIN,
    );
    let tip = (top.0, top.1 - s.target_marker_lift);
    let triangle = [
        (tip.0 - s.target_marker_half, tip.1 - s.target_marker_height),
        (tip.0 + s.target_marker_half, tip.1 - s.target_marker_height),
        tip,
    ];
    d.fill(s, &triangle, marker, s.target_marker_fill);
    d.rim(s, &triangle, s.target_marker_rim, marker, s.white, true);
}
/// Aim beyond cast range: a dashed line from the clamped point to the
/// cursor and a small ring there.
pub(super) fn beyond(d: &mut Drawing, s: &Style, end: Point, aim: Point, ready: bool) {
    let color = alpha(if ready { s.orange } else { s.gray }, s.beyond_opacity);
    d.dashed(end, aim, s.beyond_width, color, s.beyond_dash, s.beyond_gap);
    let ring = arc_points(aim, s.beyond_ring, s.beyond_ring, 0., std::f32::consts::TAU);
    d.poly(&ring, s.beyond_width, color, true, Z_MAIN);
}
