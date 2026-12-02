//! Persistent player orders. The simulation supplies fresh, visible targets;
//! native input validation and combat routines retain damage/timing authority.
use mod_api_stable::{InputKindV1, InputTargetV1, InputV1};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Move((u64, u64)),
    Attack(usize),
    /// Shift + right-click: walks to the point and attacks the enemy nearest
    /// the champion within his acquisition radius.
    AttackMove((u64, u64)),
    /// A, then left-click: as `AttackMove`, unless the attack-move target
    /// preference is "Near cursor": then the enemy nearest the click within
    /// the acquisition radius around the click is walked up to and attacked.
    AttackClick((u64, u64)),
}
#[derive(Clone, Copy, Debug)]
pub struct Unit {
    pub id: usize,
    pub position: (u64, u64),
    pub radius: u64,
    pub is_champion: bool,
    pub is_minion: bool,
    pub friendly: bool,
    pub in_cc: bool,
    pub is_tower: bool,
    pub body: Option<crate::sprite_picking::Body>,
}
pub fn enemy_units(units: &[Unit], actor: usize) -> impl Iterator<Item = Unit> + '_ {
    units
        .iter()
        .copied()
        .filter(move |u| !u.friendly && u.id != actor)
}
fn distance(a: (u64, u64), b: (u64, u64)) -> u128 {
    let x = u128::from(a.0.abs_diff(b.0));
    let y = u128::from(a.1.abs_diff(b.1));
    (x * x).saturating_add(y * y)
}
/// Native 0.6.3 compares floor(sqrt(centre distance²)) with the current AA
/// effect range (16f6edd..16f6faf). Sprite picking bounds are unrelated.
pub fn attack_in_range(position: (u64, u64), target: (u64, u64), range: u64) -> bool {
    distance(position, target) < (u128::from(range) + 1).saturating_pow(2)
}
pub fn rejected_attack(
    position: (u64, u64),
    chase: Option<(u64, u64)>,
    in_range: Option<bool>,
) -> InputV1 {
    let p = chase.filter(|_| in_range != Some(true)).unwrap_or(position);
    InputV1::move_to(p.0, p.1)
}
impl Order {
    #[cfg(test)]
    pub fn resolve(self, position: (u64, u64), units: &[Unit]) -> (InputV1, Option<(u64, u64)>) {
        self.resolve_filtered(position, units, false, Some(120_000))
    }
    pub fn resolve_filtered(
        self,
        position: (u64, u64),
        units: &[Unit],
        champion_only: bool,
        attack_range: Option<u64>,
    ) -> (InputV1, Option<(u64, u64)>) {
        let options = crate::settings::current_shared();
        self.resolve_policy(
            position,
            units,
            champion_only,
            options.number("attack_move_filter") == 1.,
            options.number("attack_move_preference") == 1.,
            attack_range,
        )
    }
    fn resolve_policy(
        self,
        position: (u64, u64),
        units: &[Unit],
        champion_only: bool,
        honor: bool,
        near_cursor: bool,
        attack_range: Option<u64>,
    ) -> (InputV1, Option<(u64, u64)>) {
        let target = match self {
            Self::Move(goal) => return (ground(position, goal), None),
            Self::Attack(id) => units.iter().find(|u| u.id == id),
            Self::AttackMove(goal) | Self::AttackClick(goal) => {
                let near_cursor = near_cursor && matches!(self, Self::AttackClick(_));
                let eligible = |u: &&Unit| !honor || !champion_only || u.is_champion;
                // Enemies within the acquisition radius of `around`, the one
                // nearest `nearest` first.
                let pick = |around: (u64, u64), nearest: (u64, u64)| {
                    units
                        .iter()
                        .filter(eligible)
                        .filter(|u| {
                            attack_range
                                .is_some_and(|range| attack_in_range(around, u.position, range))
                        })
                        .min_by_key(|u| (distance(nearest, u.position), u.id))
                };
                near_cursor
                    .then(|| pick(goal, goal))
                    .flatten()
                    .or_else(|| pick(position, if near_cursor { goal } else { position }))
            }
        };
        if let Some(target) = target {
            (
                InputV1::action(InputKindV1::Attack, InputTargetV1::target(target.id)),
                Some(target.position),
            )
        } else {
            (
                match self {
                    Self::AttackMove(goal) | Self::AttackClick(goal) => ground(position, goal),
                    _ => InputV1::move_to(position.0, position.1),
                },
                None,
            )
        }
    }
}
/// What the game knows about the controlled champion's basic attack on this
/// tick. `ready` false: the attack is on cooldown and the game would ignore an
/// attack input, leaving the previous movement running.
#[derive(Clone, Copy, Debug)]
pub struct AttackState {
    /// Match and entity of the controlled champion.
    pub actor: Option<(crate::own_selection::MatchKey, usize)>,
    /// Current basic attack reach (not the attack-move acquisition radius).
    pub range: Option<u64>,
    pub ready: bool,
}
impl Default for AttackState {
    fn default() -> Self {
        Self {
            actor: None,
            range: None,
            ready: true,
        }
    }
}
/// The input while an in-reach attack waits for its cooldown. An attack that
/// locks the champion interrupts his walk, so he stands and waits (League).
/// An attack that does not lock him runs beside the walk: he keeps going.
pub fn attack_wait(position: (u64, u64), locks: bool, onward: Option<(u64, u64)>) -> InputV1 {
    match onward.filter(|_| !locks) {
        Some(goal) => ground(position, goal),
        None => InputV1::move_to(position.0, position.1),
    }
}
fn ground(position: (u64, u64), goal: (u64, u64)) -> InputV1 {
    if distance(position, goal) <= 4_000_000 {
        InputV1::move_to(position.0, position.1)
    } else {
        InputV1::move_to(goal.0, goal.1)
    }
}
/// Screen-space half-width, height above origin, feet below origin and
/// edge forgiveness. Picking and markers share this sprite-derived envelope.
pub fn selection_envelope(frame: crate::camera::CameraFrame, unit: &Unit) -> (f32, f32, f32, f32) {
    let body = unit.body.unwrap_or_default();
    let sx = 2048. / frame.extent.0;
    let sy = 2048. / frame.extent.1;
    if unit.is_minion {
        return (body.width / 2. * sx, (body.height + 5.) * sy, 5. * sy, 1.);
    }
    if unit.is_tower {
        return (
            (body.width.max(31.) / 2. + 3.) * sx,
            (body.height.max(63.) - 8. + 3.) * sy,
            11. * sy,
            3.,
        );
    }
    if !unit.is_champion && !unit.is_tower {
        // Monsters use stable idle/walk art and modest bounded forgiveness.
        // Champion-sized minimum feet pads swamp the smallest jungle bodies.
        return (
            (body.width / 2. + 2.) * sx,
            (body.height + 2.) * sy,
            (body.height * 0.08).clamp(3., 6.) * sy,
            2.,
        );
    }
    // Retain the tested champion body poses, not their combat collision.
    // The foot pad also grows on large sprites, rather than using one size.
    let head = if unit.is_champion {
        (body.height * 0.20).clamp(6., 12.)
    } else {
        0.
    };
    (
        (body.width * 1.05 / 2. + 2.) * sx,
        // Keep the tight lateral/foot envelope from 0.39. Accommodate heads
        // above that baseline with only a
        // bounded upper cap, without restoring full attack-pose dimensions.
        (body.height * 1.05 + 1. + head) * sy,
        (body.height * 0.20).max(12.) * sy,
        3.,
    )
}
pub fn highlight_radii(frame: crate::camera::CameraFrame, unit: &Unit) -> (f32, f32) {
    if unit.is_tower {
        let (half, _, _, margin) = selection_envelope(frame, unit);
        return (half + margin, (half + margin) * 0.45);
    }
    if unit.body.is_some() || unit.is_champion || unit.is_tower {
        let (half, height, bottom, margin) = selection_envelope(frame, unit);
        // Extra head picking must not enlarge the ground highlight.
        let height = if unit.is_champion {
            height
                - (unit.body.unwrap_or_default().height * 0.20).clamp(6., 12.) * 2048.
                    / frame.extent.1
        } else {
            height
        };
        (
            half + margin,
            (height * 0.18 + bottom).max((half + margin) * 0.45),
        )
    } else {
        let r = (unit.radius as f32 / 1000. * 2048. / frame.extent.0).max(12.);
        (r, r * 0.55)
    }
}
pub fn clicked_unit(
    frame: crate::camera::CameraFrame,
    cursor: (f32, f32),
    units: &[Unit],
    champion_only: bool,
) -> Option<usize> {
    clicked_units(frame, cursor, units, champion_only)
        .first()
        .copied()
}
pub fn clicked_units(
    frame: crate::camera::CameraFrame,
    cursor: (f32, f32),
    units: &[Unit],
    champion_only: bool,
) -> Vec<usize> {
    picked(frame, cursor, units, champion_only, None)
}
/// Units under the cursor, best first, in the agreed League-style order
/// (docs/investigation-pass-65.md): enemies before allies, structures last,
/// a body hit before an edge hit, the `sticky` (previously hovered) unit
/// within its tier, then how central the cursor is on each body relative
/// to its size, then the unit drawn in front, then a stable id. There is
/// no blanket champion-first rule: the champion-only key covers fights.
pub fn picked(
    frame: crate::camera::CameraFrame,
    cursor: (f32, f32),
    units: &[Unit],
    champion_only: bool,
    sticky: Option<usize>,
) -> Vec<usize> {
    if !frame.valid() || !frame.viewport.contains(cursor) || frame.minimap.contains(cursor) {
        return Vec::new();
    }
    let mut hits = units
        .iter()
        .filter(|u| !champion_only || u.is_champion)
        .filter_map(|u| {
            // The padding counts as edge, like the forgiveness: a body hit
            // still beats a neighbour's padding within the same tier.
            let (x0, y0, x1, y1, margin) = body_screen_area(frame, u);
            let reach = margin + SELECTION_PADDING;
            if cursor.0 < x0 - reach
                || cursor.0 > x1 + reach
                || cursor.1 < y0 - reach
                || cursor.1 > y1 + reach
            {
                return None;
            }
            let core = cursor.0 >= x0 && cursor.0 <= x1 && cursor.1 >= y0 && cursor.1 <= y1;
            let (hw, hh) = (((x1 - x0) / 2.).max(1.), ((y1 - y0) / 2.).max(1.));
            let (cx, cy) = ((x0 + x1) / 2., (y0 + y1) / 2.);
            let depth = ((cursor.0 - cx) / hw).powi(2) + ((cursor.1 - cy) / hh).powi(2);
            Some((
                u8::from(u.friendly),
                u8::from(u.is_tower),
                u8::from(!core),
                u8::from(sticky != Some(u.id)),
                (depth * 1000.) as u64,
                -(y1 * 10.) as i64, // lower on screen is drawn in front
                u.id,
            ))
        })
        .collect::<Vec<_>>();
    hits.sort_unstable();
    hits.into_iter().map(|h| h.6).collect()
}
/// Screen pixels past a unit's selection area within which a unit-target
/// skill still finds it when the cursor is on no valid target (the author,
/// 2026-10-20: League's quick cast takes the nearest valid target near the
/// cursor instead of throwing the press away).
pub const SKILL_NEARBY_RADIUS: f32 = 50.;
/// The `allowed` unit whose selection area (with its edge forgiveness) is
/// closest to the cursor, at most `SKILL_NEARBY_RADIUS` pixels away; ties go
/// to the lower id. For use only after nothing allowed is under the cursor.
pub fn nearby_unit(
    frame: crate::camera::CameraFrame,
    cursor: (f32, f32),
    units: &[Unit],
    champion_only: bool,
    allowed: impl Fn(&Unit) -> bool,
) -> Option<usize> {
    if !frame.valid() || !frame.viewport.contains(cursor) || frame.minimap.contains(cursor) {
        return None;
    }
    units
        .iter()
        .filter(|u| (!champion_only || u.is_champion) && allowed(u))
        .filter_map(|u| {
            let (x0, y0, x1, y1, margin) = screen_area(frame, u);
            let dx = (x0 - margin - cursor.0).max(cursor.0 - x1 - margin).max(0.);
            let dy = (y0 - margin - cursor.1).max(cursor.1 - y1 - margin).max(0.);
            let d = dx.hypot(dy);
            (d <= SKILL_NEARBY_RADIUS).then_some(((d * 100.) as u64, u.id))
        })
        .min()
        .map(|(_, id)| id)
}
/// A unit's measured body in world units (x0, y0, x1, y1), placed with the
/// game's own draw data, with click padding: champions are 3 units wider on
/// each side, and every body reaches 2 units below the feet. None without
/// loaded art or a recent draw.
pub fn body_world_rect(unit: &Unit) -> Option<[f32; 4]> {
    let set = crate::sprite_art::set(unit.body?.art?)?;
    let (center, sprites) = crate::native_adapter::sprite_draw(unit.id)?;
    let [x0, y0, x1, y1] = crate::sprite_art::placed(set, center, &sprites)?;
    let side = if unit.is_champion { 3. } else { 0. };
    Some([x0 - side, y0, x1 + side, y1 + 2.])
}
/// Screen pixels every selection area reaches past the body on each side,
/// at any zoom (user, 2026-10-18; replaces 1.3.12's 10 %, which added only
/// 1-3 px). The 3 px edge forgiveness comes on top.
pub const SELECTION_PADDING: f32 = 8.;
/// Screen rectangle (x0, y0, x1, y1) of a unit's selection area and its
/// edge forgiveness: the measured body when available, otherwise the
/// bounded envelope, padded by `SELECTION_PADDING`.
pub fn screen_area(frame: crate::camera::CameraFrame, u: &Unit) -> (f32, f32, f32, f32, f32) {
    let (x0, y0, x1, y1, margin) = body_screen_area(frame, u);
    let pad = SELECTION_PADDING;
    (x0 - pad, y0 - pad, x1 + pad, y1 + pad, margin)
}
/// The unpadded selection rectangle: the body itself (skill markers sit on it).
pub fn body_screen_area(frame: crate::camera::CameraFrame, u: &Unit) -> (f32, f32, f32, f32, f32) {
    if let Some([x0, y0, x1, y1]) = body_world_rect(u) {
        let a = frame.project_unclipped(x0, y0);
        let b = frame.project_unclipped(x1, y1);
        return (a.0, a.1, b.0, b.1, 3.);
    }
    let p = frame.project_unclipped(u.position.0 as f32 / 1000., u.position.1 as f32 / 1000.);
    if u.is_champion || u.is_tower || u.body.is_some() {
        let (half, height, bottom, margin) = selection_envelope(frame, u);
        return (p.0 - half, p.1 - height, p.0 + half, p.1 + bottom, margin);
    }
    // Compatibility fallback for structures without an art profile.
    let radius = (u.radius as f32 / 1000. * 2048. / frame.extent.0).max(10.);
    (
        p.0 - radius,
        p.1 - radius - 18.,
        p.0 + radius,
        p.1 + radius,
        0.,
    )
}
pub fn hover_color(unit: Unit) -> u32 {
    if unit.friendly {
        0x5caeffff
    } else {
        0xff5b63ff
    }
}
#[cfg(test)]
mod tests;
