//! Tests for `abilities.rs`: targeting.
use super::*;
#[test]
fn aim_past_the_map_edge_keeps_the_cursor_direction_on_the_map() {
    // On the map: the point itself.
    assert_eq!(
        aim_point((100., 200.), Some((500_000, 500_000))),
        (100_000, 200_000)
    );
    // Past the right edge from (900, 500) towards (1000, 600): pulled
    // back along that line to x = 960, y = 560.
    assert_eq!(
        aim_point((1000., 600.), Some((900_000, 500_000))),
        (960_000, 560_000)
    );
    // Past a corner: the axis reached first decides.
    assert_eq!(aim_point((-20., -40.), Some((20_000, 40_000))), (0, 0));
    assert_eq!(aim_point((-10., 30.), Some((10_000, 10_000))), (0, 20_000));
    // No champion position: the nearest point on the map.
    assert_eq!(aim_point((1000., -5.), None), (960_000, 0));
}
#[test]
fn normal_cast_cursor_uses_ally_eligibility_and_preserves_out_of_range_targets() {
    use crate::cursor::SkillCursor;
    let (a, c, log) = setup(0, 1);
    a.observe_level((1, 33, 1), 7, 5);
    let ally = Unit {
        friendly: true,
        ..enemy(29, (300_000, 200_000))
    };
    let hostile = Unit {
        id: 30,
        friendly: false,
        ..ally
    };
    a.observe_units((1, 33, 1), 7, &[hostile, ally]);
    a.update(keys(true, true), true, &c, &log);
    assert_eq!(a.cursor_feedback(false), Some(SkillCursor::Valid));
    assert_eq!(a.hover_target(false).flatten().unwrap().id, ally.id);
    // Known range does not turn an approach-to-cast order into a rejected click.
    a.0.lock().unwrap().metadata.as_mut().unwrap().skills[0]
        .as_mut()
        .unwrap()
        .range = 10_000;
    assert_eq!(a.cursor_feedback(false), Some(SkillCursor::Valid));
    a.observe_units((1, 33, 1), 7, &[enemy(29, ally.position)]);
    assert_eq!(a.cursor_feedback(false), Some(SkillCursor::Invalid));
    assert!(matches!(a.hover_target(false), Some(None)));
    a.observe_units(
        (1, 33, 1),
        7,
        &[Unit {
            id: 7,
            position: (200_000, 200_000),
            ..ally
        }],
    );
    assert_eq!(a.cursor_feedback(true), Some(SkillCursor::Valid));
    a.0.lock().unwrap().metadata.as_mut().unwrap().skills[0]
        .as_mut()
        .unwrap()
        .target = 2;
    assert_eq!(a.cursor_feedback(true), Some(SkillCursor::Invalid));
}
#[test]
fn optional_release_cast_uses_release_cursor_but_shift_stays_normal_cast() {
    let (mut a, c, log) = setup(1, 5);
    a.1 = true;
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
    let release = Keys {
        cursor: Some((1000., 537.)),
        ..keys(false, false)
    };
    a.update(release, true, &c, &log);
    assert_eq!(
        take(&a, &[], |_| true, &log).unwrap().target,
        InputTargetV1::pos(220_000, 200_000)
    );
    a.update(keys(true, true), true, &c, &log);
    a.update(release, true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
    assert_eq!(a.hud_skills().aiming, Some(0));
    a.update(
        Keys {
            left: true,
            ..release
        },
        true,
        &c,
        &log,
    );
    assert!(take(&a, &[], |_| true, &log).is_some());
    a.update(keys(true, false), true, &c, &log);
    a.update(
        Keys {
            right: true,
            ..release
        },
        true,
        &c,
        &log,
    );
    assert!(take(&a, &[], |_| true, &log).is_none());
}
#[test]
fn target_is_picked_at_press_and_a_miss_cannot_become_a_later_hit() {
    let (a, c, log) = setup(0, 7);
    let u = enemy(29, (300_000, 200_000));
    a.observe_units((1, 33, 1), 7, &[u]);
    a.update(keys(true, false), true, &c, &log);
    let moved = enemy(29, (280_000, 200_000));
    assert_eq!(
        take(&a, &[enemy(30, u.position), moved], |_| true, &log)
            .unwrap()
            .target
            .target_id,
        29
    );
    a.update(keys(false, false), true, &c, &log);
    a.observe_units((1, 33, 1), 7, &[]);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[u], |_| true, &log).is_none());
}
#[test]
fn a_press_needing_a_controlled_target_waits_briefly_for_one() {
    let (a, c, log) = setup(0, 8);
    let free = enemy(29, (300_000, 200_000));
    a.observe_units((1, 33, 1), 7, &[free]);
    a.update(keys(true, false), true, &c, &log);
    let pending = |a: &Abilities| a.0.lock().unwrap().pending.map(|r| r.target_from);
    assert_eq!(pending(&a), Some(Some("uncontrolled")));
    // Not stunned yet: nothing is sent and the press keeps waiting.
    assert!(take(&a, &[free], |_| true, &log).is_none());
    assert_eq!(pending(&a), Some(Some("uncontrolled")));
    let stunned = Unit {
        in_cc: true,
        ..free
    };
    assert_eq!(
        take(&a, &[stunned], |_| true, &log)
            .unwrap()
            .target
            .target_id,
        29
    );
    // After the hold the press is denied as before.
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    a.0.lock().unwrap().pending.as_mut().unwrap().at = Instant::now() - CONTROLLED_HOLD;
    assert!(take(&a, &[free], |_| true, &log).is_none());
    assert_eq!(pending(&a), None);
    // Skills without a crowd-control rule are not held.
    let (plain, c, log) = setup(0, 7);
    plain.update(keys(true, false), true, &c, &log);
    assert!(take(&plain, &[], |_| true, &log).is_none());
    assert_eq!(pending(&plain), None);
}
#[test]
fn targeted_cast_approaches_then_casts_on_same_unit_and_cancels_on_order() {
    let (a, c, log) = setup(0, 7);
    budget(&a, 0);
    a.update(
        Keys {
            cursor: Some((1660., 537.)),
            ..keys(true, false)
        },
        true,
        &c,
        &log,
    );
    let u = enemy(29, (550_000, 200_000));
    assert_eq!(
        take(&a, &[u], |_| false, &log),
        Some(InputV1::move_to(550_000, 200_000))
    );
    let moved = enemy(29, (300_000, 200_000));
    assert_eq!(
        take(&a, &[moved], |_| true, &log).unwrap().target.target_id,
        29
    );
    a.update(keys(false, false), true, &c, &log);
    a.update(
        Keys {
            cursor: Some((1660., 537.)),
            ..keys(true, false)
        },
        true,
        &c,
        &log,
    );
    assert!(take(&a, &[u], |_| false, &log).is_some());
    a.update(
        Keys {
            right: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(take(&a, &[u], |_| true, &log).is_none());
}
#[test]
fn alt_self_cast_needs_no_cursor_and_respects_native_rejection() {
    let (a, c, log) = setup(0, 1);
    budget(&a, 3);
    let press = Keys {
        alt: true,
        cursor: None,
        abilities: [false, true, false],
        ..keys(false, false)
    };
    a.update(press, true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_some());
    budget(&a, 0);
    assert_eq!(
        take(&a, &[], |i| i.target.target_id == 7, &log)
            .unwrap()
            .target,
        InputTargetV1::target(7)
    );
    assert!(take(&a, &[], |_| true, &log).is_none());
    let (a, c, log) = setup(0, 7);
    a.update(press, true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_none());
}
#[test]
fn targeted_quick_and_normal_cast_use_the_upper_sprite_body_at_cursor() {
    let (a, c, log) = setup(0, 7);
    let unit = Unit {
        id: 29,
        position: (300_000, 200_000),
        radius: 5_000,
        is_champion: true,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: Some(crate::sprite_picking::Body {
            width: 24.,
            height: 40.,
            art: None,
        }),
    };
    let head = Keys {
        cursor: Some((1160., 467.)),
        ..keys(true, false)
    };
    a.update(head, true, &c, &log);
    assert_eq!(
        take(&a, &[unit], |i| i.target.target_id == 29, &log)
            .unwrap()
            .target
            .target_id,
        29
    );
    a.update(
        Keys {
            abilities: [false; 3],
            ..head
        },
        true,
        &c,
        &log,
    );
    a.update(
        Keys {
            shift: true,
            ..head
        },
        true,
        &c,
        &log,
    );
    a.update(
        Keys {
            abilities: [false; 3],
            shift: false,
            left: true,
            ..head
        },
        true,
        &c,
        &log,
    );
    assert_eq!(
        take(&a, &[unit], |i| i.target.target_id == 29, &log)
            .unwrap()
            .target
            .target_id,
        29
    );
}
#[test]
fn ally_cc_requirement_reports_rejection_without_bypassing_native_validation() {
    let (a, c, log) = setup(0, 2);
    let units = [Unit {
        id: 29,
        position: (300_000, 200_000),
        radius: 10_000,
        is_champion: true,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: None,
    }];
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &units, |_| false, &log).is_none());
    assert!(a.status().unwrap().contains("ally under crowd control"));
    // An eligible ally appearing later does not replay the rejected press.
    assert!(take(&a, &units, |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    assert_eq!(
        take(&a, &units, |i| i.target.target_id == 29, &log)
            .unwrap()
            .target
            .target_id,
        29
    );
}
#[test]
fn ally_skill_prefers_another_unit_over_the_caster_under_the_cursor() {
    let (a, c, log) = setup(0, 0);
    let units = [
        unit_at(7, (300_000, 200_000), true),
        unit_at(5, (300_000, 200_000), true),
    ];
    a.update(keys(true, false), true, &c, &log);
    let cast = take(&a, &units, |_| true, &log).unwrap();
    assert_eq!(cast.target.target_id, 5);
    // Alone under the cursor, the caster is still picked.
    let (a, c, log) = setup(0, 0);
    a.update(keys(true, false), true, &c, &log);
    let cast = take(&a, &units[..1], |_| true, &log).unwrap();
    assert_eq!(cast.target.target_id, 7);
}
#[test]
fn target_skills_validate_only_cursor_hits_and_self_and_none_are_distinct() {
    let (a, c, log) = setup(0, 0);
    let units = [
        Unit {
            id: 2,
            position: (300_000, 200_000),
            radius: 10_000,
            is_champion: true,
            is_minion: false,
            friendly: false,
            in_cc: false,
            is_tower: false,
            body: None,
        },
        Unit {
            id: 3,
            position: (300_000, 200_000),
            radius: 10_000,
            is_champion: true,
            is_minion: false,
            friendly: false,
            in_cc: false,
            is_tower: false,
            body: None,
        },
        Unit {
            id: 4,
            position: (210_000, 200_000),
            radius: 10_000,
            is_champion: true,
            is_minion: false,
            friendly: false,
            in_cc: false,
            is_tower: false,
            body: None,
        },
    ];
    a.update(keys(true, false), true, &c, &log);
    assert_eq!(
        take(&a, &units, |i| i.target.target_id == 3, &log)
            .unwrap()
            .target,
        InputTargetV1::target(3)
    );
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &units, |i| i.target.target_id == 4, &log).is_none());
    for (casting, target, expected) in [
        (0, 4, InputTargetV1::target(7)),
        (3, 13, InputTargetV1::NONE),
        (2, 6, InputTargetV1::dir(100_000, 0)),
    ] {
        let (a, c, log) = setup(casting, target);
        a.update(keys(true, false), true, &c, &log);
        assert_eq!(take(&a, &[], |_| true, &log).unwrap().target, expected);
    }
}
#[test]
fn champion_only_quickcast_filters_overlaps_before_native_validation() {
    let (a, c, log) = setup(0, 0);
    let units = [
        Unit {
            id: 2,
            position: (300_000, 200_000),
            radius: 10_000,
            is_champion: false,
            is_minion: false,
            friendly: false,
            in_cc: false,
            is_tower: false,
            body: None,
        },
        Unit {
            id: 3,
            position: (300_000, 200_000),
            radius: 10_000,
            is_champion: true,
            is_minion: false,
            friendly: false,
            in_cc: false,
            is_tower: false,
            body: None,
        },
    ];
    let mut press = keys(true, false);
    press.champion_only = true;
    a.update(press, true, &c, &log);
    let mut validated = Vec::new();
    let input = take(
        &a,
        &units,
        |i| {
            validated.push(i.target.target_id);
            true
        },
        &log,
    )
    .unwrap();
    assert_eq!(input.target.target_id, 3);
    assert!(!validated.is_empty() && validated.iter().all(|id| *id == 3));
    a.update(keys(false, false), true, &c, &log);
    a.update(press, true, &c, &log);
    // Native side/eligibility rejection cannot fall back to a minion.
    assert!(take(&a, &units, |i| i.target.target_id == 2, &log).is_none());
    assert!(take(&a, &units, |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    assert_eq!(
        take(&a, &units, |_| true, &log).unwrap().target.target_id,
        2 // No champion-first rule: the more central body (the minion) wins.
    );
    // Ground, direction, self and no-cursor requests remain native requests.
    for (casting, target, expected) in [
        (1, 6, InputTargetV1::pos(300_000, 200_000)),
        (2, 6, InputTargetV1::dir(100_000, 0)),
        (0, 4, InputTargetV1::target(7)),
        (3, 13, InputTargetV1::NONE),
    ] {
        let (a, c, log) = setup(casting, target);
        a.update(press, true, &c, &log);
        assert_eq!(take(&a, &[], |_| true, &log).unwrap().target, expected);
    }
}
#[test]
fn normal_cast_survives_key_release_and_uses_confirmation_cursor_at_new_zoom() {
    let (a, c, log) = setup(1, 6);
    a.update(keys(true, true), true, &c, &log);
    a.update(keys(false, false), true, &c, &log);
    assert_eq!(a.0.lock().unwrap().preview, Some(0));
    assert!(take(&a, &[], |_| true, &log).is_none());
    let mut frame = c.frame().unwrap();
    frame.center = (400., 400.);
    frame.extent = (512., 512.);
    c.capture(frame);
    let action = a.update(
        Keys {
            left: true,
            cursor: Some((1360., 537.)),
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(action.left_reserved);
    assert_eq!(
        take(&a, &[], |_| true, &log),
        Some(InputV1::action(
            InputKindV1::Skill,
            InputTargetV1::pos(500_000, 400_000)
        ))
    );
    assert!(a.0.lock().unwrap().preview.is_none());
    a.update(
        Keys {
            left: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(take(&a, &[], |_| true, &log).is_none());
}
#[test]
fn invalid_normal_click_keeps_mode_without_autocasting_when_target_appears() {
    let (a, c, log) = setup(0, 6);
    a.update(keys(true, true), true, &c, &log);
    a.update(keys(false, false), true, &c, &log);
    assert!(
        a.update(
            Keys {
                left: true,
                ..keys(false, false)
            },
            true,
            &c,
            &log
        )
        .left_reserved
    );
    assert!(take(&a, &[], |_| true, &log).is_none());
    assert_eq!(a.0.lock().unwrap().preview, Some(0));
    let unit = [Unit {
        id: 29,
        position: (300_000, 200_000),
        radius: 10_000,
        is_champion: true,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: None,
    }];
    assert!(take(&a, &unit, |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(
        Keys {
            left: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert_eq!(
        take(&a, &unit, |_| true, &log).unwrap().target,
        InputTargetV1::target(29)
    );
    assert!(a.0.lock().unwrap().preview.is_none());
}
