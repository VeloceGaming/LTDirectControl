//! The drawing tools previews are made of: strokes, strips, arcs, rims, the
//! colours of a side and the range ring.
use super::*;
/// Horizontal strips (each `step` tall, centred on its scan line) filling a
/// polygon without overlapping: (from, to, height). Even/odd crossings, so
/// concave shapes and wide cones fill correctly.
pub(crate) fn strips(points: &[Point], step: f32) -> Vec<(Point, Point, f32)> {
    let mut out = Vec::new();
    if points.len() < 3 || step <= 0. {
        return out;
    }
    let lo = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let hi = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    let mut y = lo;
    while y < hi && out.len() < 1024 {
        let h = step.min(hi - y);
        let scan = y + h / 2.;
        let mut hits = Vec::new();
        for i in 0..points.len() {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            if (a.1 <= scan && b.1 > scan) || (b.1 <= scan && a.1 > scan) {
                hits.push(a.0 + (b.0 - a.0) * (scan - a.1) / (b.1 - a.1));
            }
        }
        hits.sort_by(f32::total_cmp);
        for pair in hits.as_chunks::<2>().0 {
            out.push(((pair[0], scan), (pair[1], scan), h));
        }
        y += step;
    }
    out
}
/// Points along an ellipse arc from angle `a` to `b` (radians).
pub(super) fn arc_points(center: Point, rx: f32, ry: f32, a: f32, b: f32) -> Vec<Point> {
    let n = (((b - a).abs() * (rx.max(ry) / 0.7).sqrt()).ceil() as usize).clamp(8, 256);
    (0..=n)
        .map(|i| {
            let t = a + (b - a) * i as f32 / n as f32;
            (center.0 + rx * t.cos(), center.1 + ry * t.sin())
        })
        .collect()
}
pub(super) fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}
pub(super) fn lerp(a: Point, b: Point, t: f32) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}
pub fn endpoint(origin: Point, aim: Point, range: f32, directional: bool) -> Point {
    let dx = aim.0 - origin.0;
    let dy = aim.1 - origin.1;
    let length = dx.hypot(dy);
    if length <= f32::EPSILON {
        return origin;
    }
    let distance = if directional {
        range
    } else {
        length.min(range)
    };
    (
        origin.0 + dx / length * distance,
        origin.1 + dy / length * distance,
    )
}
pub(super) fn placed(origin: Point, aim: Point, p: Placement, range: f32, casting: u32) -> Point {
    match p {
        Placement::Caster => origin,
        Placement::Aim if casting == 3 => origin,
        Placement::Aim if casting == 0 => aim,
        Placement::Aim => endpoint(origin, aim, range, false),
        // RangeEffect's current consumer offsets unit/point inputs only.
        Placement::Forward { offset } if casting <= 1 => endpoint(origin, aim, offset, true),
        Placement::Forward { .. } => origin,
        Placement::End { .. } if casting == 0 => aim,
        Placement::End { length } => endpoint(origin, aim, length, true),
        Placement::Landing { .. } if casting == 0 => aim,
        Placement::Landing { .. } if casting == 3 => origin,
        Placement::Landing { length } => endpoint(origin, aim, length, casting == 2),
    }
}
pub(super) fn corridor(from: Point, to: Point, radius: f32) -> Option<[Point; 4]> {
    let delta = (to.0 - from.0, to.1 - from.1);
    let len = delta.0.hypot(delta.1);
    if len <= f32::EPSILON {
        return None;
    }
    let n = (-delta.1 / len * radius, delta.0 / len * radius);
    Some([
        (from.0 + n.0, from.1 + n.1),
        (to.0 + n.0, to.1 + n.1),
        (to.0 - n.0, to.1 - n.1),
        (from.0 - n.0, from.1 - n.1),
    ])
}
pub(super) fn cone(center: Point, aim: Point, radius: f32, cosine: f32) -> Vec<Point> {
    let facing = (aim.1 - center.1).atan2(aim.0 - center.0);
    let half = cosine.clamp(-1., 1.).acos();
    let mut points = vec![center];
    for i in 0..=64 {
        let a = facing - half + 2. * half * i as f32 / 64.;
        points.push((center.0 + radius * a.cos(), center.1 + radius * a.sin()));
    }
    points
}
pub(super) fn unit_vector(from: Point, to: Point) -> Option<Point> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    (length > f32::EPSILON).then(|| (dx / length, dy / length))
}
/// The range's colour: a sibling of the skill's own colour, so range and
/// shape read as one skill yet stay distinct (the author, 2026-10-20: pale
/// cream beside the yellow shape, a pale blue beside an ally skill's blue;
/// grey while not ready, like the shape).
pub(super) fn range_color(s: &Style, ready: bool, allies: bool) -> u32 {
    match (ready, allies) {
        (false, _) => s.gray,
        (true, true) => s.range_ally,
        (true, false) => s.range_ready,
    }
}
/// Cast range: a faint fill over the whole range and a bright rim over a
/// dark edge, like League's range indicator (the author, 2026-10-20: the
/// 1 px grey ring was barely visible on grass).
pub(super) fn range_ring(d: &mut Drawing, s: &Style, center: Point, radius: f32, color: u32) {
    d.disc(center, radius, alpha(color, s.range_fill));
    let ring = arc_points(center, radius, radius, 0., std::f32::consts::TAU);
    d.poly(
        &ring,
        s.range_ink_width,
        alpha(s.ink, s.range_ink_opacity),
        true,
        Z_INK,
    );
    d.poly(
        &ring,
        s.range_width,
        alpha(color, s.range_opacity),
        true,
        Z_MAIN,
    );
}
/// The small diamond grip with a white cross marking a placement point.
pub(super) fn grip(d: &mut Drawing, s: &Style, p: Point, ink: Ink, size: f32) {
    let diamond = [
        (p.0, p.1 - size),
        (p.0 + size, p.1),
        (p.0, p.1 + size),
        (p.0 - size, p.1),
    ];
    d.rim(s, &diamond, s.grip_rim_width, ink.col, ink.white, true);
    let c = s.grip_cross;
    d.line(
        (p.0 - c, p.1),
        (p.0 + c, p.1),
        s.grip_cross_width,
        alpha(ink.white, 1.),
        Z_TOP,
    );
    d.line(
        (p.0, p.1 - c),
        (p.0, p.1 + c),
        s.grip_cross_width,
        alpha(ink.white, 1.),
        Z_TOP,
    );
}
/// Ground or self area: faint field, bright rim, four clipped accents, and
/// a grip at its centre unless it surrounds the caster.
pub(super) fn area(
    d: &mut Drawing,
    s: &Style,
    center: Point,
    radius: f32,
    ink: Ink,
    with_grip: bool,
) {
    d.disc(center, radius, alpha(ink.col, s.area_fill));
    let rim = arc_points(center, radius, radius, 0., std::f32::consts::TAU);
    d.rim(s, &rim, s.rim_width, ink.col, ink.white, true);
    let inner = (radius - s.accent_inset).max(1.);
    for i in 0..4 {
        let a = i as f32 * std::f32::consts::FRAC_PI_2 + s.accent_offset;
        let accent = arc_points(center, inner, inner, a, a + s.accent_span);
        d.poly(
            &accent,
            s.accent_width,
            alpha(ink.col, s.accent_opacity),
            false,
            Z_TOP,
        );
    }
    if with_grip {
        grip(d, s, center, ink, s.grip_size);
    }
}
/// A strip at its true width: fill, both edges, chevrons along it for the
/// direction it travels, and its end.
pub(super) fn corridor_body(
    d: &mut Drawing,
    s: &Style,
    from: Point,
    to: Point,
    half: f32,
    ink: Ink,
    end: End,
) {
    let Some(body) = corridor(from, to, half) else {
        return;
    };
    d.fill(s, &body, ink.col, s.corridor_fill);
    let edge = alpha(ink.col, s.corridor_edge_opacity);
    d.line(body[0], body[1], s.corridor_edge_width, edge, Z_CORE);
    d.line(body[3], body[2], s.corridor_edge_width, edge, Z_CORE);
    let Some(dir) = unit_vector(from, to) else {
        return;
    };
    let length = (to.0 - from.0).hypot(to.1 - from.1);
    let wing = s.corridor_chevron_half.min(half - 2.);
    if end != End::Still && wing >= 2. && s.corridor_chevron_step >= 4. {
        let color = alpha(ink.white, s.corridor_chevron_opacity);
        let mut x = s.corridor_chevron_step;
        while x < length - wing {
            let tip = (from.0 + dir.0 * x, from.1 + dir.1 * x);
            d.poly(
                &chevron(tip, dir, wing),
                s.corridor_chevron_width,
                color,
                false,
                Z_CORE,
            );
            x += s.corridor_chevron_step;
        }
    }
    if end == End::Round {
        // A half circle past the end instead of the closing edge.
        let facing = dir.1.atan2(dir.0);
        let cap = arc(
            to,
            half,
            facing - std::f32::consts::FRAC_PI_2,
            facing + std::f32::consts::FRAC_PI_2,
            12,
        );
        d.fill(s, &cap, ink.col, s.corridor_fill);
        d.poly(&cap, s.corridor_edge_width, edge, false, Z_CORE);
    } else {
        d.line(body[1], body[2], s.corridor_edge_width, edge, Z_CORE);
    }
}
/// `c` blended toward `to` by `t` (0..1), both 0xRRGGBB00.
pub(super) fn mix(c: u32, to: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let channel = |shift: u32| {
        let (x, y) = ((c >> shift) & 0xff, (to >> shift) & 0xff);
        ((x as f32 + (y as f32 - x as f32) * t).round() as u32) << shift
    };
    channel(24) | channel(16) | channel(8)
}
/// An ease in and out over 0..1.
pub(super) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// `pieces` points along a circle arc from angle `a` to `b` (radians).
pub(super) fn arc(center: Point, radius: f32, a: f32, b: f32, pieces: usize) -> Vec<Point> {
    (0..=pieces)
        .map(|i| {
            let t = a + (b - a) * i as f32 / pieces as f32;
            (center.0 + radius * t.cos(), center.1 + radius * t.sin())
        })
        .collect()
}

impl Drawing {
    pub(crate) fn line(&mut self, a: Point, b: Point, width: f32, color: u32, z: i32) {
        if self.strokes.len() < MAX_STROKES
            && [a.0, a.1, b.0, b.1, width].into_iter().all(f32::is_finite)
            && width > 0.
            && color & 0xff > 0
        {
            self.strokes.push(Stroke {
                a,
                b,
                width,
                color,
                z,
            });
        }
    }
    pub(super) fn poly(&mut self, points: &[Point], width: f32, color: u32, closed: bool, z: i32) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, color, z);
        }
        if closed && points.len() > 2 {
            self.line(points[points.len() - 1], points[0], width, color, z);
        }
    }
    /// The design's bright edge: dark under-stroke, soft glow, main stroke
    /// and a fine white core.
    pub(super) fn rim(
        &mut self,
        s: &Style,
        points: &[Point],
        width: f32,
        color: u32,
        white: u32,
        closed: bool,
    ) {
        self.poly(
            points,
            width + s.rim_ink_extra,
            alpha(s.ink, s.rim_ink_opacity),
            closed,
            Z_INK,
        );
        self.poly(
            points,
            width + s.rim_glow_extra,
            alpha(color, s.rim_glow_opacity),
            closed,
            Z_GLOW,
        );
        self.poly(points, width, alpha(color, s.rim_opacity), closed, Z_MAIN);
        self.poly(
            points,
            s.rim_core_width,
            alpha(white, s.rim_core_opacity),
            closed,
            Z_CORE,
        );
    }
    /// A translucent polygon fill from non-overlapping strips.
    pub(super) fn fill(&mut self, s: &Style, points: &[Point], color: u32, opacity: f32) {
        for (a, b, h) in strips(points, s.strip_step) {
            self.line(a, b, h, alpha(color, opacity), Z_FILL);
        }
    }
    pub(super) fn disc(&mut self, center: Point, radius: f32, color: u32) {
        if self.discs.len() < 64 && radius > 0. && center.0.is_finite() && center.1.is_finite() {
            self.discs.push(Disc {
                center,
                radius,
                color,
            });
        }
    }
    pub(super) fn dashed(
        &mut self,
        a: Point,
        b: Point,
        width: f32,
        color: u32,
        dash: f32,
        gap: f32,
    ) {
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        if length <= 0. || dash <= 0. {
            return;
        }
        for i in 0..((length / (dash + gap)).ceil() as usize).min(512) {
            let start = i as f32 * (dash + gap) / length;
            let end = ((i as f32 * (dash + gap) + dash) / length).min(1.);
            self.line(lerp(a, b, start), lerp(a, b, end), width, color, Z_MAIN);
        }
    }
    pub fn render(self, ctx: &mut StableClient<'_>, frame: CameraFrame, blockers: &[Rect]) {
        let mut strokes = self.strokes;
        for d in self.discs {
            // One native disc when it is clear of every edge; otherwise the
            // same fill from strips, which clip like any other stroke.
            let (c, r) = (d.center, d.radius);
            let bounds = Rect {
                x: c.0 - r,
                y: c.1 - r,
                w: 2. * r,
                h: 2. * r,
            };
            let v = frame.viewport;
            let inside = bounds.x >= v.x
                && bounds.y >= v.y
                && bounds.x + bounds.w <= v.x + v.w
                && bounds.y + bounds.h <= v.y + v.h;
            if inside && !blockers.iter().any(|b| b.valid() && overlaps(*b, bounds)) {
                ctx.draw_circle("UI", c.0, c.1, r, Z_FILL, d.color);
            } else {
                let circle = arc_points(c, r, r, 0., std::f32::consts::TAU);
                for (a, b, h) in strips(&circle, style().strip_step) {
                    strokes.push(Stroke {
                        a,
                        b,
                        width: h,
                        color: d.color,
                        z: Z_FILL,
                    });
                }
            }
        }
        for s in strokes {
            for (a, b) in visible(s.a, s.b, frame.viewport, blockers, s.width + 2.) {
                ctx.draw_line("UI", a.0, a.1, b.0, b.1, s.width, s.z, s.color);
            }
        }
    }
}

impl Ink {
    /// The ally colour for an area that affects allies; a skill that is
    /// not ready stays grey.
    pub(super) fn side(self, s: &Style, allies: bool, ready: bool) -> Self {
        if allies && ready {
            Self {
                col: s.ally,
                ..self
            }
        } else {
            self
        }
    }
    pub(super) fn of(s: &Style, ready: bool) -> Self {
        if ready {
            Self {
                col: s.yellow,
                white: s.white,
            }
        } else {
            Self {
                col: s.gray,
                white: s.gray,
            }
        }
    }
}
