//! Tests for `skill_preview.rs`: drawing.
use super::*;
#[test]
fn hud_hover_shows_reach_without_reusing_direction_or_target() {
    let mut geometry = Geometry::default();
    geometry.add(
        Shape::Corridor {
            radius: 5.,
            length: 80.,
        },
        Placement::Caster,
    );
    let preview = Preview {
        origin: (480000, 480000),
        aim: Some((600000, 600000)),
        casting: 2,
        self_target: false,
        allies: false,
        range: 45000,
        ready: true,
        geometry,
        target: None,
    };
    let d = hover_drawing(frame(), preview);
    let st = style();
    assert!(!d.strokes.is_empty());
    assert!(d
        .strokes
        .iter()
        .all(|s| [st.gray, st.ink, st.yellow, st.range_ready].contains(&rgb(s.color))));
    // The range's own rim is the cream sibling of the skill's yellow.
    assert!(d
        .strokes
        .iter()
        .any(|s| rgb(s.color) == st.range_ready && s.width == st.range_width));
    // The range itself is drawn in the skill's colour.
    assert!(d
        .strokes
        .iter()
        .any(|s| rgb(s.color) == st.yellow && s.width == st.hover_range_width));
    // A skill aimed in a direction: the ring is how far it reaches, the
    // 80 line on a cast range of 45 (the author's choice A, 2026-10-22;
    // before 1.5.2 the ring was the cast range, 90 px here).
    assert!(d
        .strokes
        .iter()
        .all(|s| (s.a.0 - 960.).hypot(s.a.1 - 540.) <= 160.01));
    assert!(d
        .strokes
        .iter()
        .any(|s| (s.a.0 - 960.).hypot(s.a.1 - 540.) > 150.));
}
#[test]
fn hud_hover_self_area_is_centered_and_unknown_shape_does_not_invent_area() {
    let mut geometry = Geometry::default();
    geometry.add(Shape::Circle { radius: 10. }, Placement::Aim);
    let preview = Preview {
        origin: (480000, 480000),
        aim: Some((600000, 600000)),
        casting: 3,
        self_target: true,
        allies: false,
        range: 45000,
        ready: false,
        geometry,
        target: None,
    };
    let d = hover_drawing(frame(), preview);
    let st = style();
    assert!(!d.strokes.is_empty());
    assert!(d
        .strokes
        .iter()
        .all(|s| rgb(s.color) == st.gray || rgb(s.color) == st.ink));
    assert_eq!(d.discs.len(), 1);
    assert_eq!(rgb(d.discs[0].color), st.gray);
    assert!(d
        .strokes
        .iter()
        .all(|s| (s.a.0 - 960.).hypot(s.a.1 - 540.) <= 20.01));
    let unknown = Preview {
        origin: (480000, 480000),
        aim: None,
        casting: 3,
        self_target: true,
        allies: false,
        range: 0,
        ready: true,
        geometry: Geometry::default(),
        target: None,
    };
    let d = hover_drawing(frame(), unknown);
    assert!(d.strokes.is_empty() && d.discs.is_empty());
}
#[test]
fn self_burst_uses_area_radius_without_reach_ring_or_self_brackets() {
    let mut geometry = Geometry::default();
    geometry.add(Shape::Circle { radius: 10. }, Placement::Caster);
    let d = drawing(
        frame(),
        Preview {
            origin: (480000, 480000),
            aim: Some((600000, 600000)),
            casting: 0,
            self_target: true,
            allies: false,
            range: 45000,
            ready: true,
            geometry,
            target: None,
        },
    );
    assert!(!d.strokes.is_empty());
    // Everything lies on or inside the 20 px area: no reach ring.
    assert!(d
        .strokes
        .iter()
        .all(|s| (s.a.0 - 960.).hypot(s.a.1 - 540.) <= 20.01));
    // No grip diamond at the caster.
    let top = (960., 540. - style().grip_size);
    assert!(!d.strokes.iter().any(|s| near(s.a, top) || near(s.b, top)));
    assert_eq!(d.discs.len(), 1);
}
#[test]
fn unit_input_can_draw_corridor_beyond_target_and_forward_circle() {
    let target = crate::combat::Unit {
        id: 29,
        position: (510000, 480000),
        radius: 1000,
        is_champion: true,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: None,
    };
    let mut geometry = Geometry::default();
    geometry.add(
        Shape::Corridor {
            radius: 3.,
            length: 130.,
        },
        Placement::Caster,
    );
    let d = drawing(
        frame(),
        Preview {
            origin: (480000, 480000),
            aim: Some((480000, 600000)),
            casting: 0,
            self_target: false,
            allies: false,
            range: 45000,
            ready: true,
            geometry,
            target: Some(target),
        },
    );
    // The corridor edge runs the full 130 units past the target.
    assert!(d.strokes.iter().any(|s| near(s.b, (1220., 546.))));
    // The target gets the enemy ground arc.
    assert!(d.strokes.iter().any(|s| rgb(s.color) == style().enemy));
    let mut geometry = Geometry::default();
    geometry.add(
        Shape::Circle { radius: 40. },
        Placement::Forward { offset: 20. },
    );
    let d = drawing(
        frame(),
        Preview {
            origin: (480000, 480000),
            aim: Some((500000, 480000)),
            casting: 1,
            self_target: false,
            allies: false,
            range: 40000,
            ready: true,
            geometry,
            target: None,
        },
    );
    // The 40-unit circle 20 units ahead: its rim passes (1080, 540).
    assert!(d
        .strokes
        .iter()
        .any(|s| rgb(s.color) == style().yellow && near(s.a, (1080., 540.))));
}
#[test]
fn strips_cover_a_shape_once_without_overlap() {
    let square = [(0., 0.), (10., 0.), (10., 9.), (0., 9.)];
    let s = strips(&square, 3.);
    assert_eq!(s.len(), 3);
    assert!(s
        .iter()
        .all(|(a, b, h)| a.0 == 0. && b.0 == 10. && *h == 3.));
    assert_eq!(
        s.iter().map(|(a, _, _)| a.1).collect::<Vec<_>>(),
        [1.5, 4.5, 7.5]
    );
    let s = strips(&[(0., 0.), (10., 0.), (10., 7.), (0., 7.)], 3.);
    assert_eq!(s.last().unwrap().2, 1.);
    assert!(strips(&[(0., 0.), (1., 1.)], 3.).is_empty());
}
#[test]
fn a_dash_is_the_bullet_of_design_k() {
    let st = style();
    let ink = Ink::of(st, true);
    // The design's sample: 150 world units along +x at 1 px per unit.
    let mut d = Drawing::default();
    dash(&mut d, st, (0., 0.), (150., 0.), ink, 1.);
    let has = |d: &Drawing, a: Point, b: Point, width: f32, color: u32, z: i32| {
        d.strokes.iter().any(|s| {
            near(s.a, a)
                && near(s.b, b)
                && (s.width - width).abs() < 0.01
                && s.color == color
                && s.z == z
        })
    };
    let dark = alpha(st.ink, 0.8);
    // Edges, body strips (nose 14, body 136), nose steps and their ink.
    assert!(has(&d, (0., -5.75), (136., -5.75), 1.5, dark, Z_INK));
    assert!(has(&d, (0., 5.75), (136., 5.75), 1.5, dark, Z_INK));
    let third = 136. / 3.;
    assert!(has(
        &d,
        (0., 0.),
        (third, 0.),
        10.,
        alpha(st.yellow, 0.14),
        Z_FILL
    ));
    assert!(has(
        &d,
        (third, 0.),
        (2. * third, 0.),
        10.,
        alpha(st.yellow, 0.3),
        Z_FILL
    ));
    assert!(has(
        &d,
        (2. * third, 0.),
        (136., 0.),
        10.,
        alpha(st.yellow, 0.5),
        Z_FILL
    ));
    assert!(has(&d, (136., 0.), (139.5, 0.), 13., dark, Z_INK));
    assert!(has(
        &d,
        (136., 0.),
        (139.5, 0.),
        10.,
        alpha(st.yellow, 0.95),
        Z_MAIN
    ));
    assert!(has(
        &d,
        (143., 0.),
        (146.5, 0.),
        5.,
        alpha(st.yellow, 0.95),
        Z_MAIN
    ));
    assert!(has(&d, (146.5, 0.), (150., 0.), 5.5, dark, Z_INK));
    assert!(has(
        &d,
        (146.5, 0.),
        (150., 0.),
        2.5,
        alpha(st.white, 0.95),
        Z_CORE
    ));
    assert_eq!(d.strokes.len(), 2 + 3 + 8);
    // Nothing behind the caster or past the end.
    assert!(d
        .strokes
        .iter()
        .all(|s| s.a.0 >= -0.01 && s.b.0 <= 150.01 && s.a.0 <= s.b.0));
    // A short dash: the nose is 30 % of it (20 units: nose 6, body 14),
    // and widths and lengths scale with the camera.
    let mut d = Drawing::default();
    dash(&mut d, st, (0., 0.), (40., 0.), ink, 2.);
    assert!(has(
        &d,
        (28., 0.),
        (31., 0.),
        20.,
        alpha(st.yellow, 0.95),
        Z_MAIN
    ));
    assert!(has(
        &d,
        (37., 0.),
        (40., 0.),
        5.,
        alpha(st.white, 0.95),
        Z_CORE
    ));
    // Not ready: grey, with a grey point.
    let mut d = Drawing::default();
    dash(&mut d, st, (0., 0.), (0., 150.), Ink::of(st, false), 1.);
    assert!(has(
        &d,
        (0., 146.5),
        (0., 150.),
        2.5,
        alpha(st.gray, 0.95),
        Z_CORE
    ));
    // No length, nothing drawn.
    let mut d = Drawing::default();
    dash(&mut d, st, (5., 5.), (5., 5.), ink, 1.);
    assert!(d.strokes.is_empty());
}
#[test]
fn a_travelling_strip_has_chevrons_and_a_still_one_none() {
    let st = style();
    let ink = Ink::of(st, true);
    let inner = |d: &Drawing| {
        d.strokes
            .iter()
            .filter(|s| rgb(s.color) == st.white && s.width == st.corridor_chevron_width)
            .count()
    };
    let mut d = Drawing::default();
    corridor_body(&mut d, st, (0., 0.), (100., 0.), 8., ink, End::Plain);
    assert!(inner(&d) >= 4);
    let mut d = Drawing::default();
    corridor_body(&mut d, st, (0., 0.), (100., 0.), 8., ink, End::Still);
    assert_eq!(inner(&d), 0);
    assert!(d.strokes.iter().all(|s| s.a.0 <= 100.5 && s.b.0 <= 100.5));
    // A fan's projectile ends in a half circle its width past the end.
    let mut d = Drawing::default();
    corridor_body(&mut d, st, (0., 0.), (100., 0.), 8., ink, End::Round);
    let ahead = d
        .strokes
        .iter()
        .flat_map(|s| [s.a.0, s.b.0])
        .fold(f32::MIN, f32::max);
    assert!((ahead - 108.).abs() < 0.1);
}
#[test]
fn a_cone_at_the_caster_sweeps_toward_the_aim() {
    // Ice Mage R: 70-unit, 90° cone from the caster, aimed straight down.
    let mut geometry = Geometry::default();
    geometry.add(
        Shape::Cone {
            radius: 70.,
            cosine: 0.707,
        },
        Placement::Caster,
    );
    let d = drawing(
        frame(),
        Preview {
            origin: (480000, 480000),
            aim: Some((480000, 600000)),
            casting: 2,
            self_target: false,
            allies: false,
            range: 70000,
            ready: true,
            geometry,
            target: None,
        },
    );
    // Its spine runs from the caster (960, 540) toward +y.
    let st = style();
    assert!(d.strokes.iter().any(|s| s.z == Z_TOP
        && rgb(s.color) == st.yellow
        && (s.a.0 - 960.).abs() < 0.01
        && s.b.1 > s.a.1 + 50.));
}
#[test]
fn dancer_fan_follows_the_game_spread() {
    // 4 blades: 0, +30, +60, -30; 5: symmetric; 10: 12-degree steps.
    assert_eq!(fan_offsets(4), [0., 30., 60., -30.]);
    assert_eq!(fan_offsets(5), [0., 30., 60., -30., -60.]);
    assert_eq!(fan_offsets(10)[1], 12.);
    assert_eq!(fan_offsets(10)[9], -48.);
    assert_eq!(fan_offsets(1), [0.]);
    // +90 turns +x (screen right) to +y (screen down): clockwise.
    let v = turned((1., 0.), 90.);
    assert!(v.0.abs() < 1e-6 && (v.1 - 1.).abs() < 1e-6);
    // Drawn: two edges and a closing end per blade.
    let mut geometry = Geometry::default();
    geometry.add(
        Shape::Fan {
            count: 4,
            radius: 10.,
            length: 134.,
            rounded: false,
        },
        Placement::Caster,
    );
    let d = drawing(
        frame(),
        Preview {
            origin: (480000, 480000),
            aim: Some((600000, 480000)),
            casting: 2,
            self_target: false,
            allies: false,
            range: 130000,
            ready: true,
            geometry,
            target: None,
        },
    );
    let st = style();
    let edges = d
        .strokes
        .iter()
        .filter(|s| s.z == Z_CORE && s.width == st.corridor_edge_width && rgb(s.color) == st.yellow)
        .count();
    assert_eq!(edges, 12);
}
#[test]
fn a_line_is_an_aurum_lane() {
    let st = style();
    let ink = Ink::of(st, true);
    // Kassadin W at 2 px per unit: 70 px each side of a 70 px line.
    let mut d = Drawing::default();
    lane(&mut d, st, (0., 0.), (70., 0.), 70., true, ink);
    let reach = |d: &Drawing, f: fn(Point) -> f32| {
        d.strokes
            .iter()
            .flat_map(|s| [s.a, s.b])
            .map(f)
            .fold(f32::MIN, f32::max)
    };
    // The core edge runs round the rounded end, 70 px past the line.
    let core = |s: &&Stroke| s.z == Z_MAIN && (s.width - st.lane_core_width).abs() < 1e-6;
    let ahead = d.strokes.iter().filter(core).flat_map(|s| [s.a.0, s.b.0]);
    assert!((ahead.fold(f32::MIN, f32::max) - 140.).abs() < 0.5);
    // Nothing behind the caster: the lane starts just ahead of it.
    assert!(reach(&d, |p| -p.0) < 0.01);
    // The tip star sits at the end of the rounded part.
    assert!(d
        .strokes
        .iter()
        .any(|s| s.z == Z_TOP && (s.a.0 - (140. + st.lane_tip_star)).abs() < 0.5));
    // The core brightens from deep to the skill's colour.
    let deep = mix(st.ink, st.yellow, st.lane_core_deep);
    assert!(d
        .strokes
        .iter()
        .any(|s| rgb(s.color) == rgb(mix(deep, st.yellow, 0.5 / 24.))));
    // A flat line ends straight: nothing past it but the tip star.
    let mut d = Drawing::default();
    lane(&mut d, st, (0., 0.), (200., 0.), 10., false, ink);
    assert!(d
        .strokes
        .iter()
        .filter(|s| s.z != Z_TOP)
        .all(|s| s.a.0 <= 200.01 && s.b.0 <= 200.01));
    // No crescents on that short, wide lane; a long one has two.
    let crescent = |d: &Drawing| {
        d.strokes
            .iter()
            .filter(|s| (s.width - st.lane_crescent_width).abs() < 1e-6)
            .count()
    };
    let mut d = Drawing::default();
    lane(&mut d, st, (0., 0.), (70., 0.), 70., true, ink);
    assert_eq!(crescent(&d), 0);
    let mut d = Drawing::default();
    lane(&mut d, st, (0., 0.), (300., 0.), 20., true, ink);
    assert_eq!(crescent(&d), 20);
    // A thin, short line still draws and stays within the stroke budget.
    let mut d = Drawing::default();
    lane(&mut d, st, (0., 0.), (12., 0.), 2., true, ink);
    assert!(!d.strokes.is_empty() && d.strokes.len() < 600);
    // Grey when not ready.
    let mut d = Drawing::default();
    lane(
        &mut d,
        st,
        (0., 0.),
        (100., 0.),
        10.,
        true,
        Ink::of(st, false),
    );
    assert!(d.strokes.iter().all(|s| rgb(s.color) != st.yellow));
}
#[test]
fn a_direction_skill_ring_shows_how_far_it_reaches() {
    let preview = |casting, geometry| Preview {
        origin: (0, 0),
        aim: None,
        casting,
        self_target: false,
        allies: false,
        range: 100000,
        ready: true,
        geometry,
        target: None,
    };
    // Tale Q: a 180 shot on a cast range of 100, a flat line here.
    let mut tale = Geometry::default();
    tale.add(
        Shape::Corridor {
            radius: 5.,
            length: 180.,
        },
        Placement::Caster,
    );
    assert_eq!(ring_radius(&preview(2, tale.clone())), 180.);
    // As a projectile it has rounded ends: its radius further.
    let mut shot = Geometry::default();
    shot.add_projectile(
        Shape::Corridor {
            radius: 5.,
            length: 180.,
        },
        Placement::Caster,
    );
    assert_eq!(
        shot.footprints[0].shape,
        Shape::Capsule {
            radius: 5.,
            length: 180.
        }
    );
    assert!(shot.footprints[0].projectile);
    assert_eq!(ring_radius(&preview(2, shot)), 185.);
    // Cast at a point or on a unit: the cast range still limits it.
    assert_eq!(ring_radius(&preview(1, tale.clone())), 100.);
    assert_eq!(ring_radius(&preview(0, tale)), 100.);
    // A dash of a fixed length; a line as long as the cast range; a
    // circle at the aim: never less than the cast range.
    let mut bulldozer = Geometry::default();
    bulldozer.add(
        Shape::Movement { blink: false },
        Placement::End { length: 84. },
    );
    // Bulldozer Q's 84 charge on its cast range of 72.
    let charge = Preview {
        range: 72000,
        ..preview(2, bulldozer.clone())
    };
    assert_eq!(ring_radius(&charge), 84.);
    assert_eq!(ring_radius(&preview(2, bulldozer)), 100.);
    let mut line = Geometry::default();
    line.add(
        Shape::Corridor {
            radius: 5.,
            length: 0.,
        },
        Placement::Caster,
    );
    line.add(Shape::Circle { radius: 300. }, Placement::Aim);
    assert_eq!(ring_radius(&preview(2, line)), 100.);
}
#[test]
fn wall_fills_with_one_strip_and_brightens_its_short_ends() {
    let st = style();
    let mut d = Drawing::default();
    wall(&mut d, st, (100., 100.), (50., 10.), Ink::of(st, true));
    // One 20 px strip along the long (horizontal) axis.
    let fills: Vec<_> = d.strokes.iter().filter(|s| s.z == Z_FILL).collect();
    assert_eq!(fills.len(), 1);
    assert_eq!(fills[0].width, 20.);
    assert!(near(fills[0].a, (50., 100.)) && near(fills[0].b, (150., 100.)));
    // The short ends are the vertical edges.
    let ends: Vec<_> = d
        .strokes
        .iter()
        .filter(|s| s.z == Z_TOP && s.width == st.wall_end_width)
        .collect();
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().all(|s| s.a.0 == s.b.0));
}
#[test]
fn unavailable_skills_are_gray_and_beyond_range_is_orange() {
    let st = style();
    let mut geometry = Geometry::default();
    geometry.add(Shape::Circle { radius: 10. }, Placement::Aim);
    let preview = |ready| Preview {
        origin: (480000, 480000),
        aim: Some((600000, 480000)),
        casting: 1,
        self_target: false,
        allies: false,
        range: 40000,
        ready,
        geometry: geometry.clone(),
        target: None,
    };
    let d = drawing(frame(), preview(true));
    assert!(d.strokes.iter().any(|s| rgb(s.color) == st.orange));
    assert!(d.strokes.iter().any(|s| rgb(s.color) == st.yellow));
    let d = drawing(frame(), preview(false));
    assert!(d
        .strokes
        .iter()
        .all(|s| [st.gray, st.ink].contains(&rgb(s.color))));
}
#[test]
fn the_range_is_a_sibling_of_the_skill_colour_with_a_faint_fill() {
    let st = style();
    assert_eq!(range_color(st, true, false), st.range_ready);
    assert_eq!(range_color(st, true, true), st.range_ally);
    assert_eq!(range_color(st, false, true), st.gray);
    // Distinct from the shapes' colours, and fainter than their fill.
    assert!(st.range_ready != st.yellow && st.range_ally != st.ally);
    assert!(st.range_fill < st.area_fill);
    let mut d = Drawing::default();
    range_ring(&mut d, st, (960., 540.), 100., st.range_ready);
    assert_eq!(d.discs.len(), 1);
    assert_eq!(rgb(d.discs[0].color), st.range_ready);
}
#[test]
fn forward_centers_and_cone_threshold_match_native_geometry() {
    assert_eq!(
        placed(
            (10., 20.),
            (13., 24.),
            Placement::Forward { offset: 10. },
            100.,
            0
        ),
        (16., 28.)
    );
    assert_eq!(
        placed(
            (10., 20.),
            (13., 24.),
            Placement::Forward { offset: 10. },
            100.,
            2
        ),
        (10., 20.)
    );
    assert_eq!(
        placed((10., 20.), (130., 240.), Placement::Aim, 100., 0),
        (130., 240.)
    );
    let p = cone((0., 0.), (1., 0.), 40., 0.5);
    assert!((p[1].0 - 20.).abs() < 0.01 && (p[1].1 + 34.641).abs() < 0.01);
    assert_eq!(
        corridor((0., 0.), (10., 0.), 3.).unwrap(),
        [(0., 3.), (10., 3.), (10., -3.), (0., -3.)]
    );
}
#[test]
fn clipping_keeps_offscreen_crossing_lines_and_cuts_minimap_and_hud() {
    let viewport = Rect {
        x: 0.,
        y: 0.,
        w: 200.,
        h: 100.,
    };
    let blockers = [
        Rect {
            x: 40.,
            y: 10.,
            w: 20.,
            h: 80.,
        },
        Rect {
            x: 150.,
            y: 0.,
            w: 50.,
            h: 100.,
        },
    ];
    let segments = visible((-50., 50.), (250., 50.), viewport, &blockers, 2.);
    assert_eq!(segments.len(), 2);
    for (a, b) in segments {
        let mid = lerp(a, b, 0.5);
        assert!(viewport.contains(mid));
        assert!(!blockers.iter().any(|r| r.contains(mid)));
        assert!((a.1 - 50.).abs() < 0.01 && (b.1 - 50.).abs() < 0.01);
    }
    assert!(visible((50., 20.), (50., 80.), viewport, &blockers, 2.).is_empty());
}
#[test]
fn an_area_for_allies_is_drawn_in_the_ally_colour_unless_on_cooldown() {
    let st = style();
    let preview = |ready| {
        let mut geometry = Geometry::default();
        geometry.add_for(Shape::Circle { radius: 60. }, Placement::Caster, true);
        geometry.add(Shape::Circle { radius: 40. }, Placement::Caster);
        Preview {
            origin: (480000, 480000),
            aim: Some((600000, 480000)),
            casting: 3,
            self_target: false,
            allies: false,
            range: 0,
            ready,
            geometry,
            target: None,
        }
    };
    let colours = |d: &Drawing| {
        let has = |c| d.strokes.iter().any(|s| rgb(s.color) == c);
        (has(st.ally), has(st.yellow))
    };
    // The shield ring in the ally colour, the pull ring in yellow.
    assert_eq!(colours(&drawing(frame(), preview(true))), (true, true));
    assert_eq!(
        colours(&hover_drawing(frame(), preview(true))),
        (true, true)
    );
    assert_eq!(colours(&drawing(frame(), preview(false))), (false, false));
    // Declared effects name their target.
    let ally = serde_json::json!({"target": "AllyChampion"});
    let enemy = serde_json::json!({"applied_target": "EnemyWithoutTower"});
    assert!(declared_allies(&ally) && !declared_allies(&enemy));
    assert!(targets_allies(4) && !targets_allies(5) && !targets_allies(13));
}
#[test]
fn footprint_world_dimensions_scale_with_camera_and_render_is_bounded() {
    let frame = CameraFrame {
        viewport: Rect {
            x: 0.,
            y: 0.,
            w: 1920.,
            h: 1080.,
        },
        minimap: Rect {
            x: 1600.,
            y: 750.,
            w: 320.,
            h: 330.,
        },
        center: (480., 480.),
        extent: (1024., 1024.),
        zoom: 1.,
    };
    for extent in [512., 1024., 2048.] {
        let frame = CameraFrame {
            extent: (extent, extent),
            zoom: 1.,
            ..frame
        };
        let d = drawing(
            frame,
            Preview {
                origin: (480000, 480000),
                aim: Some((550000, 480000)),
                casting: 2,
                range: 120000,
                ready: true,
                self_target: false,
                allies: false,
                geometry: Geometry {
                    footprints: vec![Footprint {
                        shape: Shape::Corridor {
                            radius: 10.,
                            length: 120.,
                        },
                        placement: Placement::Caster,
                        allies: false,
                        projectile: false,
                    }],
                    ..Geometry::default()
                },
                target: None,
            },
        );
        assert!(d.strokes.len() < MAX_STROKES);
        let edge = 540. + 10. * 2048. / extent;
        assert!(d
            .strokes
            .iter()
            .any(|s| rgb(s.color) == style().yellow && (s.a.1 - edge).abs() < 0.01));
        assert!(d
            .strokes
            .iter()
            .all(|s| [s.a.0, s.a.1, s.b.0, s.b.1].into_iter().all(f32::is_finite)));
    }
}
#[test]
fn the_attack_range_ring_shows_the_range_after_the_cast() {
    // Bombardier Q: attack range 65, deploying adds 50.
    assert_eq!(reach_radius(65., 50., false), 115.);
    // Deployed, the attack range already reads 115; packing returns to 65.
    assert_eq!(reach_radius(115., 50., true), 65.);
    assert_eq!(reach_radius(30., 50., true), 0.);
    let g = assigned(&serde_json::json!({"type": "attack_reach", "extra": 50})).unwrap();
    assert!(matches!(g.footprints[0].shape, Shape::Reach { extra } if extra == 50.));
    assert!(assigned(&serde_json::json!({"type": "attack_reach"})).is_none());
}
