//! Tests for `combat.rs`.
use super::*;
#[test]
fn reused_snapshot_excludes_allies_and_actor_without_changing_enemy_data() {
    let enemy = Unit {
        id: 20,
        position: (250_000, 200_000),
        radius: 8_000,
        is_champion: false,
        is_minion: true,
        friendly: false,
        in_cc: true,
        is_tower: false,
        body: None,
    };
    let units = [
        Unit {
            id: 7,
            friendly: false,
            ..enemy
        },
        Unit {
            id: 10,
            friendly: true,
            ..enemy
        },
        enemy,
        Unit {
            id: 21,
            is_tower: true,
            ..enemy
        },
    ];
    let selected: Vec<_> = enemy_units(&units, 7).collect();
    assert_eq!(
        selected.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![20, 21]
    );
    assert_eq!(selected[0].position, enemy.position);
    assert_eq!(selected[0].radius, enemy.radius);
    assert!(selected[0].in_cc && selected[0].is_minion && selected[1].is_tower);
}
#[test]
fn ground_attack_move_acquires_only_in_current_aa_range_and_resumes_its_destination() {
    let pos = (200_000, 200_000);
    let goal = (600_000, 200_000);
    let target = Unit {
        position: (260_000, 200_000),
        ..units()[1]
    };
    let order = Order::AttackMove(goal);
    for range in [None, Some(59_999)] {
        assert_eq!(
            order.resolve_filtered(pos, &[target], false, range),
            (InputV1::move_to(goal.0, goal.1), None)
        );
    }
    let (attack, chase) = order.resolve_filtered(pos, &[target], false, Some(60_000));
    assert_eq!(attack.kind, InputKindV1::Attack.code());
    assert_eq!(attack.target.target_id, target.id);
    assert_eq!(chase, Some(target.position));
    assert_eq!(
        rejected_attack(pos, chase, Some(true)),
        InputV1::move_to(pos.0, pos.1)
    );
    let moved = Unit {
        position: (260_001, 200_000),
        ..target
    };
    assert_eq!(
        order.resolve_filtered(pos, &[moved], false, Some(60_000)),
        (InputV1::move_to(goal.0, goal.1), None)
    );
    // Explicit right-click/A-click targets stay explicit, even out of range
    // or when metadata is unavailable: they retain the approach fallback.
    for range in [None, Some(10_000)] {
        let (attack, chase) = Order::Attack(moved.id).resolve_filtered(pos, &[moved], false, range);
        assert_eq!(attack.kind, InputKindV1::Attack.code());
        assert_eq!(chase, Some(moved.position));
        assert_eq!(
            rejected_attack(pos, chase, Some(false)),
            InputV1::move_to(moved.position.0, moved.position.1)
        );
    }
}
#[test]
fn near_cursor_a_click_walks_up_to_the_enemy_nearest_the_click() {
    let pos = (200_000, 200_000);
    let near = Unit {
        position: (220_000, 200_000),
        ..units()[0]
    };
    let far = Unit {
        position: (270_000, 200_000),
        ..units()[1]
    };
    let click = (280_000, 200_000);
    // A-click with "Near cursor": the enemy at the click, out of reach,
    // is the target (the attack input makes the game approach it).
    let (input, chase) = Order::AttackClick(click).resolve_policy(
        pos,
        &[near, far],
        false,
        false,
        true,
        Some(60_000),
    );
    assert_eq!(
        (input.target.target_id, chase),
        (far.id, Some(far.position))
    );
    // Shift + right-click ignores the preference: the enemy in reach.
    let (input, _) = Order::AttackMove(click).resolve_policy(
        pos,
        &[near, far],
        false,
        false,
        true,
        Some(60_000),
    );
    assert_eq!(input.target.target_id, near.id);
    // A-click with "Near champion" behaves like Shift + right-click.
    let (input, _) = Order::AttackClick(click).resolve_policy(
        pos,
        &[near, far],
        false,
        false,
        false,
        Some(60_000),
    );
    assert_eq!(input.target.target_id, near.id);
    // Nothing near the click: walk on, attacking what is in reach.
    let empty_click = (700_000, 200_000);
    let (input, _) = Order::AttackClick(empty_click).resolve_policy(
        pos,
        &[near, far],
        false,
        false,
        true,
        Some(60_000),
    );
    assert_eq!(input.target.target_id, near.id);
    let (input, _) =
        Order::AttackClick(empty_click).resolve_policy(pos, &[], false, false, true, Some(60_000));
    assert_eq!(input, InputV1::move_to(empty_click.0, empty_click.1));
    // Champion-only (Honor) also filters the enemies near the click.
    let minion = Unit {
        is_champion: false,
        is_minion: true,
        ..far
    };
    let (input, _) = Order::AttackClick(click).resolve_policy(
        pos,
        &[near, minion],
        true,
        true,
        true,
        Some(60_000),
    );
    assert_eq!(input.target.target_id, near.id);
}
#[test]
fn cooldown_wait_holds_in_range_but_keeps_target_for_later_attack() {
    let position = (300_000, 200_000);
    let target = Unit {
        position: (350_000, 200_000),
        ..units()[1]
    };
    let order = Order::Attack(target.id);
    for _ in 0..4 {
        let (attack, chase) = order.resolve(position, &[target]);
        assert_eq!(attack.target.target_id, target.id);
        let waiting = rejected_attack(
            position,
            chase,
            Some(attack_in_range(position, target.position, 50_000)),
        );
        assert_eq!((waiting.x, waiting.y), position);
    }
    let outside = Unit {
        position: (350_001, 200_000),
        ..target
    };
    let (_, chase) = order.resolve(position, &[outside]);
    let approach = rejected_attack(
        position,
        chase,
        Some(attack_in_range(position, outside.position, 50_000)),
    );
    assert_eq!((approach.x, approach.y), outside.position);
    let unknown = rejected_attack(position, chase, None);
    assert_eq!((unknown.x, unknown.y), outside.position);
    let (ready, _) = order.resolve(position, &[target]);
    assert_eq!(ready.kind, InputKindV1::Attack.code());
    assert_eq!(ready.target.target_id, target.id);
}
#[test]
fn attack_range_uses_native_floor_distance_and_not_sprite_size() {
    assert!(attack_in_range((0, 0), (3, 4), 5));
    assert!(attack_in_range((0, 0), (5, 3), 5)); // floor(sqrt(34)) = 5.
    assert!(!attack_in_range((0, 0), (6, 0), 5));
    assert!(attack_in_range((u64::MAX, 10), (u64::MAX - 5, 10), 5));
    assert!(!attack_in_range((0, 0), (u64::MAX, u64::MAX), 10_000_000));
}
#[test]
fn minion_vertical_extension_keeps_width_and_structure_top_is_pickable() {
    let minion = Unit {
        is_champion: false,
        is_minion: true,
        body: crate::sprite_picking::entity_body(None, false, true, false, 1000),
        ..units()[1]
    };
    let tower = Unit {
        id: 19,
        is_champion: false,
        is_tower: true,
        body: crate::sprite_picking::entity_body(Some("tower"), false, false, true, 1000),
        ..units()[1]
    };
    for extent in [512., 1024., 2048.] {
        let f = frame(extent);
        for y in [182., 204.] {
            assert_eq!(
                clicked_unit(f, f.project_unclipped(300., y), &[minion], false),
                Some(9)
            );
        }
        assert!(!body_hit(f, f.project_unclipped(312., 190.), &minion));
        assert_eq!(
            clicked_unit(f, f.project_unclipped(300., 145.), &[tower], false),
            Some(19)
        );
        assert!(!body_hit(f, f.project_unclipped(350., 180.), &tower));
        let champion = units()[1];
        assert_eq!(
            clicked_unit(
                f,
                f.project_unclipped(300., 182.),
                &[tower, champion],
                false
            ),
            Some(9)
        );
        assert!(clicked_unit(f, f.project_unclipped(300., 145.), &[tower], true).is_none());
        assert_eq!(tower.radius, 10_000); // Selection never changes attack range.
    }
}
#[test]
fn enlarged_feet_and_highlights_scale_with_sprite_across_zoom() {
    let small = Unit {
        body: Some(crate::sprite_picking::Body {
            width: 24.,
            height: 40.,
            art: None,
        }),
        ..units()[1]
    };
    let large = Unit {
        is_champion: false,
        body: Some(crate::sprite_picking::Body {
            width: 80.,
            height: 100.,
            art: None,
        }),
        ..small
    };
    for extent in [512., 1024., 2048.] {
        let f = frame(extent);
        assert_eq!(
            clicked_unit(f, f.project_unclipped(300., 211.), &[small], false),
            Some(9)
        );
        assert_eq!(
            clicked_unit(f, f.project_unclipped(340., 205.), &[large], false),
            Some(9)
        );
        assert!(clicked_unit(f, f.project_unclipped(355., 225.), &[large], false).is_none());
        let a = highlight_radii(f, &small);
        let b = highlight_radii(f, &large);
        assert!(b.0 > a.0 * 2. && b.1 > a.1);
    }
}
#[test]
fn monster_bounds_cover_bodies_without_champion_sized_feet_or_attack_extents() {
    let monster = Unit {
        is_champion: false,
        body: Some(crate::sprite_picking::Body {
            width: 29.5,
            height: 39.5,
            art: None,
        }),
        ..units()[1]
    };
    let champion = Unit {
        is_champion: true,
        ..monster
    };
    let small = Unit {
        body: Some(crate::sprite_picking::Body {
            width: 18.5,
            height: 20.5,
            art: None,
        }),
        ..monster
    };
    for extent in [512., 1024., 2048.] {
        let f = frame(extent);
        for point in [(300., 162.), (314., 180.), (300., 203.)] {
            assert_eq!(
                clicked_unit(f, f.project_unclipped(point.0, point.1), &[monster], false),
                Some(9)
            );
        }
        assert!(!body_hit(f, f.project_unclipped(300., 210.), &monster));
        assert_eq!(
            clicked_unit(f, f.project_unclipped(300., 210.), &[champion], false),
            Some(9)
        );
        // The old maximum attack-frame width accepted distant empty ground.
        assert!(!body_hit(f, f.project_unclipped(350., 180.), &monster));
        assert!(!body_hit(f, f.project_unclipped(300., 209.), &small));
        let m = highlight_radii(f, &monster);
        let s = highlight_radii(f, &small);
        assert!(m.0 > s.0 && m.1 > s.1);
        assert!(m.0 < highlight_radii(f, &champion).0);
    }
}
#[test]
fn champion_only_acquisition_filters_every_tick_without_losing_destination() {
    let pos = (200_000, 200_000);
    let mut list = units();
    list[1].is_champion = false;
    let order = Order::AttackClick(list[1].position);
    assert_eq!(
        order
            .resolve_policy(pos, &list, false, true, true, Some(120_000))
            .0
            .target
            .target_id,
        9
    );
    assert_eq!(
        order
            .resolve_policy(pos, &list, true, true, true, Some(120_000))
            .0
            .target
            .target_id,
        2
    );
    assert_eq!(
        order
            .resolve_policy(pos, &list[1..], true, true, true, Some(120_000))
            .0,
        InputV1::move_to(300_000, 200_000)
    );
}
fn units() -> [Unit; 2] {
    [
        Unit {
            id: 2,
            position: (210_000, 200_000),
            radius: 10_000,
            is_champion: true,
            is_minion: false,
            friendly: false,
            in_cc: false,
            is_tower: false,
            body: None,
        },
        Unit {
            id: 9,
            position: (300_000, 200_000),
            radius: 10_000,
            is_champion: true,
            is_minion: false,
            friendly: false,
            in_cc: false,
            is_tower: false,
            body: None,
        },
    ]
}
fn frame(extent: f32) -> crate::camera::CameraFrame {
    crate::camera::CameraFrame {
        viewport: crate::camera::Rect {
            x: 0.,
            y: 50.,
            w: 1920.,
            h: 974.,
        },
        center: (200., 200.),
        extent: (extent, extent),
        zoom: 1.,
        minimap: crate::camera::Rect {
            x: 1581.,
            y: 740.,
            w: 320.,
            h: 320.,
        },
    }
}
#[test]
fn head_padding_extends_only_upward_and_keeps_ground_highlight() {
    let unit = Unit {
        body: Some(crate::sprite_picking::Body {
            width: 24.,
            height: 40.,
            art: None,
        }),
        ..units()[1]
    };
    for extent in [512., 1024., 2048.] {
        let f = frame(extent);
        let sy = 2048. / extent;
        let (half, height, feet, margin) = selection_envelope(f, &unit);
        assert!((half - 14.6 * sy).abs() < 0.001);
        assert!((height - 51. * sy).abs() < 0.001);
        assert!((feet - 12. * sy).abs() < 0.001);
        assert_eq!(margin, 3.);
        assert_eq!(
            clicked_unit(f, f.project_unclipped(300., 150.), &[unit], false),
            Some(9)
        );
        for point in [(300., 140.), (326., 180.), (300., 222.)] {
            assert!(!body_hit(f, f.project_unclipped(point.0, point.1), &unit));
        }
        let ring = highlight_radii(f, &unit);
        assert!((ring.0 - (14.6 * sy + 3.)).abs() < 0.001);
        assert!((ring.1 - (43. * 0.18 + 12.) * sy).abs() < 0.001);
    }
}
/// Inside the unpadded body and its edge forgiveness: the shape the
/// body-tuning tests below pin; `SELECTION_PADDING` comes on top.
fn body_hit(f: crate::camera::CameraFrame, p: (f32, f32), u: &Unit) -> bool {
    let (x0, y0, x1, y1, m) = body_screen_area(f, u);
    p.0 >= x0 - m && p.0 <= x1 + m && p.1 >= y0 - m && p.1 <= y1 + m
}
#[test]
fn the_selection_area_is_the_body_padded_by_8_px_at_every_zoom() {
    let unit = Unit {
        body: Some(crate::sprite_picking::Body {
            width: 24.,
            height: 40.,
            art: None,
        }),
        ..units()[1]
    };
    for extent in [512., 2048.] {
        let f = frame(extent);
        let (a0, b0, a1, b1, m) = body_screen_area(f, &unit);
        assert_eq!(
            screen_area(f, &unit),
            (a0 - 8., b0 - 8., a1 + 8., b1 + 8., m)
        );
        // Past the old edge and its forgiveness, inside the padding.
        let p = (a1 + m + 6., (b0 + b1) / 2.);
        assert_eq!(clicked_unit(f, p, &[unit], false), Some(unit.id));
        let p = (a1 + m + 9., (b0 + b1) / 2.);
        assert_eq!(clicked_unit(f, p, &[unit], false), None);
    }
    // A body hit beats a neighbour's padding: the cursor 1 px inside one
    // body and 5 px left of the next one picks the first.
    let f = frame(1024.);
    let (a0, b0, a1, b1, _) = body_screen_area(f, &unit);
    let dx = (a1 - a0 + 4.) * 1024. / 2048.;
    let next = Unit {
        id: 12,
        position: (unit.position.0 + (dx * 1000.) as u64, unit.position.1),
        ..unit
    };
    let p = (a1 - 1., (b0 + b1) / 2.);
    assert_eq!(
        clicked_units(f, p, &[next, unit], false),
        vec![unit.id, next.id]
    );
}
#[test]
fn heads_and_shoulders_are_pickable_at_each_zoom_without_changing_collision() {
    let unit = Unit {
        body: Some(crate::sprite_picking::Body {
            width: 24.,
            height: 40.,
            art: None,
        }),
        ..units()[1]
    };
    for extent in [512., 819.2, 1024., 2048.] {
        let frame = frame(extent);
        for world in [
            (300., 163.),
            (310., 180.),
            (300., 198.),
            (300., 207.),
            (315., 204.),
        ] {
            let cursor = frame.project_unclipped(world.0, world.1);
            assert_eq!(clicked_unit(frame, cursor, &[unit], false), Some(9));
        }
        let cursor = frame.project_unclipped(326., 180.);
        assert!(clicked_unit(frame, cursor, &[unit], false).is_none());
    }
    assert_eq!(unit.radius, 10_000); // Picking never mutates combat range/collision.
}
#[test]
fn minion_sprite_boxes_ignore_large_combat_radii_and_monsters_keep_their_size() {
    let minion = Unit {
        is_champion: false,
        is_minion: true,
        radius: 40_000,
        body: crate::sprite_picking::entity_body(None, false, true, false, 40_000),
        ..units()[1]
    };
    let monster = Unit {
        is_minion: false,
        body: Some(crate::sprite_picking::Body {
            width: 60.,
            height: 70.,
            art: None,
        }),
        ..minion
    };
    for extent in [512., 1024., 2048.] {
        let f = frame(extent);
        assert_eq!(
            clicked_unit(f, f.project_unclipped(305., 189.), &[minion], false),
            Some(9)
        );
        assert!(!body_hit(f, f.project_unclipped(312., 190.), &minion));
        assert_eq!(
            clicked_unit(f, f.project_unclipped(325., 135.), &[monster], false),
            Some(9)
        );
        assert!(!body_hit(f, f.project_unclipped(350., 150.), &monster));
    }
}
#[test]
fn hostile_units_beat_allies_and_identical_overlaps_fall_back_to_stable_ids() {
    let f = frame(1024.);
    let enemy = units()[1];
    let ally = Unit {
        id: 1,
        friendly: true,
        ..enemy
    };
    let minion = Unit {
        id: 2,
        is_champion: false,
        is_minion: true,
        ..enemy
    };
    let cursor = f.project_unclipped(300., 200.);
    for list in [
        [ally, minion, enemy],
        [enemy, minion, ally],
        [minion, ally, enemy],
    ] {
        // No champion-first rule (investigation-pass-65): the minion and
        // champion overlap exactly, so the stable id decides.
        assert_eq!(
            clicked_units(f, cursor, &list, false),
            vec![minion.id, enemy.id, ally.id]
        );
        assert_eq!(
            clicked_units(f, cursor, &list, true),
            vec![enemy.id, ally.id]
        );
    }
    assert_eq!(
        clicked_unit(f, cursor, &[ally, minion], false),
        Some(minion.id)
    );
    assert_eq!(hover_color(ally), 0x5caeffff);
    assert_eq!(hover_color(minion), 0xff5b63ff);
}
#[test]
fn hover_stickiness_and_structures_ranking_last() {
    let f = frame(1024.);
    let a = units()[1];
    let b = Unit { id: 12, ..a };
    let cursor = f.project_unclipped(300., 200.);
    // Identical overlap: the stable id first, unless the other is sticky.
    assert_eq!(picked(f, cursor, &[a, b], false, None), vec![9, 12]);
    assert_eq!(picked(f, cursor, &[a, b], false, Some(12)), vec![12, 9]);
    // A unit in front of a tower beats the tower, even off its centre.
    let tower = Unit {
        id: 3,
        is_champion: false,
        is_tower: true,
        ..a
    };
    let off = f.project_unclipped(305., 205.);
    assert_eq!(picked(f, off, &[tower, a], false, None)[0], 9);
}
#[test]
fn friendly_champions_use_same_legs_box_and_class_priority_as_enemies() {
    let enemy = units()[1];
    let ally = Unit {
        friendly: true,
        ..enemy
    };
    let f = frame(1024.);
    let cursor = f.project_unclipped(300., 207.);
    assert_eq!(clicked_unit(f, cursor, &[enemy], false), Some(9));
    assert_eq!(clicked_unit(f, cursor, &[ally], false), Some(9));
}
#[test]
fn the_more_central_body_wins_and_a_body_hit_beats_an_edge_hit() {
    let champion = Unit {
        id: 9,
        body: Some(crate::sprite_picking::Body {
            width: 24.,
            height: 40.,
            art: None,
        }),
        ..units()[1]
    };
    let minion = Unit {
        id: 2,
        position: (300_000, 180_000),
        is_champion: false,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: None,
        ..units()[0]
    };
    let f = frame(1024.);
    // Both bodies are hit; the champion's body centre is nearer the
    // cursor than the small unit's, so it ranks first in either order.
    let cursor = f.project_unclipped(300., 180.);
    assert_eq!(
        clicked_units(f, cursor, &[minion, champion], false),
        vec![9, 2]
    );
    assert_eq!(
        clicked_units(f, cursor, &[champion, minion], false),
        vec![9, 2]
    );
    let cursor = f.project_unclipped(300., 175.5);
    // Here the cursor is at the small unit's centre: it wins; the
    // champion-only key still picks the champion.
    assert_eq!(clicked_unit(f, cursor, &[champion, minion], false), Some(2));
    assert_eq!(clicked_unit(f, cursor, &[champion, minion], true), Some(9));
    // Only the champion's forgiveness edge, but the minion's body: the body hit wins.
    let edge = f.project_unclipped(315.5, 180.);
    let nearby = Unit {
        position: (315_500, 184_500),
        ..minion
    };
    assert_eq!(clicked_unit(f, edge, &[champion, nearby], false), Some(2));
    // The champion-only key still picks the champion.
    assert_eq!(clicked_unit(f, edge, &[champion, nearby], true), Some(9));
}
#[test]
fn skill_nearby_search_takes_the_closest_allowed_unit_within_the_radius() {
    let f = frame(1024.);
    let near = Unit {
        id: 4,
        position: (300_000, 200_000),
        is_tower: false,
        ..units()[1]
    };
    let far = Unit {
        id: 5,
        position: (300_000, 200_000),
        ..near
    };
    let (x0, _, _, y1, margin) = screen_area(f, &near);
    let beside = (x0 - margin - 20., y1);
    assert!(clicked_unit(f, beside, &[near], false).is_none());
    assert_eq!(nearby_unit(f, beside, &[near], false, |_| true), Some(4));
    // Not allowed for the skill, or the champion-only key on a minion.
    assert!(nearby_unit(f, beside, &[near], false, |_| false).is_none());
    let minion = Unit {
        is_champion: false,
        ..near
    };
    assert!(nearby_unit(f, beside, &[minion], true, |_| true).is_none());
    // Beyond the radius: nothing.
    let away = (x0 - margin - SKILL_NEARBY_RADIUS - 5., y1);
    assert!(nearby_unit(f, away, &[near], false, |_| true).is_none());
    // Same distance: the lower id; otherwise the closer one.
    assert_eq!(
        nearby_unit(f, beside, &[far, near], false, |_| true),
        Some(4)
    );
    let farther = Unit {
        position: (310_000, 200_000),
        ..far
    };
    assert_eq!(
        nearby_unit(f, beside, &[farther, Unit { id: 6, ..near }], false, |_| {
            true
        }),
        Some(6)
    );
}
#[test]
fn visible_body_can_be_picked_with_offscreen_feet_but_cursor_must_be_in_battlefield() {
    let f = frame(1024.);
    let unit = Unit {
        position: (300_000, 470_000),
        body: Some(crate::sprite_picking::Body {
            width: 24.,
            height: 40.,
            art: None,
        }),
        ..units()[1]
    };
    assert!(f.project(unit.position).is_none());
    assert_eq!(clicked_unit(f, (1160., 1000.), &[unit], false), Some(9));
    assert!(clicked_unit(f, (1160., 1040.), &[unit], false).is_none());
    assert!(clicked_unit(f, (1600., 760.), &[unit], false).is_none());
    assert!(clicked_unit(f, (f32::NAN, 500.), &[unit], false).is_none());
}
#[test]
fn attack_move_preference_selects_near_champion_or_cursor_and_retains_anchor() {
    let order = Order::AttackClick((305_000, 200_000));
    assert_eq!(
        order
            .resolve_policy(
                (200_000, 200_000),
                &units(),
                true,
                false,
                true,
                Some(120_000)
            )
            .0
            .target
            .target_id,
        9
    );
    let mut mixed = units();
    mixed[0].is_champion = false;
    assert_eq!(
        order
            .resolve_policy(
                (200_000, 200_000),
                &mixed,
                true,
                false,
                false,
                Some(120_000)
            )
            .0
            .target
            .target_id,
        2
    );
    assert_eq!(
        order
            .resolve_policy((200_000, 200_000), &mixed, true, true, false, Some(120_000))
            .0
            .target
            .target_id,
        9
    );
    assert_eq!(
        order
            .resolve((200_000, 200_000), &units())
            .0
            .target
            .target_id,
        2
    );
    assert_eq!(
        order
            .resolve((200_000, 200_000), &units()[..1])
            .0
            .target
            .target_id,
        2
    );
    assert_eq!(
        order.resolve((200_000, 200_000), &[]).0,
        InputV1::move_to(305_000, 200_000)
    );
    assert_eq!(
        order.resolve((305_000, 200_000), &[]).0,
        InputV1::move_to(305_000, 200_000)
    );
}
#[test]
fn explicit_attack_never_retargets_and_distant_units_do_not_acquire() {
    assert_eq!(
        Order::Attack(9)
            .resolve((200_000, 200_000), &units()[..1])
            .0
            .kind,
        InputKindV1::Move.code()
    );
    assert_eq!(
        Order::AttackMove((700_000, 700_000))
            .resolve((0, 0), &units())
            .0,
        InputV1::move_to(700_000, 700_000)
    );
}
#[test]
fn acquisition_ties_are_stable_across_enumeration_order() {
    let mut u = units();
    u[1].position = u[0].position;
    let order = Order::AttackMove(u[0].position);
    assert_eq!(order.resolve((200_000, 200_000), &u).0.target.target_id, 2);
    u.reverse();
    assert_eq!(order.resolve((200_000, 200_000), &u).0.target.target_id, 2);
}
#[test]
fn attack_move_acquires_on_the_path_toward_an_empty_destination() {
    let order = Order::AttackMove((700_000, 200_000));
    assert_eq!(
        order
            .resolve((200_000, 200_000), &units())
            .0
            .target
            .target_id,
        2
    );
    assert_eq!(
        order.resolve((0, 0), &units()).0,
        InputV1::move_to(700_000, 200_000)
    );
}
