//! Tests for `preview.rs`.
use super::*;
/// The reader's effect table is reviewed for this game version: a
/// version whose reader family is off holds no effect addresses (its
/// table never matches), so the tests that decode real effects skip it.
fn reader_reviewed() -> bool {
    super::super::ENABLED & crate::native_profile::family::READERS != 0
}
/// One logged effect payload (`words`) read as effect `apply` of `size` bytes.
fn decode_logged(apply: usize, size: usize, words: &[usize], inherited: Placement) -> Geometry {
    let mut g = Geometry::default();
    unsafe {
        payload(
            0,
            words.as_ptr() as usize,
            Some(apply),
            size,
            inherited,
            &mut g,
            &mut 0,
            0,
        )
    };
    g
}
#[test]
fn inventory_identified_types_decode_from_logged_payloads() {
    if !reader_reviewed() {
        return;
    }
    // Ghost W dash: {applied, radius 5000, _, speed 12000, flags}.
    let g = decode_logged(RUSH, 56, &[0, 8, 0, 0x1388, 0, 0x2ee0, 7], Placement::Aim);
    assert_eq!(
        g.footprints[0].shape,
        Shape::Corridor {
            radius: 5.,
            length: 0.
        }
    );
    assert_eq!(g.footprints[0].placement, Placement::Caster);
    // Ghost Q movement: {effects, speed 4500, maximum 80000}.
    let g = decode_logged(MOVE, 40, &[0, 8, 0, 0x1194, 0x13880], Placement::Aim);
    assert_eq!(g.footprints[0].shape, Shape::Movement { blink: false });
    // Poison Dart Hunter's poison area, radius 48000, keeps its placement.
    let mut area = [0usize; 19];
    area[1] = 0xbb80;
    let g = decode_logged(RANGE_PERIOD, 152, &area, Placement::End { length: 50. });
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 48. });
    assert_eq!(g.footprints[0].placement, Placement::End { length: 50. });
    // A shot that hits units on the way: radius 0 (a line), length 50000.
    let mut shot = [0usize; 19];
    shot[9] = 1; // one applied effect (capacity, pointer, length)
    shot[10] = 8;
    shot[11] = 1;
    shot[13] = 8; // empty end-effects vector
    shot[16] = 0xc350;
    let g = decode_logged(LINEAR, 152, &shot, Placement::Aim);
    assert_eq!(
        g.footprints[0].shape,
        Shape::Capsule {
            radius: 0.,
            length: 50.
        }
    );
    // Poison Dart Hunter's dart hits nothing in flight (no applied
    // effects): no corridor; its splash lands at the aim (not followed here).
    let mut dart = shot;
    (dart[9], dart[11]) = (0, 0);
    let g = decode_logged(LINEAR, 152, &dart, Placement::Aim);
    assert!(g.footprints.is_empty() && g.issues.is_empty());
    // Bomber W (base, logged): a 40000 circle after 61 ticks at the aim.
    let bomb = [
        0, 0x9c40, 0x64, 0x1770, 0x10, 0, 0x13, 0, 0x13, 2, 0, 2, 0x3d, 0x3c, 6,
    ];
    let g = decode_logged(RANGE_PROJECTILE, 120, &bomb, Placement::Aim);
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 40. });
    assert_eq!(g.footprints[0].placement, Placement::Aim);
    // Alchemist Q (JSON: Circle 9000, travel 28, range 70000), no
    // landing effects here.
    let mut flask = [0usize; 21];
    flask[1] = 0x2328;
    flask[13] = 8; // empty applied effects
    flask[16] = 8; // empty landing effects
    flask[18] = 0x1c;
    flask[19] = 0x11170;
    let g = decode_logged(PARABOLIC, 168, &flask, Placement::Aim);
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 9. });
    assert_eq!(g.footprints[0].placement, Placement::Aim);
    // Harpy R (JSON: speed 2500, 70 ticks, four effects on units hit):
    // a 175-unit body-wide dash.
    let g = decode_logged(
        RUSH_TIME,
        56,
        &[4, 8, 4, 0x9c4, 0x46, 0x2710, 7],
        Placement::Aim,
    );
    assert_eq!(
        g.footprints[0].shape,
        Shape::Corridor {
            radius: CHAMPION_RADIUS,
            length: 175.
        }
    );
    assert_eq!(g.footprints[0].placement, Placement::Caster);
    // Candygel W (JSON: MoveToTarget speed 4000).
    let g = decode_logged(MOVE_TO_TARGET, 40, &[0, 8, 0, 0xfa0, 0], Placement::Aim);
    assert_eq!(g.footprints[0].shape, Shape::Movement { blink: false });
    // Ice Mage R (logged; champion_info range 70000, half angle 45°).
    let ult = [
        0x11170, 0x50, 0x32, 0x2c3, 0x2d, 0xbb8, 0xf, 0x3c, 0xb4, 0x78, 0x14,
    ];
    let g = decode_logged(ICE_MAGE_ULT, 88, &ult, Placement::Aim);
    assert_eq!(
        g.footprints[0].shape,
        Shape::Cone {
            radius: 70.,
            cosine: 0.707
        }
    );
    assert_eq!(g.footprints[0].placement, Placement::Caster);
    // Bard R (logged; range 100000, 99000 after patch): an aura.
    let ult = [0x182b8, 0x64, 0x6a, 0x33, 0x96, 0x32, 0x1e, 0x1e, 0xf0, 3];
    let g = decode_logged(BARD_ULT, 80, &ult, Placement::Aim);
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 99. });
    assert_eq!(g.footprints[0].placement, Placement::Caster);
    // Exorcist R (logged; range 60000, 61000 after patch) at the cast.
    let ult = [0x96, 0x4c, 0x64, 0xa, 0xee48, 0x3c];
    let g = decode_logged(EXORCIST_ULT, 48, &ult, Placement::Aim);
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 61. });
    assert_eq!(g.footprints[0].placement, Placement::Aim);
    // Dancer R (logged; champion_info range 130000 -> 134000, attack
    // range 10000, base 4, max 10): 4 blades without stacks.
    let ult = [0x14, 0x1f, 0x28, 0x32, 0x20b70, 0x2710, 0xe0e, 4, 10, 7];
    let g = decode_logged(DANCER_ULT, 80, &ult, Placement::Aim);
    assert_eq!(
        g.footprints[0].shape,
        Shape::Fan {
            count: 4,
            radius: 10.,
            length: 134.,
            rounded: true
        }
    );
    // Stacks add blades up to the maximum.
    CASTER_STACK.with(|c| c.set(9));
    let g = decode_logged(DANCER_ULT, 80, &ult, Placement::Aim);
    assert!(matches!(
        g.footprints[0].shape,
        Shape::Fan { count: 10, .. }
    ));
    CASTER_STACK.with(|c| c.set(0));
    // Recognised effects without an area are named, not reported.
    let caster_buff = NO_AREA.iter().find(|e| e.2 == "AddCasterBuff").unwrap().0;
    let g = decode_logged(caster_buff, 296, &[0; 37], Placement::Aim);
    assert!(g.footprints.is_empty() && g.issues.is_empty());
    assert_eq!(g.families, ["native AddCasterBuff"]);
    // An empty Delayed wrapper is traversed without inventing a footprint.
    let g = decode_logged(DELAYED, 32, &[0, 8, 0, 0x24], Placement::Aim);
    assert!(g.footprints.is_empty() && g.issues.is_empty());
    assert_eq!(g.families, ["native Delayed"]);
}
#[test]
fn effects_after_a_timed_dash_happen_where_it_ends() {
    if !reader_reviewed() {
        return;
    }
    // Candygel R's shape: Delayed 10 { slide 2700 x 44, hits nothing },
    // Delayed 10 { drop: range-1 projectile ending in a 42-unit pool },
    // Delayed 54 { the same drop }.
    // Fake vtables [_, size, align, _, apply]: Delayed, RushTime,
    // LinearProjectile, area.
    let mut tables = [0usize; 20];
    let base = tables.as_ptr() as usize - RDATA_TABLE_BOUNDS.start();
    for (i, (size, apply)) in [
        (32, DELAYED),
        (56, RUSH_TIME),
        (152, LINEAR),
        (152, RANGE_PERIOD),
    ]
    .into_iter()
    .enumerate()
    {
        tables[i * 5 + 1] = size;
        tables[i * 5 + 2] = 8;
        tables[i * 5 + 4] = base + apply;
    }
    let table = |i: usize| tables.as_ptr() as usize + i * 5 * 8;
    // Arc allocations: strong, weak, then the payload.
    let slide = [1usize, 1, 0, 8, 0, 2700, 44, 70000, 7];
    let mut pool = [0usize; 21];
    pool[3] = 42000; // circle radius
    let pool_list = [pool.as_ptr() as usize, table(3)];
    let mut drop = [0usize; 21];
    drop[2 + 10] = 8; // no effects on units hit in flight
    (drop[2 + 12], drop[2 + 13], drop[2 + 14]) = (1, pool_list.as_ptr() as usize, 1);
    drop[2 + 16] = 1; // range 1
    let slide_list = [slide.as_ptr() as usize, table(1)];
    let drop_list = [drop.as_ptr() as usize, table(2)];
    let delayed = |list: &[usize; 2], tick: usize| [1usize, 1, 1, list.as_ptr() as usize, 1, tick];
    let start = delayed(&slide_list, 10);
    let first = delayed(&drop_list, 10);
    let last = delayed(&drop_list, 54);
    let effects = [
        start.as_ptr() as usize,
        table(0),
        first.as_ptr() as usize,
        table(0),
        last.as_ptr() as usize,
        table(0),
    ];
    let combine = [3usize, effects.as_ptr() as usize, 3];
    let mut g = Geometry::default();
    unsafe {
        payload(
            base,
            combine.as_ptr() as usize,
            Some(COMBINE),
            24,
            Placement::Aim,
            &mut g,
            &mut 0,
            0,
        )
    };
    let slide_end = Placement::End {
        length: distance(118_800).unwrap(),
    };
    let at_feet = Placement::Landing {
        length: distance(1).unwrap(),
    };
    let circle = Shape::Circle { radius: 42. };
    let found: Vec<_> = g
        .footprints
        .iter()
        .map(|f| (f.shape, f.placement))
        .collect();
    assert_eq!(
        found,
        [
            (Shape::Movement { blink: false }, slide_end),
            (circle, at_feet),
            (circle, slide_end),
        ],
        "{g:?}"
    );
    assert_eq!(
        after_dash(Placement::End { length: 20. }, 100.),
        Placement::End { length: 120. }
    );
    assert_eq!(after_dash(Placement::Aim, 100.), Placement::Aim);
}
#[test]
fn areas_that_go_with_a_move_happen_where_the_caster_lands() {
    if !reader_reviewed() {
        return;
    }
    // Fake vtables [_, size, align, _, apply]: Combine, MoveTo, area.
    let mut tables = [0usize; 15];
    let base = tables.as_ptr() as usize - RDATA_TABLE_BOUNDS.start();
    for (i, (size, apply)) in [(24, COMBINE), (40, MOVE), (96, RANGE)]
        .into_iter()
        .enumerate()
    {
        tables[i * 5 + 1] = size;
        tables[i * 5 + 2] = 8;
        tables[i * 5 + 4] = base + apply;
    }
    let table = |i: usize| tables.as_ptr() as usize + i * 5 * 8;
    // Arc allocations: strong, weak, then the payload. A 32-unit circle
    // around the caster: placement 0, offset 0, circle tag 0, radius,
    // no effects, aimed at enemies.
    let mut area = [0usize; 14];
    area[2 + 3] = 32_000;
    (area[2 + 9], area[2 + 11]) = (8, 6);
    let area_list = [area.as_ptr() as usize, table(2)];
    let circle = (Shape::Circle { radius: 32. }, Placement::Aim);
    let dash = (Shape::Movement { blink: false }, Placement::Aim);
    let read = |at: usize, apply: usize, size: usize| {
        let mut g = Geometry::default();
        unsafe {
            payload(
                base,
                at,
                Some(apply),
                size,
                Placement::Aim,
                &mut g,
                &mut 0,
                0,
            )
        };
        g.footprints
            .iter()
            .map(|f| (f.shape, f.placement))
            .collect::<Vec<_>>()
    };
    // Nightmare W: the circle is the move's own effect on arrival.
    let arrival = [1usize, area_list.as_ptr() as usize, 1, 5600, 60_000];
    assert_eq!(read(arrival.as_ptr() as usize, MOVE, 40), [dash, circle]);
    // Pole Warrior W: the circle beside the move in a Combine.
    let empty = [1usize, 1, 0, 8, 0, 5600, 60_000];
    let effects = [
        empty.as_ptr() as usize,
        table(1),
        area.as_ptr() as usize,
        table(2),
    ];
    let combine = [2usize, effects.as_ptr() as usize, 2];
    assert_eq!(read(combine.as_ptr() as usize, COMBINE, 24), [dash, circle]);
    // Without a move the circle stays around the caster.
    let alone = [area.as_ptr() as usize, table(2)];
    let combine = [1usize, alone.as_ptr() as usize, 1];
    assert_eq!(
        read(combine.as_ptr() as usize, COMBINE, 24),
        [(Shape::Circle { radius: 32. }, Placement::Caster)]
    );
}
#[test]
fn switch_by_buff_previews_the_branch_without_the_buff() {
    if !reader_reviewed() {
        return;
    }
    // Fake vtables [_, size, align, _, apply] for two RangeEffect-free
    // branches: a RangeProjectile (none) and a MoveTo (buff).
    let mut tables = [0usize; 10];
    let base = tables.as_ptr() as usize - RDATA_TABLE_BOUNDS.start();
    tables[1] = 120;
    tables[2] = 8;
    tables[4] = base + RANGE_PROJECTILE;
    tables[6] = 40;
    tables[7] = 8;
    tables[9] = base + MOVE;
    let (none_table, buff_table) = (tables.as_ptr() as usize, tables.as_ptr() as usize + 5 * 8);
    // Arc allocations: strong, weak, then the payload.
    let mut none = [0usize; 17];
    none[3] = 0x9c40; // circle radius 40000
    let buff = [1usize, 1, 0, 8, 0, 0x1194, 0];
    let switch = [
        0,
        1,
        0,
        none.as_ptr() as usize,
        none_table,
        buff.as_ptr() as usize,
        buff_table,
    ];
    let mut g = Geometry::default();
    unsafe {
        payload(
            base,
            switch.as_ptr() as usize,
            Some(SWITCH_BY_BUFF),
            56,
            Placement::Aim,
            &mut g,
            &mut 0,
            0,
        )
    };
    assert_eq!(g.footprints.len(), 1);
    assert_eq!(g.footprints[0].shape, Shape::Circle { radius: 40. });
    assert!(g.families.iter().all(|f| f != "native MoveTo"));
}
#[test]
fn inventory_dump_follows_only_effect_pointers_into_readable_memory() {
    if !reader_reviewed() {
        return;
    }
    // Two fake vtables side by side: [_, size, align, _, apply].
    let mut tables = [0usize; 10];
    let base = tables.as_ptr() as usize - RDATA_TABLE_BOUNDS.start();
    tables[1] = 32;
    tables[2] = 8;
    tables[4] = base + 0x2000;
    tables[6] = 16;
    tables[7] = 8;
    tables[9] = base + 0x3000;
    let (table_a, table_b) = (tables.as_ptr() as usize, tables.as_ptr() as usize + 5 * 8);
    // Arc allocations: strong, weak, then the payload.
    let child = [1usize, 1, 0x1f4, 0x2a];
    let child_arc = child.as_ptr() as usize;
    let parent = [1usize, 1, 7, child_arc, table_b, 9];
    let slot = [parent.as_ptr() as usize, table_a];
    let entity = slot.as_ptr() as usize - 0x4c0;
    let text = unsafe { dump(base, entity, 0x4c0, &|_, _| true) }.unwrap();
    assert_eq!(
        text,
        format!("<2000/32 [7 {child_arc:x} {table_b:x} 9] @8:<3000/16 [1f4 2a]>>")
    );
    // Nothing is read where memory is not confirmed readable.
    let text = unsafe { dump(base, entity, 0x4c0, &|_, _| false) }.unwrap();
    assert_eq!(text, "<2000/32 unread>");
    // No effect table: no dump at all.
    let empty = [0usize, 0];
    assert!(unsafe { dump(base, empty.as_ptr() as usize - 0x4c0, 0x4c0, &|_, _| true) }.is_none());
}
#[test]
fn borrowed_payloads_keep_live_dimensions_and_do_not_traverse_hit_children() {
    let mut bytes = [0usize; 19];
    bytes[0] = 1;
    bytes[1] = 20000; // forward center
    bytes[2] = 0;
    bytes[3] = 40000; // circle radius
    bytes[9] = 1;
    bytes[10] = 1;
    bytes[11] = 6; // target: EnemyWithoutTower (the hit-child vector is unreadable)
    let read = |bytes: &[usize]| {
        let mut g = Geometry::default();
        unsafe {
            payload(
                0,
                bytes.as_ptr() as usize,
                Some(RANGE),
                96,
                Placement::Aim,
                &mut g,
                &mut 0,
                0,
            );
        }
        g
    };
    let g = read(&bytes);
    assert_eq!(
        g.footprints,
        [crate::skill_preview::Footprint {
            shape: Shape::Circle { radius: 40. },
            placement: Placement::Forward { offset: 20. },
            allies: false,
            projectile: false,
        }]
    );
    // The same area for allies (AllyChampion) is marked for the ally colour.
    bytes[11] = 1;
    assert!(read(&bytes).footprints[0].allies);
    let mut projectile = [0usize; 19];
    projectile[1] = 6000;
    (projectile[9], projectile[10], projectile[11]) = (1, 8, 1); // hits in flight
    projectile[16] = 75000;
    let mut g = Geometry::default();
    unsafe {
        payload(
            0,
            projectile.as_ptr() as usize,
            Some(LINEAR),
            152,
            Placement::Aim,
            &mut g,
            &mut 0,
            0,
        );
    }
    assert_eq!(
        g.footprints[0].shape,
        Shape::Capsule {
            radius: 6.,
            length: 75.
        }
    );
    let mut channel = [0usize; 11];
    channel[3] = 130000;
    channel[4] = 3000;
    let mut g = Geometry::default();
    unsafe {
        payload(
            0,
            channel.as_ptr() as usize,
            Some(WHIP_LINE),
            88,
            Placement::Aim,
            &mut g,
            &mut 0,
            0,
        );
    }
    assert_eq!(
        g.footprints[0].shape,
        Shape::Corridor {
            radius: 3.,
            length: 130.
        }
    );
}
#[test]
fn opaque_payloads_and_invalid_vectors_are_not_dereferenced() {
    let mut g = Geometry::default();
    unsafe {
        payload(0, 1, Some(123), 152, Placement::Aim, &mut g, &mut 0, 0);
    }
    assert!(g.footprints.is_empty());
    assert_eq!(g.issues, ["unsupported native apply=7b size=152"]);
    let bad = [1usize, 1, 2];
    unsafe {
        payload(
            0,
            bad.as_ptr() as usize,
            Some(COMBINE),
            24,
            Placement::Aim,
            &mut g,
            &mut 0,
            0,
        );
    }
    assert!(g.issues.iter().any(|s| s == "invalid native effect vector"));
    unsafe {
        effect(0, 1, 1, Placement::Aim, &mut g, &mut 0, 0);
    }
    assert!(g.issues.iter().any(|s| s == "unrecognized effect table"));
}
#[test]
fn native_tags_use_current_collision_dimensions_not_cast_range() {
    assert_eq!(
        shape([0, 10000, 0, 0, 0, 0]),
        Some(Shape::Circle { radius: 10. })
    );
    assert_eq!(
        shape([2, 20000, 40000, 0, 0, 0]),
        Some(Shape::Rectangle {
            width: 20.,
            height: 40.
        })
    );
    assert_eq!(
        shape([3, 40000, 500, 0, 0, 0]),
        Some(Shape::Cone {
            radius: 40.,
            cosine: 0.5
        })
    );
    assert!(shape([3, 40000, 40000, 0, 0, 0]).is_none());
    assert!(shape([0, u64::MAX, 0, 0, 0, 0]).is_none());
    assert_eq!(
        shape([1, 3000, 100000, 200000, 230000, 200000]),
        Some(Shape::Segment {
            radius: 3.,
            from: (100., 200.),
            to: (230., 200.),
        })
    );
}
