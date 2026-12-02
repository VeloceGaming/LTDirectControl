//! Borrowed effect-family reader. Effects are recognised by the address of
//! their `apply` method (vtable +0x20) and their size, both listed in the
//! game version's `effects` table.
//! No native code is invoked and no native address leaves this callback.
use super::super::effects::*;
use crate::skill_preview::{targets_allies, Geometry, Placement, Shape};

/// The caster's current stack (stat block `stack`, entity +0x648, just
/// before its position at +0x658): Dancer R's extra blades. Set by `read`.
use super::skill_numbers::ENTITY_STACK;
thread_local! {
    static CASTER_STACK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
/// A champion's body radius (game setting `champion_radius`, 10000): the
/// sweep of a timed dash, whose own hit width is not in its payload.
const CHAMPION_RADIUS: f32 = 10.;
fn distance(value: u64) -> Option<f32> {
    (value > 0 && value <= 1_000_000).then_some(value as f32 / 1000.)
}
fn coordinate(value: u64) -> Option<f32> {
    (value <= 10_000_000).then_some(value as f32 / 1000.)
}
/// Current collision consumer, not just the older named enum layout, establishes
/// tag order and the DirDot cosine threshold (its old field name is `range`).
fn shape(words: [u64; 6]) -> Option<Shape> {
    Some(match words[0] {
        0 => Shape::Circle {
            radius: distance(words[1])?,
        },
        1 => Shape::Segment {
            radius: distance(words[1])?,
            from: (coordinate(words[2])?, coordinate(words[3])?),
            to: (coordinate(words[4])?, coordinate(words[5])?),
        },
        2 => Shape::Rectangle {
            width: distance(words[1])?,
            height: distance(words[2])?,
        },
        3 => {
            let cosine = words[2] as i64;
            if !(-1000..=1000).contains(&cosine) {
                return None;
            }
            Shape::Cone {
                radius: distance(words[1])?,
                cosine: cosine as f32 / 1000.,
            }
        }
        _ => return None,
    })
}

unsafe fn word(address: usize) -> usize {
    std::ptr::read_unaligned(address as *const usize)
}

/// Caller proves that `arc` is a borrowed Arc<dyn EffectType> from the selected
/// live actor. Only recognized game-owned tables authorize payload traversal.
unsafe fn effect(
    base: usize,
    arc: usize,
    table: usize,
    inherited: Placement,
    out: &mut Geometry,
    nodes: &mut usize,
    depth: usize,
) {
    if depth > 8 || *nodes >= 48 {
        out.issue("native tree limit");
        return;
    }
    *nodes += 1;
    // Exact executable's read-only data section. Foreign DLL effects are opaque.
    let Some(rva) = table.checked_sub(base) else {
        out.issue("foreign effect table");
        return;
    };
    if !RDATA_TABLE_BOUNDS.contains(&rva) || !table.is_multiple_of(8) || arc == 0 {
        out.issue("unrecognized effect table");
        return;
    }
    let size = word(table + 8);
    let align = word(table + 16);
    let apply = word(table + 0x20).checked_sub(base);
    if align != 8 {
        out.issue("unrecognized effect alignment");
        return;
    }
    let object = arc + 16; // Current Combine apply computes this Arc payload offset.
    payload(base, object, apply, size, inherited, out, nodes, depth);
}
/// (payload, apply rva, size) of a game-owned effect, without recording
/// anything; None where `effect` would refuse it.
unsafe fn peek(base: usize, arc: usize, table: usize) -> Option<(usize, usize, usize)> {
    let rva = table.checked_sub(base)?;
    (RDATA_TABLE_BOUNDS.contains(&rva)
        && table.is_multiple_of(8)
        && arc != 0
        && word(table + 16) == 8)
        .then(|| {
            Some((
                arc + 16,
                word(table + 0x20).checked_sub(base)?,
                word(table + 8),
            ))
        })
        .flatten()
}
/// A timed dash among a Combine's direct effects, directly or inside a
/// Delayed: (tick it ends, length).
unsafe fn timed_dash(base: usize, arc: usize, table: usize) -> Option<(usize, f32)> {
    let dash = |object: usize| {
        let ticks = word(object + 32);
        distance((word(object + 24) as u64).saturating_mul(ticks as u64)).map(|l| (ticks, l))
    };
    match peek(base, arc, table)? {
        (object, RUSH_TIME, 56) => dash(object),
        (object, DELAYED, 32) => {
            let (cap, ptr, len) = (word(object), word(object + 8), word(object + 16));
            if len > 32 || len > cap || (len > 0 && (ptr == 0 || !ptr.is_multiple_of(8))) {
                return None;
            }
            let delay = word(object + 24);
            (0..len).find_map(
                |i| match peek(base, word(ptr + i * 16), word(ptr + i * 16 + 8))? {
                    (child, RUSH_TIME, 56) => {
                        dash(child).map(|(t, l)| (delay.saturating_add(t), l))
                    }
                    _ => None,
                },
            )
        }
        _ => None,
    }
}
/// Where a footprint lands when its effect runs after the caster dashed
/// `length` toward the aim: caster-relative places move to the dash end.
fn after_dash(p: Placement, length: f32) -> Placement {
    match p {
        Placement::Caster => Placement::End { length },
        Placement::End { length: l } => Placement::End { length: length + l },
        // Dropped at the caster's feet (Candygel R's pools: range 1).
        Placement::Landing { length: l } if l < 2. => Placement::End { length },
        other => other,
    }
}
/// Where a footprint lands when its effect goes with a move to the aimed
/// point or onto the target unit: a circle around the caster is around where
/// the caster lands (the author, 2026-10-21: Pole Warrior W lands like
/// League's Fizz E; Invincible R slams where she lands; Nightmare W's landing
/// circle). A line or cone keeps its own placement, as in the champion-file
/// reader (`skill_preview::to_landing`).
fn at_landing(shape: Shape, p: Placement) -> Placement {
    match (p, shape) {
        (Placement::Caster, Shape::Circle { .. }) => Placement::Aim,
        (other, _) => other,
    }
}
/// A move to the aimed point or onto the target unit among a list's effects
/// (a rush to the clicked unit too: Lancer W, Tale W).
unsafe fn is_move(base: usize, arc: usize, table: usize) -> bool {
    matches!(
        peek(base, arc, table),
        Some((_, MOVE, 40)) | Some((_, MOVE_TO_TARGET, 40)) | Some((_, RUSH_TO_TARGET, 32))
    )
}
/// One effect of a list holding a move: its footprints around the caster
/// happen where the caster lands.
#[allow(clippy::too_many_arguments)]
unsafe fn beside_move(
    base: usize,
    arc: usize,
    table: usize,
    inherited: Placement,
    out: &mut Geometry,
    nodes: &mut usize,
    depth: usize,
) {
    let mut moved = Geometry::default();
    effect(base, arc, table, inherited, &mut moved, nodes, depth);
    landed(moved, out);
}
/// `moved`'s footprints at the landing point, with its issues and families.
fn landed(moved: Geometry, out: &mut Geometry) {
    for f in moved.footprints {
        out.push(
            f.shape,
            at_landing(f.shape, f.placement),
            f.allies,
            f.projectile,
        );
    }
    for issue in moved.issues {
        out.issue(issue);
    }
    for family in moved.families {
        out.family(family);
    }
}
/// A Combine's effects. Effects delayed until a timed dash among them has
/// finished happen where the dash ends (Candygel R: a pool at each end);
/// effects beside a move happen where the caster lands.
unsafe fn combine(
    base: usize,
    at: usize,
    inherited: Placement,
    out: &mut Geometry,
    nodes: &mut usize,
    depth: usize,
) {
    let (cap, ptr, len) = (word(at), word(at + 8), word(at + 16));
    if len > 32 || len > cap || (len > 0 && (ptr == 0 || !ptr.is_multiple_of(8))) {
        out.issue("invalid native effect vector");
        return;
    }
    let items: Vec<(usize, usize)> = (0..len)
        .map(|i| (word(ptr + i * 16), word(ptr + i * 16 + 8)))
        .collect();
    let dash = items
        .iter()
        .find_map(|&(arc, table)| timed_dash(base, arc, table));
    let mover = items.iter().any(|&(arc, table)| is_move(base, arc, table));
    for &(arc, table) in &items {
        if mover && !is_move(base, arc, table) {
            beside_move(base, arc, table, inherited, out, nodes, depth + 1);
            continue;
        }
        let delay = match peek(base, arc, table) {
            Some((object, DELAYED, 32)) => Some(word(object + 24)),
            _ => None,
        };
        match (dash, delay) {
            (Some((end, length)), Some(delay)) if delay >= end => {
                let mut moved = Geometry::default();
                effect(base, arc, table, inherited, &mut moved, nodes, depth + 1);
                for f in moved.footprints {
                    out.add_for(f.shape, after_dash(f.placement, length), f.allies);
                }
                for issue in moved.issues {
                    out.issue(issue);
                }
                for family in moved.families {
                    out.family(family);
                }
            }
            _ => effect(base, arc, table, inherited, out, nodes, depth + 1),
        }
    }
}
/// The effects of a native `Vec<Arc<dyn EffectType>>` at `at` (cap, ptr, len).
unsafe fn children(
    base: usize,
    at: usize,
    inherited: Placement,
    out: &mut Geometry,
    nodes: &mut usize,
    depth: usize,
) {
    let (cap, ptr, len) = (word(at), word(at + 8), word(at + 16));
    if len > 32 || len > cap || (len > 0 && (ptr == 0 || !ptr.is_multiple_of(8))) {
        out.issue("invalid native effect vector");
        return;
    }
    let items: Vec<(usize, usize)> = (0..len)
        .map(|i| (word(ptr + i * 16), word(ptr + i * 16 + 8)))
        .collect();
    let mover = items.iter().any(|&(arc, table)| is_move(base, arc, table));
    for &(arc, table) in &items {
        if mover && !is_move(base, arc, table) {
            beside_move(base, arc, table, inherited, out, nodes, depth + 1);
        } else {
            effect(base, arc, table, inherited, out, nodes, depth + 1);
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn payload(
    base: usize,
    object: usize,
    apply: Option<usize>,
    size: usize,
    inherited: Placement,
    out: &mut Geometry,
    nodes: &mut usize,
    depth: usize,
) {
    match (apply, size) {
        (Some(COMBINE), 24) => {
            out.family("native Combine");
            combine(base, object, inherited, out, nodes, depth);
        }
        (Some(DELAYED), 32) => {
            // Delayed { effects, delay }: the delayed effects keep the placement.
            out.family("native Delayed");
            children(base, object, inherited, out, nodes, depth);
        }
        (Some(RANGE_PERIOD), 152) => {
            // A lingering area: the same shape words as a projectile.
            out.family("native RangePeriodProjectile");
            let words = std::array::from_fn(|i| word(object + i * 8) as u64);
            if let Some(shape) = shape(words) {
                // Its last word (18) is who the area affects.
                out.add_for(shape, inherited, targets_allies(word(object + 144)));
            } else {
                out.issue("native period area shape unresolved");
            }
        }
        (Some(CHAMPION_SKILL), 160) => {
            out.family("native ChampionSkill");
            let at = |i: usize| distance(word(object + i * 8) as u64);
            let strip = |radius: Option<f32>, out: &mut Geometry| match (radius, at(0)) {
                (Some(radius), Some(length)) => {
                    out.add(Shape::Corridor { radius, length }, Placement::Caster)
                }
                _ => out.issue("invalid native champion skill strip"),
            };
            match word(object + 0x98) as u8 {
                // Ferryman Q (stops at the first unit), Hypnotist Q (passes
                // through): a shot of hit radius word 1 over the range.
                tag @ (4 | 12) => match (at(1), at(0)) {
                    (Some(radius), Some(length)) => out.add_projectile(
                        Shape::Shot {
                            radius,
                            length,
                            pierce: tag == 12,
                        },
                        Placement::Caster,
                    ),
                    _ => out.issue("invalid native champion skill shot"),
                },
                // Gladiator W, Ferryman W: a strip from the caster toward
                // the aim, up to the range long (read for Ferryman W).
                1 | 6 => strip(at(6), out),
                // Bombardier W and R, Hypnotist W and R: a circle at the aim.
                9 | 10 | 14 | 15 => match at(4) {
                    Some(radius) => out.add(Shape::Circle { radius }, inherited),
                    None => out.issue("invalid native champion skill radius"),
                },
                // Bombardier Q: a cannon at the aim; he then attacks from
                // further away without moving.
                8 => {
                    out.add(
                        Shape::Circle {
                            radius: CHAMPION_RADIUS,
                        },
                        inherited,
                    );
                    if let Some(extra) = at(12) {
                        out.add(Shape::Reach { extra }, Placement::Caster);
                    }
                }
                // Gladiator R, Ferryman R: one unit, no area.
                2 | 7 => {}
                // Gladiator Q (a ring-shaped cone) and unused numbers.
                _ => out.issue("native champion skill shape not read"),
            }
        }
        (Some(RUSH), 56) => {
            // Dash toward the aim that stops at the first unit it hits:
            // { applied effects, radius, _, speed }. Its length is the cast range.
            out.family("native Rush");
            match distance(word(object + 24) as u64) {
                Some(radius) => out.add(Shape::Corridor { radius, length: 0. }, Placement::Caster),
                None => out.issue("invalid native dash width"),
            }
        }
        (Some(MOVE), 40) => {
            // Movement to the aimed point: { effects, speed, maximum distance }.
            // Its effects happen on arrival (Nightmare W's landing circle).
            out.family("native MoveTo");
            out.add(Shape::Movement { blink: false }, Placement::Aim);
            let mut on_arrival = Geometry::default();
            children(base, object, Placement::Aim, &mut on_arrival, nodes, depth);
            landed(on_arrival, out);
        }
        (Some(RANGE_PROJECTILE), 120) => {
            // An area at its placement after a delay: { shape (words 0-5),
            // name, hit effects (words 9-11), delay, apply, target }. The hit
            // effects apply to units already hit, so they are not followed.
            out.family("native RangeProjectile");
            let words = std::array::from_fn(|i| word(object + i * 8) as u64);
            match shape(words) {
                Some(shape) => out.add_for(shape, inherited, targets_allies(word(object + 112))),
                None => out.issue("native range projectile shape unresolved"),
            }
        }
        (Some(PARABOLIC), 168) => {
            // A lobbed shot landing at its placement: { shape (words 0-5),
            // name, range-effect name, applied effects, landing effects
            // (words 15-17), travel time, range, target }. It passes over
            // units on the way, so only the landing area is drawn.
            out.family("native ParabolicProjectile");
            let words = std::array::from_fn(|i| word(object + i * 8) as u64);
            match shape(words) {
                Some(shape) => out.add_for(shape, inherited, targets_allies(word(object + 160))),
                None => out.issue("native parabolic shape unresolved"),
            }
            children(base, object + 120, inherited, out, nodes, depth);
        }
        _ => champion_payload(base, object, apply, size, inherited, out, nodes, depth),
    }
}
/// `payload`, continued: timed dashes, buff variants and the
/// champion-specific effects (ultimates, the line hit).
#[allow(clippy::too_many_arguments)]
unsafe fn champion_payload(
    base: usize,
    object: usize,
    apply: Option<usize>,
    size: usize,
    inherited: Placement,
    out: &mut Geometry,
    nodes: &mut usize,
    depth: usize,
) {
    match (apply, size) {
        (Some(RUSH_TIME), 56) => {
            // A dash for a fixed time: { applied effects, speed, ticks, range,
            // flags }. Its length is speed x ticks. With effects on units it
            // hits it sweeps the body (a corridor); without any it hits
            // nothing (Candygel R's slide) and is drawn as movement.
            out.family("native RushTime");
            let length = (word(object + 24) as u64).saturating_mul(word(object + 32) as u64);
            match distance(length) {
                Some(length) if word(object + 16) > 0 => out.add(
                    Shape::Corridor {
                        radius: CHAMPION_RADIUS,
                        length,
                    },
                    Placement::Caster,
                ),
                Some(length) => {
                    out.add(Shape::Movement { blink: false }, Placement::End { length })
                }
                None => out.issue("invalid native timed dash"),
            }
        }
        (Some(SWITCH_BY_BUFF), 56) => {
            // { buff name, effect without the buff, effect with it }. The
            // caster's buffs are not read here: preview the usual branch.
            out.family("native SwitchByBuff");
            effect(
                base,
                word(object + 24),
                word(object + 32),
                inherited,
                out,
                nodes,
                depth + 1,
            );
        }
        (Some(ICE_MAGE_ULT), 88) => {
            // { range, attack, ratio, cosine x1000, half angle (deg),
            // knockback speed/ticks, slow, slow ticks, silence, sweep }: a
            // cone swept from the caster toward the aim.
            out.family("native IceMage ult");
            let cosine = word(object + 24) as i64;
            match distance(word(object) as u64).filter(|_| (-1000..=1000).contains(&cosine)) {
                Some(radius) => out.add(
                    Shape::Cone {
                        radius,
                        cosine: cosine as f32 / 1000.,
                    },
                    Placement::Caster,
                ),
                None => out.issue("invalid native ice mage cone"),
            }
        }
        (Some(BARD_ULT), 80) => {
            // { range, attack/speed/power boosts, ratio, armour and resist
            // reduction, channel ticks, period }: an aura around the bard.
            out.family("native Bard ult");
            match distance(word(object) as u64) {
                Some(radius) => out.add(Shape::Circle { radius }, Placement::Caster),
                None => out.issue("invalid native bard aura"),
            }
        }
        (Some(EXORCIST_ULT), 48) => {
            // { attack, ratio, damage per buff, its ratio, range, delay }: an
            // area of `range` where the cast lands (its cast range is separate).
            out.family("native Exorcist ult");
            match distance(word(object + 32) as u64) {
                Some(radius) => out.add(Shape::Circle { radius }, inherited),
                None => out.issue("invalid native exorcist area"),
            }
        }
        (Some(DANCER_ULT), 80) => {
            // { attack, ratio, return attack, its ratio, range, hit radius,
            // speed, base count, max count, _ }: blades fanned from the
            // caster; count = min(max, base + the caster's stack).
            out.family("native Dancer ult");
            let count = (word(object + 56) + CASTER_STACK.with(|c| c.get())).min(word(object + 64));
            match (
                distance(word(object + 32) as u64),
                distance(word(object + 40) as u64),
            ) {
                (Some(length), Some(radius)) if (1..=16).contains(&count) => out.add_projectile(
                    // A projectile per blade: rounded tips (add_projectile).
                    Shape::Fan {
                        count,
                        radius,
                        length,
                        rounded: true,
                    },
                    Placement::Caster,
                ),
                _ => out.issue("invalid native dancer fan"),
            }
        }
        (Some(RUSH_TO_TARGET), 32) => {
            out.family("native RushToTarget");
            out.add(Shape::Movement { blink: false }, Placement::Aim);
        }
        (Some(SWORDMAN_ULT), 88) => {
            // The game's line hit (data files: `LineRangeProjectile`, e.g.
            // Bulldozer Q; also Swordman R). Read from its apply (0.6.4
            // 0x1705730, 0.6.5 0x1537f40, 1.5.2-dev1): it hits the game's
            // segment shape (tag 1) from the caster to `length` (word 7)
            // ahead, with word 6 (`width` in the files) as the segment's
            // RADIUS, so the line is twice word 6 wide. Before 1.5.2-dev1 the
            // mod took word 6 as the full width and drew half the area (the
            // author, 2026-10-22: Bulldozer Q's push area is much wider).
            // It reaches `radius` past both ends of its segment too (the
            // shape check, docs/investigation-line-hit.md): rounded ends by
            // default (the author, 2026-10-23, after Taliyah R hit a monster
            // just past the drawn end).
            out.family("native Swordman ult");
            match (
                distance(word(object + 48) as u64),
                distance(word(object + 56) as u64),
            ) {
                (Some(radius), Some(length)) => {
                    out.add(Shape::Capsule { radius, length }, Placement::Caster)
                }
                _ => out.issue("invalid native swordman dash"),
            }
        }
        _ => area_payload(base, object, apply, size, out, nodes, depth),
    }
}
/// `payload`, continued: shots, moves onto a unit, range areas,
/// projectiles, lines, and the effects with no area to draw. None of
/// them keeps the parent's placement, so it is not passed on.
unsafe fn area_payload(
    base: usize,
    object: usize,
    apply: Option<usize>,
    size: usize,
    out: &mut Geometry,
    nodes: &mut usize,
    depth: usize,
) {
    match (apply, size) {
        (Some(GAMBLER_Q), 64) => {
            out.family("native Gambler Q");
            match (
                distance(word(object + 56) as u64),
                distance(word(object + 40) as u64),
            ) {
                (Some(radius), Some(length)) => {
                    out.add_projectile(Shape::Corridor { radius, length }, Placement::Caster)
                }
                _ => out.issue("invalid native gambler shot"),
            }
        }
        (Some(MOVE_TO_TARGET), 40) => {
            // Movement onto the target unit: { applied effects, speed, _ }; the
            // effects happen on arrival.
            out.family("native MoveToTarget");
            out.add(Shape::Movement { blink: false }, Placement::Aim);
            let mut on_arrival = Geometry::default();
            children(base, object, Placement::Aim, &mut on_arrival, nodes, depth);
            landed(on_arrival, out);
        }
        (Some(RANGE), 96) => {
            out.family("native RangeEffect");
            let placement = match word(object) {
                0 => Placement::Caster,
                1 => {
                    let offset = word(object + 8);
                    if offset > 1_000_000 {
                        out.issue("invalid native forward offset");
                        return;
                    }
                    Placement::Forward {
                        offset: offset as f32 / 1000.,
                    }
                }
                _ => {
                    out.issue("native range placement unresolved");
                    return;
                }
            };
            let words = std::array::from_fn(|i| word(object + 16 + i * 8) as u64);
            if let Some(shape) = shape(words) {
                if matches!(shape, Shape::Cone { .. }) && placement == Placement::Caster {
                    out.issue("native DirDot facing unresolved at caster center");
                } else {
                    // { placement, offset, shape (6 words), effects (3),
                    // target }: the last word is who the area affects.
                    out.add_for(shape, placement, targets_allies(word(object + 88)));
                }
            } else {
                out.issue("native range shape unresolved");
            }
            // Its children apply to already-hit units; their geometry must not
            // be moved to the original cursor/caster by flattening the tree.
        }
        (Some(LINEAR), 152) => {
            out.family("native LinearProjectile");
            let tag = word(object);
            if tag != 0 {
                out.issue("noncircle projectile sweep unresolved");
                return;
            }
            let radius = word(object + 8);
            match distance(word(object + 128) as u64).filter(|_| radius <= 1_000_000) {
                Some(length) => {
                    // Effects on each unit hit on the way (words 9-11). Without
                    // any, nothing stops or is hit in flight (Bomber Q/W, Poison
                    // Dart Hunter Q): no corridor, and the end effects land
                    // where the cast is aimed. Otherwise the path is a corridor
                    // (radius 0 is still drawn as a line) and the end effects
                    // happen at its end.
                    let hits_in_flight = word(object + 88) > 0;
                    if hits_in_flight {
                        out.add_projectile(
                            Shape::Corridor {
                                radius: radius as f32 / 1000.,
                                length,
                            },
                            Placement::Caster,
                        );
                    }
                    let end = if hits_in_flight {
                        Placement::End { length }
                    } else {
                        Placement::Landing { length }
                    };
                    // End effects (words 12-14).
                    children(base, object + 96, end, out, nodes, depth);
                }
                None => out.issue("invalid native projectile dimensions"),
            }
        }
        (Some(WHIP_LINE), 88) => {
            // Dedicated effect, identified by implementation rather than champion
            // name. Constructor and launch consumer copy these live parameters.
            out.family("native WhipMasterUlt line");
            if let (Some(length), Some(radius)) = (
                distance(word(object + 24) as u64),
                distance(word(object + 32) as u64),
            ) {
                out.add(Shape::Corridor { radius, length }, Placement::Caster);
            } else {
                out.issue("invalid native channel line dimensions");
            }
        }
        (Some(apply), size) if NO_AREA.iter().any(|(a, s, _)| *a == apply && *s == size) => {
            let name = NO_AREA
                .iter()
                .find(|(a, _, _)| *a == apply)
                .map_or("", |n| n.2);
            out.family(format!("native {name}"));
        }
        _ => {
            let label = apply.map_or_else(
                || "foreign apply".to_owned(),
                |r| format!("apply={r:x} size={size}"),
            );
            out.family(format!("opaque {label}"));
            out.issue(format!("unsupported native {label}"));
        }
    }
}

/// Used only after native_adapter's owned_entity/worker/build checks. The cached
/// Option<Effect> has an Arc in its first two words; no object is constructed.
pub unsafe fn read(base: usize, entity: usize, offset: usize) -> Geometry {
    let mut result = Geometry::default();
    let mut nodes = 0;
    CASTER_STACK.with(|c| c.set(word(entity + ENTITY_STACK).min(64)));
    effect(
        base,
        word(entity + offset),
        word(entity + offset + 8),
        Placement::Aim,
        &mut result,
        &mut nodes,
        0,
    );
    result
}

/// 0.70 diagnostic inventory: one skill's effect tree as text, with every
/// node's apply function, size and raw payload words, so unknown effect
/// layouts can be matched against known values offline. A child is followed
/// only where a game-owned effect table sits beside its pointer (an
/// `Arc<dyn EffectType>`), and only into memory `readable` confirms.
pub unsafe fn dump(
    base: usize,
    entity: usize,
    offset: usize,
    readable: &dyn Fn(usize, usize) -> bool,
) -> Option<String> {
    let mut out = String::new();
    let mut nodes = 0;
    let arc = word(entity + offset);
    let table = word(entity + offset + 8);
    effect_table(base, table)?;
    dump_node(base, arc, table, readable, &mut out, &mut nodes, 0);
    Some(out)
}
/// (size, apply rva) of a plausible game-owned effect vtable.
unsafe fn effect_table(base: usize, table: usize) -> Option<(usize, usize)> {
    let rva = table.checked_sub(base)?;
    if !RDATA_TABLE_BOUNDS.contains(&rva) || !table.is_multiple_of(8) {
        return None;
    }
    let size = word(table + 8);
    let align = word(table + 16);
    let apply = word(table + 0x20).checked_sub(base)?;
    (align == 8
        && size <= 1024
        && size.is_multiple_of(8)
        && (0x1000..*RDATA_TABLE_BOUNDS.start()).contains(&apply))
    .then_some((size, apply))
}
unsafe fn dump_node(
    base: usize,
    arc: usize,
    table: usize,
    readable: &dyn Fn(usize, usize) -> bool,
    out: &mut String,
    nodes: &mut usize,
    depth: usize,
) {
    use std::fmt::Write;
    let Some((size, apply)) = effect_table(base, table) else {
        out.push('?');
        return;
    };
    if depth > 6 || *nodes >= 64 || arc == 0 || !readable(arc, 16 + size) {
        let _ = write!(out, "<{apply:x}/{size} unread>");
        return;
    }
    *nodes += 1;
    let object = arc + 16;
    let words: Vec<usize> = (0..size / 8).map(|i| word(object + i * 8)).collect();
    let _ = write!(out, "<{apply:x}/{size} [");
    for (i, w) in words.iter().enumerate() {
        let _ = write!(out, "{}{w:x}", if i > 0 { " " } else { "" });
    }
    out.push(']');
    // Direct children: (arc, table) word pairs.
    for i in 0..words.len().saturating_sub(1) {
        if effect_table(base, words[i + 1]).is_some() && words[i] != 0 {
            let _ = write!(out, " @{}:", i * 8);
            dump_node(
                base,
                words[i],
                words[i + 1],
                readable,
                out,
                nodes,
                depth + 1,
            );
        }
    }
    // Vec<Arc<dyn EffectType>> children: (capacity, pointer, length).
    for i in 0..words.len().saturating_sub(2) {
        let (cap, ptr, len) = (words[i], words[i + 1], words[i + 2]);
        if len == 0 || len > 32 || len > cap || cap > 64 || !ptr.is_multiple_of(8) {
            continue;
        }
        if !readable(ptr, len * 16) || effect_table(base, word(ptr + 8)).is_none() {
            continue;
        }
        let _ = write!(out, " @{}*{len}:", i * 8);
        for e in 0..len {
            dump_node(
                base,
                word(ptr + e * 16),
                word(ptr + e * 16 + 8),
                readable,
                out,
                nodes,
                depth + 1,
            );
        }
    }
    out.push('>');
}

#[cfg(test)]
mod tests;
