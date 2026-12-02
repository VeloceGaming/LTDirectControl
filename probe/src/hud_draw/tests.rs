//! Tests for `hud_draw.rs`.
use super::*;
use crate::draw_list::Cmd;
const TOP: f32 = 934.;
fn rects(v: &HudView, z: i32) -> Vec<(Rect, u32)> {
    let mut list = DrawList::default();
    build(v, None, &mut list);
    list.commands()
        .iter()
        .filter_map(|c| match *c {
            Cmd::Rect {
                rect, z: cz, color, ..
            } if cz == z => Some((rect, color)),
            _ => None,
        })
        .collect()
}
/// The texts drawn at z `z`, with their boxes.
fn texts(v: &HudView, z: i32) -> Vec<(String, Rect)> {
    let mut list = DrawList::default();
    build(v, None, &mut list);
    list.commands()
        .iter()
        .filter_map(|c| match *c {
            Cmd::Text {
                rect, z: cz, text, ..
            } if cz == z => Some((list.text_of(text).to_owned(), rect)),
            _ => None,
        })
        .collect()
}
fn shown() -> HudView {
    HudView {
        shown: true,
        ..Default::default()
    }
}
fn inside((x, y, w, h): Rect, (ix, iy, iw, ih): Rect) -> bool {
    x >= ix && y >= iy && x + w <= ix + iw && y + h <= iy + ih
}
#[test]
fn the_island_holds_skills_items_next_purchase_and_health() {
    for count in [4, 6] {
        let columns = item_columns(count);
        assert_eq!(columns, 3);
        let island = island(columns);
        // Centred under the battlefield, clear of the screen's bottom.
        assert_eq!(island.0 + island.2 / 2., 960.);
        assert!(island.1 + island.3 + 6. <= ROOT.1);
        for i in 0..3 {
            let x = SKILL_X + SKILL_STEP * i as f32;
            assert!(inside((x - 2., SKILL_Y - 2., 84., 84.), island));
        }
        for i in 0..count {
            let (x, y) = item_slot(count, i);
            assert!(inside((x, y, 36., 36.), island), "item {i} of {count}");
            assert!(x >= SKILL_X + 2. * SKILL_STEP + 82., "items right of R");
        }
        let (nx, ny) = next_tile(columns);
        assert!(inside((nx, ny, RING, RING), island));
        assert!(nx >= item_slot(count, 2).0 + 36. + 8.);
        let (hx, hw) = health_bar(columns);
        assert!(inside((hx - 2., HEALTH_Y - 2., hw + 4., 28.), island));
    }
    // Eight items: four columns, the island one column wider.
    assert_eq!(item_columns(8), 4);
    assert_eq!(island(4).2, island(3).2 + 40.);
    assert_eq!(item_slot(8, 4), (ITEMS.0, ITEMS.1 + ITEM_STEP.1));
    assert!(inside(
        (next_tile(4).0, next_tile(4).1, RING, RING),
        island(4)
    ));
}
#[test]
fn the_purchase_column_draws_the_route_and_the_side_panel_the_second_tile() {
    use crate::item_progress::Piece;
    let mut v = shown();
    let (nx, ny) = next_tile(3);
    v.column.pieces = vec![
        Piece::Owned,
        Piece::Covered,
        Piece::Filling(0.5),
        Piece::Waiting,
    ];
    v.column.second = SecondTile::Ready;
    v.column.need.shown = true;
    v.column.need.set("300");
    // The route: the target's 48 px well, then one piece per step on its
    // 4 px border (44 px of centre line each, 4 px gaps), clockwise.
    let well = (nx, TOP + ny, RING, RING);
    assert!(rects(&v, 1002).contains(&(well, WELL)));
    let border = rects(&v, 1003);
    assert!(border.contains(&((nx, TOP + ny, 40., 4.), OWNED)));
    assert!(border.contains(&((nx + 44., TOP + ny, 4., 40.), hud_look::YELLOW)));
    assert!(border.iter().any(|(_, c)| *c == WAITING));
    // The filling piece: half lit, with a white 2 px leading edge.
    assert!(rects(&v, 1004).iter().any(|(_, c)| *c == FILLING));
    assert!(rects(&v, 1005).iter().any(|(_, c)| *c == 0xffffffff));
    // The side panel closed: no second tile, no number.
    let (sx, sy) = panel_tile(3);
    let second = (sx, TOP + sy, PANEL_TILE, PANEL_TILE);
    assert!(!rects(&v, 1002).contains(&(second, hud_look::YELLOW)));
    assert!(!texts(&v, 1005).iter().any(|(t, _)| t == "300"));
    // Out: the ready tile (yellow, its corners cut) and the gold still
    // needed.
    v.column.panel.open = 1.;
    v.column.panel.alpha = 1.;
    assert!(rects(&v, 1002).contains(&(second, hud_look::YELLOW)));
    assert_eq!(rects(&v, 1006).len(), 4);
    assert!(texts(&v, 1005).iter().any(|(t, _)| t == "300"));
    // Its top edge continues the island's (one straight line).
    let (l, t) = panel_at(3);
    assert!(rects(&v, 1000).contains(&((l - 6., TOP + t - 2., 8., 2.), hud_look::PAPER)));
    // Blocked: every piece red, no gold still needed.
    v.column.blocked = true;
    assert!(rects(&v, 1003).iter().all(|(_, c)| *c == BLOCKED));
    assert!(!texts(&v, 1005).iter().any(|(t, _)| t == "300"));
    // Nothing while Manual shopping has nothing queued.
    v.column.blocked = false;
    v.column.shown = false;
    assert!(rects(&v, 1003).is_empty());
}
#[test]
fn the_turret_rises_out_of_the_island_and_shows_its_tiles_once_up() {
    let mut v = shown();
    let (edge, top) = turret_top();
    v.column.turret.tiles = 2;
    v.column.turret.step = true;
    v.column.turret.open = 0.5;
    // Half up: only its lower half shows, no tiles yet.
    let walls = rects(&v, 1000);
    let paper = walls.iter().filter(|(_, c)| *c == hud_look::PAPER);
    assert!(paper.clone().all(|(r, _)| r.1 >= TOP + top + 20.));
    let y = TOP + turret_tile_y();
    assert!(!rects(&v, 1001).iter().any(|(r, _)| r.1 == y));
    assert!(y < TOP + edge);
    // Up, contents in: two order tiles and the step's tile.
    v.column.turret.open = 1.;
    v.column.turret.alpha = 1.;
    let tiles = rects(&v, 1001);
    assert!(tiles.contains(&((TURRET_TILE, y, 24., 24.), SECOND_BORDER)));
    assert!(tiles.contains(&((TURRET_TILE + 28., y, 24., 24.), SECOND_BORDER)));
    assert!(tiles.contains(&((TURRET_STEP, y, 24., 24.), SECOND_BORDER)));
    assert!(rects(&v, 1000)
        .iter()
        .any(|(r, c)| *c == hud_look::PAPER && r.1 == TOP + top));
}
#[test]
fn caps_name_the_bound_keys_grow_clear_of_their_neighbours_and_hide_when_unbound() {
    use crate::settings::Chord;
    let mut v = shown();
    // Q on its slot; no recall cap or house any more (1.7.7-dev6).
    assert!(texts(&v, 1006)
        .iter()
        .any(|(t, r)| t == "Q" && *r == (SKILL_X + 3., TOP + SKILL_Y + 3., 22., 22.)));
    assert!(!rects(&v, 1002)
        .iter()
        .any(|(r, _)| r.1 == TOP + 108. && r.3 == 20.));
    // The gold: 21 px, 18 from five characters (the design).
    assert_eq!(gold_set("104"), Set::B);
    assert_eq!(gold_set("12345"), Set::M);
    // Q on Mouse4: M4, the cap wider to the right; R unbound: no cap.
    v.keys.skills[0].set(Some(Chord { code: 5, mods: 0 }));
    v.keys.skills[2].set(None);
    let m4 = skill_cap(&v.keys.skills[0]);
    assert!(m4 > 22.);
    assert!(rects(&v, 1005).contains(&((SKILL_X + 3., TOP + SKILL_Y + 3., m4, 22.), 0xeeececff)));
    let letters = texts(&v, 1006);
    assert!(letters.iter().any(|(t, _)| t == "M4"));
    assert!(letters.iter().any(|(t, _)| t == "W"));
    assert_eq!(letters.len(), 2);
    // The widest chord is clamped to its slot: 3 px inset each side.
    v.keys.skills[1].set(Some(Chord {
        code: 0x7b,
        mods: 7,
    }));
    assert_eq!(skill_cap(&v.keys.skills[1]), 74.);
    assert!(crate::key_cap::width("C+S+A+F12", 22., 14., "W") > 74.);
}
#[test]
fn the_panels_slide_down_and_right_while_away() {
    let mut v = shown();
    v.kills.set("3");
    let find = |v: &HudView| {
        let t = texts(v, 1005);
        let kills = t.iter().find(|(s, _)| s == "3").map(|(_, r)| *r);
        let island = rects(v, 1000).first().map(|(r, _)| *r);
        (kills, island)
    };
    let (kills, island) = find(&v);
    let (k, i) = (kills.unwrap(), island.unwrap());
    // The K/D/A sits in the top right panel, above the input delay (y 56).
    assert!(k.1 >= TOP_RIGHT.1 && k.1 + k.3 <= 56.);
    v.slide = 0.;
    let (k0, i0) = find(&v);
    assert_eq!(k0.unwrap(), (k.0 + 240., k.1, k.2, k.3));
    assert_eq!(i0.unwrap(), (i.0, i.1 + 160., i.2, i.3));
    assert_eq!(slide_offset(0.), 160.);
    assert_eq!(slide_offset(1.), 0.);
}
