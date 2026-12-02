//! Which units a unit-target skill may aim at, and the one under the cursor.
//! A child of `abilities` (moved out to keep that file small).
use super::Aim;
use crate::combat::Unit;

/// Skill target kinds that require the target to be under crowd control.
pub(super) fn needs_control(kind: u32) -> bool {
    matches!(kind, 2 | 8)
}
/// The eligible unit under the cursor, else the nearest one within
/// `combat::SKILL_NEARBY_RADIUS`, with its source: "cursor", "nearby",
/// "uncontrolled" (only a unit that would qualify if it were under crowd
/// control) or "none"; `usize::MAX` when nothing qualifies.
pub(super) fn unit_at_cursor(
    aim: Aim,
    units: &[Unit],
    actor: usize,
    kind: u32,
    champion_only: bool,
) -> (usize, &'static str) {
    // Another unit wins over the caster itself: the caster is picked only
    // when no other eligible unit is there (Goblin's W cannot vault itself).
    let find = |kind: u32| {
        let hits = crate::combat::clicked_units(aim.frame, aim.cursor, units, champion_only);
        let hit = |id: &usize| {
            units
                .iter()
                .any(|u| u.id == *id && eligible(kind, actor, u))
        };
        hits.iter()
            .copied()
            .find(|id| *id != actor && hit(id))
            .or_else(|| hits.iter().copied().find(|id| hit(id)))
            .map(|id| (id, "cursor"))
            .or_else(|| {
                let near = |others: bool| {
                    crate::combat::nearby_unit(aim.frame, aim.cursor, units, champion_only, |u| {
                        (!others || u.id != actor) && eligible(kind, actor, u)
                    })
                };
                near(true).or_else(|| near(false)).map(|id| (id, "nearby"))
            })
    };
    find(kind).unwrap_or_else(|| {
        let uncontrolled = match kind {
            2 => find(1).is_some(),
            8 => find(7).is_some(),
            _ => false,
        };
        (
            usize::MAX,
            if uncontrolled { "uncontrolled" } else { "none" },
        )
    })
}
pub(super) fn eligible(kind: u32, actor: usize, u: &Unit) -> bool {
    match kind {
        0 => u.friendly,
        1 => u.friendly && u.is_champion,
        2 => u.friendly && u.is_champion && u.in_cc,
        3 => u.friendly && u.id != actor,
        4 => u.id == actor,
        5 => !u.friendly,
        6 => !u.friendly && !u.is_tower,
        7 | 9 => !u.friendly && u.is_champion,
        8 => !u.friendly && u.is_champion && u.in_cc,
        10 => true,
        11 => !u.is_tower,
        12 => u.is_champion,
        _ => false,
    }
}
