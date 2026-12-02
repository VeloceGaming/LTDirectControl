//! Putting a preview together: which shapes a skill shows, where, and when it
//! is visible.
use super::*;
/// The range ring's radius in world units. A skill aimed in a direction has
/// no cast-range limit for the player (the mod sends the game only the
/// direction), so its ring shows how far the skill reaches: the longest
/// line, shot or fan from the caster, or a dash of a fixed length, never
/// less than the cast range (the author's choice A, 2026-10-22: Tale Q's
/// shot flies 180 on a cast range of 100). Every other skill: the cast range.
pub(super) fn ring_radius(p: &Preview) -> f32 {
    let range = p.range as f32 / 1000.;
    if p.casting != 2 {
        return range;
    }
    p.geometry
        .footprints
        .iter()
        .map(|f| match (f.shape, f.placement) {
            (
                Shape::Spread {
                    length,
                    radius,
                    rounded: true,
                    ..
                }
                | Shape::Fan {
                    length,
                    radius,
                    rounded: true,
                    ..
                },
                Placement::Caster,
            ) => (if length > 0. { length } else { range }) + radius,
            (
                Shape::Corridor { length, .. }
                | Shape::Shot { length, .. }
                | Shape::Spread { length, .. }
                | Shape::Fan { length, .. },
                Placement::Caster,
            ) => length,
            // A rounded end reaches its radius past the line.
            (Shape::Capsule { radius, length }, Placement::Caster) => {
                (if length > 0. { length } else { range }) + radius
            }
            (Shape::Movement { .. }, Placement::End { length }) => length,
            _ => 0.,
        })
        .fold(range, f32::max)
}
pub fn drawing(frame: CameraFrame, p: Preview) -> Drawing {
    let mut out = Drawing::default();
    if !frame.valid() || p.geometry.hidden {
        return out;
    }
    let s = style();
    let origin = (p.origin.0 as f32 / 1000., p.origin.1 as f32 / 1000.);
    let project = |p: Point| frame.project_unclipped(p.0, p.1);
    let center = project(origin);
    let range = p.range as f32 / 1000.;
    let ink = Ink::of(s, p.ready);
    let (sx, sy) = (2048. / frame.extent.0, 2048. / frame.extent.1);
    let self_area = p.self_target || p.casting == 3 || p.geometry.self_area();
    if range > 0. && !self_area {
        let color = range_color(s, p.ready, p.allies);
        range_ring(&mut out, s, center, ring_radius(&p) * sx, color);
    }
    let world_target = p
        .target
        .map(|t| (t.position.0 as f32 / 1000., t.position.1 as f32 / 1000.));
    let aim = if p.self_target {
        Some(origin)
    } else {
        world_target.or(p.aim.map(|a| (a.0 as f32 / 1000., a.1 as f32 / 1000.)))
    };
    // Unit input marks the unit; it never erases a corridor or an area
    // declared by the effect.
    mark_target(&mut out, s, frame, &p, origin, range, world_target);
    for f in &p.geometry.footprints {
        // A unit-targeted footprint needs a selected unit unless it is self-centered.
        if p.casting == 0 && !self_area && world_target.is_none() {
            continue;
        }
        let ink = ink.side(s, f.allies, p.ready);
        let aiming = aim.unwrap_or(origin);
        let base = placed(origin, aiming, f.placement, range, p.casting);
        let at = project(base);
        // A projectile registers a hit at its radius plus the stat rules'
        // fixed margin on each side; the preview shows that width.
        let margin = if f.projectile {
            crate::athlete_rules::preview_margin()
        } else {
            0.
        };
        draw_footprint(
            &mut out,
            s,
            frame,
            f.shape,
            FootprintFrame {
                origin,
                base,
                aiming,
                at,
                center,
                range,
                sx,
                sy,
                margin,
                ink,
            },
        );
    }
    if let Some(aim) = aim.filter(|_| !self_area && p.casting != 0) {
        let end = endpoint(origin, aim, range, p.casting == 2);
        let at = project(end);
        if p.geometry.footprints.is_empty() && !p.geometry.known_without_area() {
            // A skill not understood: only how it is cast, no shape.
            cast_cue(&mut out, s, center, at, p.casting == 2, ink);
        }
        if p.casting == 1 && (end.0 - aim.0).hypot(end.1 - aim.1) > 0.1 {
            beyond(&mut out, s, at, project(aim), p.ready);
        }
    }
    out
}
/// Unit input marks the target unit (team colour, and yellow in range or
/// orange out of it); it never erases a corridor or an area.
fn mark_target(
    out: &mut Drawing,
    s: &Style,
    frame: CameraFrame,
    p: &Preview,
    origin: Point,
    range: f32,
    world_target: Option<Point>,
) {
    let project = |p: Point| frame.project_unclipped(p.0, p.1);
    if p.casting == 0 && !p.self_target {
        if let (Some(target), Some(world)) = (p.target, world_target) {
            let in_range = (world.0 - origin.0).hypot(world.1 - origin.1) <= range;
            let team = if !p.ready {
                s.gray
            } else if target.friendly {
                s.ally
            } else {
                s.enemy
            };
            let marker = if !p.ready {
                s.gray
            } else if in_range {
                s.yellow
            } else {
                s.orange
            };
            let (x0, y0, x1, _, _) = crate::combat::body_screen_area(frame, &target);
            target_marker(out, s, project(world), ((x0 + x1) / 2., y0), team, marker);
        }
    }
}

/// Where one footprint is drawn: the caster, the placed centre and the
/// aim (world), the centre and the caster on screen, the cast range, the
/// zoom, a projectile's hit margin and its colours.
#[derive(Clone, Copy)]
struct FootprintFrame {
    origin: Point,
    base: Point,
    aiming: Point,
    at: Point,
    center: Point,
    range: f32,
    sx: f32,
    sy: f32,
    margin: f32,
    ink: Ink,
}

/// One footprint of a skill, by its shape.
fn draw_footprint(
    out: &mut Drawing,
    s: &Style,
    frame: CameraFrame,
    shape: Shape,
    fp: FootprintFrame,
) {
    let FootprintFrame {
        origin,
        base,
        aiming,
        at,
        center,
        range,
        sx,
        sy,
        margin,
        ink,
    } = fp;
    let project = |p: Point| frame.project_unclipped(p.0, p.1);
    match shape {
        Shape::Circle { radius } => {
            let around_caster = (base.0 - origin.0).hypot(base.1 - origin.1) < 0.5;
            area(out, s, at, radius * sx, ink, !around_caster);
        }
        Shape::Rectangle { width, height } => {
            wall(out, s, at, (width / 2. * sx, height / 2. * sy), ink);
        }
        Shape::Cone { radius, cosine } => {
            // Away from the caster, a cone faces caster -> area centre
            // (not centre -> cursor, which can reverse on short clicks);
            // at the caster it faces the aim (Ice Mage R's sweep).
            let away = (base.0 - origin.0).hypot(base.1 - origin.1) > f32::EPSILON;
            let facing = if away {
                Some((2. * base.0 - origin.0, 2. * base.1 - origin.1))
            } else {
                Some(aiming).filter(|a| (a.0 - origin.0).hypot(a.1 - origin.1) > f32::EPSILON)
            };
            if let Some(facing) = facing {
                let points = cone(base, facing, radius, cosine)
                    .into_iter()
                    .map(project)
                    .collect::<Vec<_>>();
                cone_area(out, s, &points, ink);
            }
        }
        Shape::Corridor { radius, length } => {
            // Length 0: as far as the cast range (dashes). A zero-width
            // projectile is still drawn as a thin line.
            let length = if length > 0. { length } else { range };
            let end = project(endpoint(base, aiming, length, true));
            let half = (radius.max(1.5) + margin) * sx;
            lane(out, s, at, end, half, false, ink);
        }
        Shape::Shot { radius, length, .. } => {
            let end = project(endpoint(base, aiming, length, true));
            lane(out, s, at, end, (radius.max(1.5) + margin) * sx, false, ink);
        }
        Shape::Capsule { radius, length } => {
            let length = if length > 0. { length } else { range };
            let end = project(endpoint(base, aiming, length, true));
            lane(out, s, at, end, (radius.max(1.5) + margin) * sx, true, ink);
        }
        Shape::Segment { radius, from, to } => {
            // Absolute endpoints: no direction of travel is implied.
            let (a, b) = (project(from), project(to));
            corridor_body(out, s, a, b, radius * sx, ink, End::Still);
        }
        Shape::Movement { blink: true } => blink(out, s, at, ink),
        Shape::Reach { extra } => {
            if let Some(range) = attack_range() {
                let active = REACH_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
                area(
                    out,
                    s,
                    project(origin),
                    reach_radius(range, extra, active) * sx,
                    ink,
                    false,
                );
            }
        }
        Shape::Fan {
            count,
            radius,
            length,
            rounded,
        } => {
            let end_kind = if rounded { End::Round } else { End::Plain };
            if let Some(dir) = unit_vector(base, aiming) {
                for offset in fan_offsets(count) {
                    let d = turned(dir, offset);
                    let end = project((base.0 + d.0 * length, base.1 + d.1 * length));
                    corridor_body(out, s, at, end, (radius + margin) * sx, ink, end_kind);
                }
            }
        }
        Shape::Spread {
            count,
            radius,
            length,
            degrees,
            rounded,
        } => {
            let length = if length > 0. { length } else { range };
            let end_kind = if rounded { End::Round } else { End::Plain };
            if let Some(dir) = unit_vector(base, aiming) {
                for offset in spread_offsets(count, degrees) {
                    let d = turned(dir, offset);
                    let end = project((base.0 + d.0 * length, base.1 + d.1 * length));
                    let half = (radius.max(1.5) + margin) * sx;
                    corridor_body(out, s, at, end, half, ink, end_kind);
                }
            }
        }
        Shape::Backstep { length } => {
            // Straight away from the aim (the target of a unit cast).
            if let Some(dir) = unit_vector(aiming, origin) {
                let end = (origin.0 + dir.0 * length, origin.1 + dir.1 * length);
                dash(out, s, center, project(end), ink, sx);
            }
        }
        Shape::Movement { blink: false } => dash(out, s, center, at, ink, sx),
    }
}

/// The game's Dancer R spread, in degrees, for `count` blades: blade 0 on
/// the aim, then +60 x i / half for i up to half, -60 x (i - half) / half
/// after it (half = count / 2), in the game's integer millidegrees.
/// Positive turns clockwise on screen.
pub(crate) fn fan_offsets(count: usize) -> Vec<f32> {
    let half = (count / 2) as i64;
    (0..count.min(16) as i64)
        .map(|i| match i {
            0 => 0,
            _ if half == 0 => 0,
            i if i <= half => i * 60_000 / half,
            i => -(i - half) * 60_000 / half,
        } as f32
            / 1000.)
        .collect()
}
/// `count` lines spread evenly over `degrees` in total, centred on the aim.
pub(crate) fn spread_offsets(count: usize, degrees: f32) -> Vec<f32> {
    let count = count.clamp(1, 16);
    if count == 1 {
        return vec![0.];
    }
    let step = degrees / (count - 1) as f32;
    (0..count)
        .map(|i| -degrees / 2. + step * i as f32)
        .collect()
}
/// `v` turned by `degrees`, clockwise on screen (y grows downward).
pub(super) fn turned(v: Point, degrees: f32) -> Point {
    let (s, c) = degrees.to_radians().sin_cos();
    (c * v.0 - s * v.1, s * v.0 + c * v.1)
}
/// HUD hover has no battlefield aim. Show known reach and caster-centered
/// areas only; never orient a shot toward the icon or reuse a previous aim.
pub fn hover_drawing(frame: CameraFrame, p: Preview) -> Drawing {
    let mut out = Drawing::default();
    if !frame.valid() || p.geometry.hidden {
        return out;
    }
    let s = style();
    let center = frame.project_unclipped(p.origin.0 as f32 / 1000., p.origin.1 as f32 / 1000.);
    let (sx, sy) = (2048. / frame.extent.0, 2048. / frame.extent.1);
    let self_area = p.self_target || p.casting == 3 || p.geometry.self_area();
    let ink = Ink::of(s, p.ready);
    if p.range > 0 && !self_area {
        // No aim while the pointer is on the HUD: the range is the whole
        // preview, so its rim is also drawn in the skill's own colour.
        let radius = ring_radius(&p) * sx;
        range_ring(
            &mut out,
            s,
            center,
            radius,
            range_color(s, p.ready, p.allies),
        );
        let ring = arc_points(center, radius, radius, 0., std::f32::consts::TAU);
        out.poly(
            &ring,
            s.hover_range_width,
            alpha(ink.col, s.hover_range_opacity),
            true,
            Z_MAIN,
        );
    }
    for footprint in &p.geometry.footprints {
        let centered = footprint.placement == Placement::Caster
            || footprint.placement == Placement::Aim && (p.self_target || p.casting == 3);
        if !centered {
            continue;
        }
        let ink = ink.side(s, footprint.allies, p.ready);
        match footprint.shape {
            Shape::Circle { radius } => area(&mut out, s, center, radius * sx, ink, false),
            Shape::Rectangle { width, height } => wall(
                &mut out,
                s,
                center,
                (width / 2. * sx, height / 2. * sy),
                ink,
            ),
            _ => {} // Directional footprints need an actual battlefield aim.
        }
    }
    out
}
pub(super) fn interval(a: Point, b: Point, r: Rect) -> Option<(f32, f32)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut low, mut high) = (0f32, 1f32);
    for (p, q) in [
        (-dx, a.0 - r.x),
        (dx, r.x + r.w - a.0),
        (-dy, a.1 - r.y),
        (dy, r.y + r.h - a.1),
    ] {
        if p == 0. {
            if q < 0. {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0. {
                low = low.max(t);
            } else {
                high = high.min(t);
            }
            if low > high {
                return None;
            }
        }
    }
    Some((low, high))
}
pub(super) fn visible(
    a: Point,
    b: Point,
    viewport: Rect,
    blockers: &[Rect],
    width: f32,
) -> Vec<(Point, Point)> {
    let inset = width / 2.;
    let safe = Rect {
        x: viewport.x + inset,
        y: viewport.y + inset,
        w: viewport.w - width,
        h: viewport.h - width,
    };
    if safe.w <= 0. || safe.h <= 0. {
        return Vec::new();
    }
    let Some((lo, hi)) = interval(a, b, safe) else {
        return Vec::new();
    };
    let mut spans = vec![(lo, hi)];
    for r in blockers.iter().filter(|r| r.valid()).take(64) {
        let r = Rect {
            x: r.x - inset,
            y: r.y - inset,
            w: r.w + width,
            h: r.h + width,
        };
        if let Some((start, end)) = interval(a, b, r) {
            spans = spans
                .into_iter()
                .flat_map(|(s, e)| {
                    if end <= s || start >= e {
                        return vec![(s, e)];
                    }
                    let mut result = Vec::new();
                    if s < start {
                        result.push((s, start));
                    }
                    if e > end {
                        result.push((end, e));
                    }
                    result
                })
                .collect();
        }
    }
    spans
        .into_iter()
        .filter(|(s, e)| e - s > 0.00001)
        .map(|(s, e)| (lerp(a, b, s), lerp(a, b, e)))
        .collect()
}
