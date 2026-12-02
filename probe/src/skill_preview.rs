//! Skill previews: geometry from the game's effect data, drawn in the
//! user's Endfield x League design (kept outside git). Every colour and
//! size comes from crate::preview_style; this file only places the pieces.
//! Live effect families supply footprints; explicit declarations are a fallback.
//! Unsupported effects retain a reach/aim guide, without guessed hits.
use crate::preview_style::{alpha, style, Style};
use crate::{
    camera::{CameraFrame, Rect},
    hud_icons, Logger,
};
use mod_api_stable::StableClient;
use serde_json::Value;
use std::{collections::HashMap, sync::OnceLock};

type Point = (f32, f32);
/// Input acquisition and area placement are deliberately independent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    Caster,
    Aim,
    Forward {
        offset: f32,
    },
    /// Where a projectile ends: the target unit for unit-targeted casts,
    /// otherwise its full flight length toward the aim.
    End {
        length: f32,
    },
    /// Where a projectile that hits nothing in flight lands: the target for
    /// unit casts, the aimed point (within its flight length) for location
    /// casts, its full flight length for direction casts.
    Landing {
        length: f32,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Circle {
        radius: f32,
    },
    Corridor {
        radius: f32,
        length: f32,
    },
    Rectangle {
        width: f32,
        height: f32,
    },
    Cone {
        radius: f32,
        cosine: f32,
    },
    /// Native Line contains absolute world endpoints, not a cast-relative vector.
    Segment {
        radius: f32,
        from: Point,
        to: Point,
    },
    Movement {
        blink: bool,
    },
    /// A shot from the caster of hit radius `radius` over `length`, known to
    /// pass through units (`pierce`) or to stop at the first one.
    Shot {
        radius: f32,
        length: f32,
        pierce: bool,
    },
    /// A ring around the caster at its basic attack range plus `extra`
    /// (Bombardier Q's cannon mode). Drawn only while that range is known.
    Reach {
        extra: f32,
    },
    /// Dancer R: `count` blades from the caster, each `length` long with hit
    /// radius `radius`, spread by the game's rule (`fan_offsets`).
    Fan {
        count: usize,
        radius: f32,
        length: f32,
        /// Each blade ends in a half circle (a projectile reaches its radius
        /// past its end; 1.5.3).
        rounded: bool,
    },
    /// `count` lines from the caster spread evenly over `degrees` in total,
    /// each with hit radius `radius` over `length` (0: the cast range);
    /// from the author's skill assignments (Harpooner R, Boomerang Hunter W).
    Spread {
        count: usize,
        radius: f32,
        length: f32,
        degrees: f32,
        /// Each line ends in a half circle (1.5.3).
        rounded: bool,
    },
    /// A jump straight back, away from the aim, `length` long (Archer W).
    Backstep {
        length: f32,
    },
    /// A line with rounded ends: everything within `radius` of the segment
    /// from where it starts to `length` toward the aim (0: the cast range).
    /// Read from the game's shape check (docs/investigation-line-hit.md):
    /// how a line hit reaches. Drawn as one shape when the author's piece
    /// asks for rounded ends (1.5.2; Kassadin W, 35 each side on a 35 line).
    Capsule {
        radius: f32,
        length: f32,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    pub shape: Shape,
    pub placement: Placement,
    /// The area affects allies (a heal, a shield), not enemies: drawn in
    /// the ally colour. False when it affects enemies, both, or is unknown.
    pub allies: bool,
    /// A projectile: the stat rules widen its drawn corridor to the width it
    /// registers (the radius plus the fixed hit margin on each side).
    pub projectile: bool,
}
/// The game's `CastingTarget` codes 0-4 are the ally targets (Ally,
/// AllyChampion, AllyChampionInCc, AllyNotSelf, AllyOnlySelf); 5-9 enemies,
/// 10-12 both, 13 none (mod-api-stable `CastingTargetV1`).
pub fn targets_allies(code: usize) -> bool {
    code as u32 <= 4
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    pub footprints: Vec<Footprint>,
    pub issues: Vec<String>,
    pub families: Vec<String>,
    /// Draw nothing for this skill, not even its range (the author's "no
    /// preview" assignment: passives and instant triggers).
    pub hidden: bool,
    /// An assignment that adds its shapes to what the game reads instead of
    /// replacing it (the author, 2026-10-21: Zook W keeps its read blast
    /// around Zook and adds the jump away the game cannot be read for).
    pub adds: bool,
    /// The author's custom preview (pieces built in the viewer, 1.5.2-dev2):
    /// drawn exactly as listed, so `main_purpose` leaves it alone.
    pub exact: bool,
}
impl Geometry {
    pub fn add(&mut self, shape: Shape, placement: Placement) {
        self.add_for(shape, placement, false);
    }
    /// A shape that is the path of a projectile (see `Footprint::projectile`).
    /// A single projectile's line has rounded ends: the game checks the
    /// projectile's circle at every step of its flight, its last one
    /// included, so it reaches its radius past the end (read from the code,
    /// docs/investigation-line-hit.md; the author's default, 2026-10-23).
    /// Fans of several projectiles keep their lines.
    pub fn add_projectile(&mut self, shape: Shape, placement: Placement) {
        let shape = match shape {
            Shape::Corridor { radius, length } | Shape::Shot { radius, length, .. } => {
                Shape::Capsule { radius, length }
            }
            // Each projectile of a fan reaches its radius past its end too
            // (1.5.3, the author's default).
            Shape::Fan {
                count,
                radius,
                length,
                ..
            } => Shape::Fan {
                count,
                radius,
                length,
                rounded: true,
            },
            Shape::Spread {
                count,
                radius,
                length,
                degrees,
                ..
            } => Shape::Spread {
                count,
                radius,
                length,
                degrees,
                rounded: true,
            },
            other => other,
        };
        self.push(shape, placement, false, true);
    }
    pub fn add_for(&mut self, shape: Shape, placement: Placement, allies: bool) {
        self.push(shape, placement, allies, false);
    }
    pub(crate) fn push(
        &mut self,
        shape: Shape,
        placement: Placement,
        allies: bool,
        projectile: bool,
    ) {
        let footprint = Footprint {
            shape,
            placement,
            allies,
            projectile,
        };
        if !self.footprints.contains(&footprint) && self.footprints.len() < 8 {
            self.footprints.push(footprint);
        }
    }
    pub fn issue(&mut self, reason: impl Into<String>) {
        let reason = reason.into();
        if !self.issues.contains(&reason) && self.issues.len() < 8 {
            self.issues.push(reason);
        }
    }
    pub fn family(&mut self, name: impl Into<String>) {
        let name = name.into();
        if !self.families.contains(&name) && self.families.len() < 16 {
            self.families.push(name);
        }
    }
    fn self_area(&self) -> bool {
        !self.footprints.is_empty()
            && self.footprints.iter().all(|f| {
                f.placement == Placement::Caster
                    && !matches!(
                        f.shape,
                        Shape::Corridor { .. }
                            | Shape::Shot { .. }
                            | Shape::Capsule { .. }
                            | Shape::Cone { .. }
                            | Shape::Movement { .. }
                            | Shape::Fan { .. }
                            | Shape::Spread { .. }
                            | Shape::Backstep { .. }
                    )
            })
    }
    /// One word for a coverage report: the shapes found ("strip+circle"),
    /// "no-area" when every effect is recognised and none has one, else
    /// "unknown:" and the first reason.
    pub fn summary(&self) -> String {
        if !self.footprints.is_empty() {
            let mut kinds: Vec<&str> = Vec::new();
            for f in &self.footprints {
                let kind = match f.shape {
                    Shape::Circle { .. } if f.allies => "ally-circle",
                    Shape::Circle { .. } => "circle",
                    Shape::Corridor { .. } | Shape::Shot { .. } => "strip",
                    Shape::Rectangle { .. } => "rectangle",
                    Shape::Cone { .. } => "cone",
                    Shape::Segment { .. } => "segment",
                    Shape::Movement { blink: true } => "blink",
                    Shape::Movement { blink: false } => "dash",
                    Shape::Reach { .. } => "reach",
                    Shape::Fan { .. } | Shape::Spread { .. } => "fan",
                    Shape::Backstep { .. } => "backstep",
                    Shape::Capsule { .. } => "capsule",
                };
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
            }
            kinds.join("+")
        } else if self.known_without_area() {
            "no-area".into()
        } else {
            let reason = self.issues.first().map_or("nothing read", String::as_str);
            format!("unknown:{}", reason.replace(' ', "_"))
        }
    }
    /// Every effect was recognised and none has an area (a self buff, a
    /// single-target shot): no direction guide is drawn for it.
    pub fn known_without_area(&self) -> bool {
        self.footprints.is_empty() && self.issues.is_empty() && !self.families.is_empty()
    }
}
/// A declared effect's `target` (or `applied_target`) names an ally group.
fn declared_allies(v: &Value) -> bool {
    ["target", "applied_target"]
        .iter()
        .filter_map(|key| v.get(key).and_then(Value::as_str))
        .any(|name| name.starts_with("Ally"))
}
static SHAPES: OnceLock<HashMap<String, [Geometry; 3]>> = OnceLock::new();
/// The controlled champion's basic attack range in thousandths of a world
/// unit (0 = unknown), for `Shape::Reach`. Written by the movement module.
static ATTACK_RANGE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The controlled champion is in the mode its reach skill toggles, so its
/// attack range already holds the extra: the version's move-blocking
/// status (Beta 2: Bombardier deployed). Written with the attack range.
static REACH_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_attack_range(range: Option<u64>) {
    ATTACK_RANGE.store(range.unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    if range.is_none() {
        set_reach_active(false);
    }
}
pub fn set_reach_active(active: bool) {
    REACH_ACTIVE.store(active, std::sync::atomic::Ordering::Relaxed);
}
/// The reach ring's radius: the attack range after the cast. Not in the
/// mode: the range plus the extra (deploying adds it). In the mode: the
/// range already holds the extra, and casting again takes it away (the
/// author, 2026-10-22, option A).
fn reach_radius(range: f32, extra: f32, active: bool) -> f32 {
    if active {
        (range - extra).max(0.)
    } else {
        range + extra
    }
}
fn attack_range() -> Option<f32> {
    let range = ATTACK_RANGE.load(std::sync::atomic::Ordering::Relaxed);
    (range > 0).then_some(range as f32 / 1000.)
}
/// The author's skill assignments (step 3 of the preview plan, 2026-10-21):
/// `%LOCALAPPDATA%\LTDirectControl\skill-overrides.json`, written by the
/// viewer (`tools/preview_viewer.py`). Keyed "<champion> <Q|W|R>".
static OVERRIDES: OnceLock<HashMap<(String, usize), Geometry>> = OnceLock::new();

// Draw order bands (higher on top): fills, dark under-strokes, glow, main
// strokes, white cores, top details.
const Z_FILL: i32 = 986;
const Z_INK: i32 = 987;
const Z_GLOW: i32 = 988;
const Z_MAIN: i32 = 989;
const Z_CORE: i32 = 990;
const Z_TOP: i32 = 991;
const MAX_STROKES: usize = 4096;
#[derive(Clone, Copy)]
struct Stroke {
    a: Point,
    b: Point,
    width: f32,
    color: u32,
    z: i32,
}
#[derive(Clone, Copy)]
struct Disc {
    center: Point,
    radius: f32,
    color: u32,
}
/// Screen-space strokes and filled discs, clipped against the viewport and
/// the UI when rendered.
#[derive(Default)]
pub struct Drawing {
    strokes: Vec<Stroke>,
    discs: Vec<Disc>,
}
pub struct Preview {
    pub origin: (u64, u64),
    pub aim: Option<(u64, u64)>,
    pub casting: u32,
    pub self_target: bool,
    /// The skill targets allies (heals, shields): its range is drawn in the
    /// pale ally colour.
    pub allies: bool,
    pub range: u64,
    pub ready: bool,
    pub geometry: Geometry,
    pub target: Option<crate::combat::Unit>,
}
/// The colours of one preview: the skill colour and its white detail, both
/// gray while the skill is unavailable.
#[derive(Clone, Copy)]
struct Ink {
    col: u32,
    white: u32,
}
/// A skillshot's hit corridor: a faint full-width body with thin white
/// edges (the direction arrow is drawn separately).
/// How a strip ends (fans of lines and fixed-position lines; a single line
/// is a lane, `lane`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// Not a direction of travel (absolute endpoints): closed, no chevrons.
    Still,
    /// A direction of travel: chevrons along it and a thin closing edge.
    Plain,
    /// A direction of travel ending in a half circle (a fan's projectile).
    Round,
}

/// A single line skill: the author's design "Aurum"
/// (`design/previews/skillshot-aurum.svg`, 1.5.3-dev1). A lane from just
/// ahead of the caster to the end of the line, `half` out on each side, in
/// screen px: a soft fill that fades in near the caster, two thin crescents,
/// a bright edge (shadow, glow and a core that brightens toward the end) with
/// a pale inner edge, dots and small stars along the centre, a star on each
/// edge and one at the tip. `rounded`: a half circle past the end (a line
/// hit or a projectile, which reach that far) with a fine ring inside it;
/// otherwise a straight end. Nothing behind the caster (the author,
/// 2026-10-23). The design's sizes are scaled to each skill: the start gap,
/// the fade-in and the crescents with the line's length, the inner edge and
/// ring with its width; edge widths and stars are fixed px.
/// A skill lane's shared geometry (`lane`): the axis from the caster, the
/// faded root and the colours.
#[derive(Clone, Copy)]
struct LaneFrame {
    from: Point,
    to: Point,
    dir: Point,
    length: f32,
    facing: f32,
    half: f32,
    rounded: bool,
    start: f32,
    fade: f32,
    body: f32,
    gold: u32,
    pale: u32,
    deep: u32,
}
impl LaneFrame {
    /// `t` along the lane from the caster, `side` across it.
    fn at(&self, t: f32, side: f32) -> Point {
        (
            self.from.0 + self.dir.0 * t - self.dir.1 * side,
            self.from.1 + self.dir.1 * t + self.dir.0 * side,
        )
    }
    /// The `i`th of the eight pieces of the faded root.
    fn piece(&self, i: usize) -> (f32, f32) {
        (
            self.start + self.fade * i as f32 / 8.,
            self.start + self.fade * (i + 1) as f32 / 8.,
        )
    }
    /// The half circle past the end, of radius `r`.
    fn cap(&self, r: f32, pieces: usize) -> Vec<Point> {
        use std::f32::consts::FRAC_PI_2;
        arc(
            self.to,
            r,
            self.facing - FRAC_PI_2,
            self.facing + FRAC_PI_2,
            pieces,
        )
    }
}

/// The lane's fill (fading in over the root, a half disc past a rounded
/// end) and two thin crescents near the root.
fn lane_fill(d: &mut Drawing, s: &Style, l: &LaneFrame) {
    let LaneFrame {
        length,
        facing,
        half,
        rounded,
        start,
        body,
        gold,
        pale,
        to,
        ..
    } = *l;
    let at = |t: f32, side: f32| l.at(t, side);
    let piece = |i: usize| l.piece(i);
    let root = |i: usize| smooth((i as f32 + 0.5) / 8.);
    let cap = |r: f32, pieces: usize| l.cap(r, pieces);
    // Fill: fading in over the root, then even; a half disc past the end.
    for i in 0..8 {
        let (a, b) = piece(i);
        d.line(
            at(a, 0.),
            at(b, 0.),
            2. * half,
            alpha(gold, s.lane_fill * root(i)),
            Z_FILL,
        );
    }
    d.line(
        at(body, 0.),
        to,
        2. * half,
        alpha(gold, s.lane_fill),
        Z_FILL,
    );
    if rounded {
        d.fill(s, &cap(half, 16), gold, s.lane_cap_fill);
    }
    // Two thin crescents near the root, bulging toward the end: only on a
    // lane long for its width (a short wide one, Kassadin W, would be all
    // crescent).
    let rr = 1.25 * half;
    let bend = (half / rr).asin();
    for (share, opacity) in [
        (0.17, s.lane_crescent_opacity),
        (0.34, 0.8 * s.lane_crescent_opacity),
    ] {
        let x0 = start + share * (length - start);
        if length - start >= 3. * half && x0 + 0.5 * half < length {
            let c = at(x0 - rr * bend.cos(), 0.);
            let points = arc(c, rr, facing - bend, facing + bend, 10);
            d.poly(
                &points,
                s.lane_crescent_width,
                alpha(pale, opacity),
                false,
                Z_CORE,
            );
        }
    }
}

/// The lane's outer edges (shadow and glow) and its core line, along both
/// sides and round or across the end.
fn lane_edges(d: &mut Drawing, s: &Style, l: &LaneFrame) {
    let LaneFrame {
        length,
        half,
        rounded,
        body,
        gold,
        deep,
        ..
    } = *l;
    let at = |t: f32, side: f32| l.at(t, side);
    let piece = |i: usize| l.piece(i);
    let root = |i: usize| smooth((i as f32 + 0.5) / 8.);
    let cap = |r: f32, pieces: usize| l.cap(r, pieces);
    // The outer edge on both sides, and round the end or across it.
    let end_edge = |d: &mut Drawing, width: f32, color: u32, z: i32| {
        if rounded {
            d.poly(&cap(half, 16), width, color, false, z);
        } else {
            d.line(at(length, -half), at(length, half), width, color, z);
        }
    };
    for (width, color, opacity, cap_opacity, z) in [
        (
            s.lane_shadow_width,
            s.ink,
            s.lane_shadow_opacity,
            s.lane_shadow_cap_opacity,
            Z_INK,
        ),
        (
            s.lane_glow_width,
            gold,
            s.lane_glow_opacity,
            s.lane_glow_cap_opacity,
            Z_GLOW,
        ),
    ] {
        for side in [-half, half] {
            for i in 0..8 {
                let (a, b) = piece(i);
                d.line(
                    at(a, side),
                    at(b, side),
                    width,
                    alpha(color, opacity * root(i)),
                    z,
                );
            }
            d.line(
                at(body, side),
                at(length, side),
                width,
                alpha(color, opacity),
                z,
            );
        }
        end_edge(d, width, alpha(color, cap_opacity), z);
    }
    let pieces = 24;
    let step = (length - body) / pieces as f32;
    for side in [-half, half] {
        for i in 0..8 {
            let (a, b) = piece(i);
            d.line(
                at(a, side),
                at(b, side),
                s.lane_core_width,
                alpha(deep, root(i)),
                Z_MAIN,
            );
        }
        for j in 0..pieces {
            let a = body + step * j as f32;
            let b = if j + 1 == pieces {
                length
            } else {
                a + step + 0.4
            };
            let color = mix(deep, gold, (j as f32 + 0.5) / pieces as f32);
            d.line(
                at(a, side),
                at(b, side),
                s.lane_core_width,
                alpha(color, 1.),
                Z_MAIN,
            );
        }
    }
    end_edge(d, s.lane_core_width, alpha(gold, 1.), Z_MAIN);
}

/// The pale inner edge, the ring inside a rounded end, the dots along the
/// centre and the stars.
fn lane_details(d: &mut Drawing, s: &Style, l: &LaneFrame) {
    let LaneFrame {
        length,
        half,
        rounded,
        start,
        fade,
        body,
        gold,
        pale,
        to,
        ..
    } = *l;
    let at = |t: f32, side: f32| l.at(t, side);
    let cap = |r: f32, pieces: usize| l.cap(r, pieces);
    // A pale inner edge, brightening toward the end.
    let inset = half - s.lane_inner_inset;
    if inset > 2. {
        for side in [-inset, inset] {
            for i in 0..4 {
                let (a, b) = (
                    body + (length - body) * i as f32 / 4.,
                    body + (length - body) * (i + 1) as f32 / 4.,
                );
                let opacity = s.lane_inner_opacity * (i + 1) as f32 / 4.;
                d.line(
                    at(a, side),
                    at(b, side),
                    s.lane_inner_width,
                    alpha(pale, opacity),
                    Z_CORE,
                );
            }
        }
        if rounded {
            d.poly(
                &cap(inset, 14),
                s.lane_inner_width,
                alpha(pale, s.lane_inner_cap_opacity),
                false,
                Z_CORE,
            );
        }
    }
    // A fine ring inside the rounded end.
    let ring = s.lane_ring_scale * half;
    if rounded && ring >= 3. {
        let points = arc(to, ring, 0., std::f32::consts::TAU, 24);
        d.poly(
            &points,
            s.lane_ring_width,
            alpha(pale, s.lane_ring_opacity),
            false,
            Z_CORE,
        );
    }
    // Dots along the centre, growing and brightening toward the end.
    let (c0, c1) = (
        start + 0.9 * fade,
        length - if rounded { ring } else { 0. } - 6.,
    );
    if c1 > c0 && s.lane_dot_step >= 2. {
        let mut p = c0;
        while p < c1 {
            let k = (p - c0) / (c1 - c0);
            let r = 0.9 + 0.7 * k;
            d.line(
                at(p - r, 0.),
                at(p + r, 0.),
                2. * r,
                alpha(pale, 0.25 + 0.6 * k),
                Z_CORE,
            );
            p += s.lane_dot_step;
        }
        for k in [0.34, 0.67] {
            star(
                d,
                s,
                at(c0 + k * (c1 - c0), 0.),
                s.lane_star * (0.8 + 0.6 * k),
                gold,
                0.65 + 0.3 * k,
            );
        }
    }
    let x = start + 0.6 * (length - start);
    for side in [-half, half] {
        star(d, s, at(x, side), s.lane_star, gold, s.lane_star_opacity);
    }
    let tip = if rounded { length + half } else { length };
    star(d, s, at(tip, 0.), s.lane_tip_star, gold, 1.);
}

fn lane(d: &mut Drawing, s: &Style, from: Point, to: Point, half: f32, rounded: bool, ink: Ink) {
    let Some(dir) = unit_vector(from, to) else {
        return;
    };
    let length = (to.0 - from.0).hypot(to.1 - from.1);
    let facing = dir.1.atan2(dir.0);
    let gold = ink.col;
    let pale = mix(ink.col, ink.white, s.lane_pale);
    let deep = mix(s.ink, gold, s.lane_core_deep);
    let start = s.lane_start.min(0.2 * length);
    let fade = s.lane_fade.min(0.3 * (length - start)).max(0.);
    let body = start + fade;
    let l = LaneFrame {
        from,
        to,
        dir,
        length,
        facing,
        half,
        rounded,
        start,
        fade,
        body,
        gold,
        pale,
        deep,
    };
    lane_fill(d, s, &l);
    lane_edges(d, s, &l);
    lane_details(d, s, &l);
}

mod compose;
mod ink;
mod reading;
mod shapes;
pub(crate) use compose::{drawing, hover_drawing};
#[cfg(test)]
use compose::{ring_radius, spread_offsets};
use compose::{turned, visible};
pub(crate) use ink::strips;
use ink::{
    arc, arc_points, area, cone, corridor_body, endpoint, grip, lerp, mix, placed, range_color,
    range_ring, smooth, unit_vector,
};
pub(crate) use reading::{assigned, geometry, initialize, main_purpose, resolve, with_assignment};
#[cfg(test)]
use reading::{combine, number, skills};
use shapes::{beyond, blink, cast_cue, chevron, cone_area, dash, star, target_marker, wall};

#[cfg(test)]
use compose::fan_offsets;
#[cfg(test)]
use ink::corridor;
#[cfg(test)]
mod tests;
