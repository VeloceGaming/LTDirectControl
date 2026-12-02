//! Tests for `skill_preview.rs`: reading.
use super::*;
#[test]
fn understood_skills_without_an_area_get_no_direction_guide() {
    let mut buff = Geometry::default();
    buff.family("native AddCasterBuff");
    assert!(buff.known_without_area());
    let preview = |geometry, range| Preview {
        origin: (480000, 480000),
        aim: Some((600000, 480000)),
        casting: 2,
        self_target: false,
        allies: false,
        range,
        ready: true,
        geometry,
        target: None,
    };
    assert!(drawing(frame(), preview(buff, 0)).strokes.is_empty());
    let mut unknown = Geometry::default();
    unknown.issue("unsupported native apply=1 size=8");
    assert!(!drawing(frame(), preview(unknown, 50000)).strokes.is_empty());
}
#[test]
fn delayed_and_self_wrappers_preserve_multiple_primary_areas() {
    let v = serde_json::json!({"skill":{"effect":{"type":"Delayed","effects":[
            {"type":"RangeProjectile","shape":{"Circle":{"radius":20000}}},
            {"type":"WithSelf","effects":[{"type":"RangeProjectile","shape":{"Circle":{"radius":10000}}}]}]}}});
    let g = skills(&v)[0].clone();
    assert_eq!(g.footprints.len(), 2);
    assert_eq!(g.footprints[0].placement, Placement::Aim);
    assert_eq!(g.footprints[1].placement, Placement::Caster);
    assert!(g.issues.is_empty());
}
#[test]
fn areas_beside_a_move_happen_where_the_caster_lands() {
    // invincible R, trimmed: after a move onto the target, a delayed slam
    // around the caster, so around where she lands.
    let r = serde_json::json!({"ult": {"casting_type": "Targeting", "effect": {"type": "Combine", "effects": [
            {"type": "Delayed", "tick": 33, "effects": [
                {"type": "MoveToTarget", "speed": 2800, "range": 32000, "end_effects": []},
                {"type": "Delayed", "tick": 12, "effects": [
                    {"type": "RangeEffect", "shape": {"Circle": {"radius": 46000}},
                     "target": "EnemyWithoutTower", "apply_type": "AroundCaster", "effects": []}]}]}]}}});
    let g = skills(&r)[2].clone();
    let found: Vec<_> = g
        .footprints
        .iter()
        .map(|f| (f.shape, f.placement))
        .collect();
    assert_eq!(
        found,
        [
            (Shape::Movement { blink: false }, Placement::Aim),
            (Shape::Circle { radius: 46. }, Placement::Aim)
        ]
    );
    // Without a move the slam stays around the caster.
    let alone = serde_json::json!({"skill": {"effect": {"type": "Combine", "effects": [
            {"type": "RangeEffect", "shape": {"Circle": {"radius": 46000}}, "apply_type": "AroundCaster"}]}}});
    assert_eq!(skills(&alone)[0].footprints[0].placement, Placement::Caster);
}
#[test]
fn workshop_effect_types_from_installed_champion_files_are_read() {
    // Trimmed from Workshop champion files on the author's PC, 2026-10-20.
    let one = |effect: serde_json::Value| {
        skills(&serde_json::json!({"skill": {"effect": effect}}))[0].clone()
    };
    // abbie W: a line hit from the caster, `width` on each side.
    let g = one(
        serde_json::json!({"type": "LineRangeProjectile", "width": 27000, "length": 100000, "applied_target": "Enemy"}),
    );
    assert_eq!(
        g.footprints[0].shape,
        Shape::Capsule {
            radius: 27.,
            length: 100.
        }
    );
    assert_eq!(g.footprints[0].placement, Placement::Caster);
    // invincible Q: a dash to the target, its punch has no area.
    let g = one(
        serde_json::json!({"type": "MoveToTarget", "speed": 5200, "range": 60000, "end_effects": [
            {"type": "CasterAnimation", "name": "skill_land"}, {"type": "Attack", "damage": 70}]}),
    );
    assert_eq!(g.summary(), "dash");
    assert!(g.issues.is_empty());
    // abbie R: the circle "around the caster" after the dash is at the landing point.
    let g = one(
        serde_json::json!({"type": "MoveToTarget", "speed": 3000, "range": 70000, "end_effects": [
            {"type": "RangeEffect", "shape": {"Circle": {"radius": 120000}}, "target": "EnemyChampion", "apply_type": "AroundCaster", "effects": []}]}),
    );
    assert!(g.footprints.contains(&Footprint {
        shape: Shape::Circle { radius: 120. },
        placement: Placement::Aim,
        allies: false,
        projectile: false
    }));
    // league_annie R: a lob whose landing circle is at the target.
    let g = one(
        serde_json::json!({"type": "ParabolicProjectile", "range": 1000000, "shape": {"Circle": {"radius": 1}}, "end_effects": [
            {"type": "RangeProjectile", "shape": {"Circle": {"radius": 30000}}, "applied_target": "EnemyWithoutTower"}]}),
    );
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 30. });
    assert_eq!(g.footprints[0].placement, Placement::Aim);
    assert_eq!(g.footprints.len(), 1);
    // bulldozer R: the lob's own circle damages and stuns on landing.
    let g = one(
        serde_json::json!({"type": "ParabolicProjectile", "travel_time": 20, "range": 40000,
            "shape": {"Circle": {"radius": 120000}}, "applied_target": "EnemyWithoutTower",
            "applied_effects": [{"casting_type": "Targeting", "effect": {"type": "Stun", "duration": 90}}], "end_effects": []}),
    );
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 120. });
    assert_eq!(g.footprints[0].placement, Placement::Aim);
    // voidling Q: a splash around the target.
    let g = one(
        serde_json::json!({"type": "TargetSplashProjectile", "speed": 2500, "range": 45000, "applied_target": "EnemyWithoutTower"}),
    );
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 45. });
    // heavyblade Q: the usual (uncharged) variant.
    let g = one(
        serde_json::json!({"type": "SwitchByBuff", "buff_name": "heavyblade_charged",
            "effect_none": {"type": "RangeEffect", "shape": {"Circle": {"radius": 60000}}, "apply_type": "AroundCaster", "effects": []},
            "effect_buff": {"type": "RangeEffect", "shape": {"Circle": {"radius": 90000}}, "apply_type": "AroundCaster", "effects": []}}),
    );
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 60. });
    // candygel R: a charge; kharazim R's random strike has nothing to aim.
    assert_eq!(one(serde_json::json!({"type": "RushTime", "speed": 2700, "tick": 44, "range": 72000, "penetrate": true, "applied_effects": []})).summary(), "dash");
    assert_eq!(
        one(serde_json::json!({"type": "RandomTarget", "range": 78000, "effects": []})).summary(),
        "no-area"
    );
}
#[test]
fn an_adding_assignment_keeps_what_the_game_reads() {
    // Zook W: the game reads the 32-unit blast around Zook; the jump
    // away is the mod's own code, added by the author.
    let read = || {
        let mut g = Geometry::default();
        g.add(Shape::Circle { radius: 32. }, Placement::Caster);
        g
    };
    let add = assigned(&serde_json::json!({"type": "jump_back", "distance": 26, "add": true}));
    let g = main_purpose(combine(add, read), true);
    assert_eq!(
        g.footprints.iter().map(|f| f.shape).collect::<Vec<_>>(),
        [
            Shape::Circle { radius: 32. },
            Shape::Backstep { length: 26. }
        ]
    );
    // Without "add", the assignment replaces what is read.
    let replace = assigned(&serde_json::json!({"type": "jump_back", "distance": 26}));
    assert_eq!(combine(replace, read).footprints.len(), 1);
    // No assignment: what is read.
    assert_eq!(combine(None, read), read());
}
#[test]
fn every_preview_type_becomes_its_shape() {
    let one = |v: serde_json::Value| assigned(&v).map(|g| g.footprints);
    // Harpooner R: 5 harpoons over 36 degrees, 18 wide, the cast range.
    assert_eq!(
        one(serde_json::json!({"type": "fan", "count": 5, "width": 18, "spread": 36})).unwrap()[0]
            .shape,
        Shape::Spread {
            count: 5,
            radius: 9.,
            length: 0.,
            degrees: 36.,
            rounded: false
        }
    );
    // Archer W: a 30-unit jump back.
    assert_eq!(
        one(serde_json::json!({"type": "jump_back", "distance": 30})).unwrap()[0].shape,
        Shape::Backstep { length: 30. }
    );
    // Chef W: a heal around herself, in the ally colour.
    let heal =
        one(serde_json::json!({"type": "self_circle", "radius": 50, "allies": true})).unwrap();
    assert_eq!(
        (heal[0].placement, heal[0].allies),
        (Placement::Caster, true)
    );
    // Barrier Magician R: a ring on the target; a plain unit target has no area.
    assert_eq!(
        one(serde_json::json!({"type": "unit_target", "area_radius": 60})).unwrap()[0].placement,
        Placement::Aim
    );
    let plain = assigned(&serde_json::json!({"type": "unit_target"})).unwrap();
    assert!(plain.known_without_area());
    // Soldier Q (passive), Spirit Caller R (instant): nothing at all,
    // not even the range.
    let hidden = assigned(&serde_json::json!({"type": "no_preview"})).unwrap();
    assert!(hidden.hidden && hidden.footprints.is_empty());
    let none = drawing(
        frame(),
        Preview {
            origin: (480000, 480000),
            aim: Some((520000, 480000)),
            casting: 1,
            self_target: false,
            allies: false,
            range: 90000,
            ready: true,
            geometry: hidden,
            target: None,
        },
    );
    assert!(none.strokes.is_empty() && none.discs.is_empty());
    for (v, shape) in [
        (
            serde_json::json!({"type": "aim_circle", "radius": 40}),
            "circle",
        ),
        (
            serde_json::json!({"type": "aim_rectangle", "width": 60, "depth": 30}),
            "rectangle",
        ),
        (
            serde_json::json!({"type": "line", "width": 20, "length": 90}),
            "strip",
        ),
        (
            serde_json::json!({"type": "cone", "radius": 70, "angle": 90}),
            "cone",
        ),
        (serde_json::json!({"type": "dash", "distance": 50}), "dash"),
        (serde_json::json!({"type": "dash", "blink": true}), "blink"),
    ] {
        assert_eq!(assigned(&v).unwrap().summary(), shape, "{v}");
    }
    // Unknown types, missing values and nonsense numbers are refused.
    for v in [
        serde_json::json!({"type": "spiral"}),
        serde_json::json!({"type": "aim_circle"}),
        serde_json::json!({"type": "aim_circle", "radius": -5}),
    ] {
        assert!(assigned(&v).is_none(), "{v}");
    }
    assert_eq!(spread_offsets(5, 36.), vec![-18., -9., 0., 9., 18.]);
    assert_eq!(spread_offsets(1, 36.), vec![0.]);
}
#[test]
fn a_skill_not_understood_shows_only_its_cast_style() {
    let mut unknown = Geometry::default();
    unknown.issue("opaque Native");
    let preview = |casting| Preview {
        origin: (480000, 480000),
        aim: Some((520000, 480000)),
        casting,
        self_target: false,
        allies: false,
        range: 90000,
        ready: true,
        geometry: unknown.clone(),
        target: None,
    };
    let base = drawing(
        frame(),
        Preview {
            aim: None,
            ..preview(2)
        },
    );
    // Direction cast: an arrow, three strokes beyond the range ring,
    // no disc; point cast: a ring with a centre dot.
    let arrow = drawing(frame(), preview(2));
    assert!(arrow.strokes.len() > base.strokes.len());
    assert_eq!(arrow.discs.len(), base.discs.len());
    let ring = drawing(frame(), preview(1));
    assert_eq!(ring.discs.len(), base.discs.len() + 1);
    // Neither is the old white crosshair.
    let white = style().white;
    assert!(arrow
        .strokes
        .iter()
        .chain(&ring.strokes)
        .all(|s| rgb(s.color) != white));
}
#[test]
fn a_dash_is_drawn_only_when_moving_is_the_skills_main_purpose() {
    let dash = Footprint {
        shape: Shape::Movement { blink: false },
        placement: Placement::Aim,
        allies: false,
        projectile: false,
    };
    let pool = Footprint {
        shape: Shape::Circle { radius: 42. },
        placement: Placement::Aim,
        ..dash
    };
    let shot = Footprint {
        shape: Shape::Corridor {
            radius: 5.,
            length: 70.,
        },
        placement: Placement::Caster,
        projectile: true,
        ..dash
    };
    let kept = |footprints: Vec<Footprint>, unit: bool| {
        main_purpose(
            Geometry {
                footprints,
                ..Geometry::default()
            },
            unit,
        )
        .footprints
    };
    // A pure dash: the path.
    assert_eq!(kept(vec![dash], false), vec![dash]);
    // Candygel R: the pools only.
    assert_eq!(kept(vec![dash, pool, pool], false), vec![pool, pool]);
    // Candygel W, cast on an ally: no path.
    assert!(kept(vec![dash], true).is_empty());
    // A shot beside a dash is not an area left behind: both stay.
    assert_eq!(kept(vec![dash, shot], false), vec![dash, shot]);
}
#[test]
fn projectile_end_is_the_target_or_the_full_flight_length() {
    let end = Placement::End { length: 50. };
    // Unit-targeted: where the target is.
    assert_eq!(placed((0., 0.), (30., 0.), end, 60., 0), (30., 0.));
    // Skillshot: the full length toward the aim, even past a near cursor.
    assert_eq!(placed((0., 0.), (10., 0.), end, 60., 1), (50., 0.));
    // A lobbed shot lands where a location cast is aimed, within its
    // flight length; a direction cast still flies its full length.
    let landing = Placement::Landing { length: 50. };
    assert_eq!(placed((0., 0.), (10., 0.), landing, 60., 1), (10., 0.));
    assert_eq!(placed((0., 0.), (90., 0.), landing, 60., 1), (50., 0.));
    assert_eq!(placed((0., 0.), (10., 0.), landing, 60., 2), (50., 0.));
    assert_eq!(placed((0., 0.), (30., 0.), landing, 60., 0), (30., 0.));
}
#[test]
fn live_range_and_point_clamp_are_distinct_and_keep_diagonal_aim() {
    assert_eq!(endpoint((0., 0.), (3., 4.), 10., true), (6., 8.));
    assert_eq!(endpoint((0., 0.), (3., 4.), 10., false), (3., 4.));
    assert_eq!(endpoint((0., 0.), (30., 40.), 10., false), (6., 8.));
    assert_eq!(endpoint((5., 5.), (5., 5.), 10., true), (5., 5.));
}
#[test]
fn declarations_keep_placement_distinct_and_do_not_flatten_hit_children() {
    let base: Value = serde_json::from_str(include_str!("../../preview_assets.json")).unwrap();
    assert_eq!(
        skills(&base["nightmare"])[0].footprints[0],
        Footprint {
            shape: Shape::Capsule {
                radius: 5.,
                length: 46.
            },
            placement: Placement::Caster,
            allies: false,
            projectile: true,
        }
    );
    assert_eq!(
        skills(&base["nightmare"])[1].footprints[0].shape,
        Shape::Movement { blink: false }
    );
    let spec = serde_json::json!({"ult":{"casting_type":"Targeting","effect":{
            "type":"RangeEffect","apply_type":"AroundCaster","shape":{"Circle":{"radius":10000}},
            "effects":[{"type":"RangeProjectile","shape":{"Circle":{"radius":90000}}}]}}});
    let g = skills(&spec)[2].clone();
    assert_eq!(g.footprints.len(), 1);
    assert!(g.self_area());
    let spec = serde_json::json!({"skill":{"effect":{"type":"SwitchByBuff","effects":[{"type":"RangeEffect"}]}}});
    assert!(skills(&spec)[0].footprints.is_empty());
    assert!(!skills(&spec)[0].issues.is_empty());
    assert!(number(&serde_json::json!({"radius":-1}), "radius").is_none());
}
#[test]
fn live_dimensions_override_declarations_and_opaque_families_are_reported() {
    let mut live = Geometry::default();
    live.add(Shape::Circle { radius: 13. }, Placement::Caster);
    live.issue("opaque sibling");
    let mut file = Geometry::default();
    file.add(Shape::Circle { radius: 10. }, Placement::Aim);
    assert_eq!(resolve(Some(&live), file.clone()), live);
    let mut unknown = Geometry::default();
    unknown.issue("foreign table");
    let fallback = resolve(Some(&unknown), file.clone());
    assert_eq!(fallback.footprints, file.footprints);
    assert_eq!(fallback.issues, ["runtime: foreign table"]);
    // A shipped assignment that draws nothing still wins over the file.
    let hidden = Geometry {
        hidden: true,
        ..Geometry::default()
    };
    assert!(resolve(Some(&hidden), file.clone()).hidden);
    let mut bare = Geometry::default();
    bare.family(crate::preview_table::ASSIGNMENT);
    assert!(resolve(Some(&bare), file.clone()).footprints.is_empty());
}
#[test]
fn a_declared_native_shot_is_a_strip_and_other_native_effects_stay_opaque() {
    let shot = |v: Value| {
        let spec = serde_json::json!({"skill": {"range": 150000, "effect": {"type": "Combine", "effects": [v]}}});
        skills(&spec)[0].clone()
    };
    // Crossbowman W: radius 6, range 150.
    let g = shot(
        serde_json::json!({"type": "Native", "effect_ref": "crossbowman_skill2",
            "speed": 6000, "range": 150000, "projectile_radius": 6000}),
    );
    // A projectile: rounded ends (1.5.2).
    assert_eq!(
        g.footprints[0].shape,
        Shape::Capsule {
            radius: 6.,
            length: 150.
        }
    );
    // Harpooner Q has no range of its own: the cast range (length 0).
    let g = shot(serde_json::json!({"type": "Native", "projectile_radius": 11000}));
    assert_eq!(
        g.footprints[0].shape,
        Shape::Capsule {
            radius: 11.,
            length: 0.
        }
    );
    // Astrologer: circles at the aim, and a line half its width each side.
    let g = shot(
        serde_json::json!({"type": "Native", "effect_ref": "astrologer_ult", "radius": 60000, "delay": 90}),
    );
    assert_eq!(
        (g.footprints[0].shape, g.footprints[0].placement),
        (Shape::Circle { radius: 60. }, Placement::Aim)
    );
    let g = shot(
        serde_json::json!({"type": "Native", "effect_ref": "astrologer_skill2", "line_width": 32000}),
    );
    assert_eq!(
        g.footprints[0].shape,
        Shape::Corridor {
            radius: 16.,
            length: 0.
        }
    );
    // Several projectiles, or no projectile: not understood.
    for v in [
        serde_json::json!({"type": "Native", "projectile_radius": 9000, "projectile_count": 5}),
        serde_json::json!({"type": "Native", "radius": 60000}),
    ] {
        let g = shot(v);
        assert!(g.footprints.is_empty() && !g.issues.is_empty());
    }
}
