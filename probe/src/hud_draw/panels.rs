//! The HUD's item column, its second tiles, the purchase panel, the turret,
//! the health row and the top-right readouts.
use super::*;
// ---- The purchase column (1.7.11-dev7, v2 in dev8) -------------------------
// Designs `design/hud/item-progress-locked/LOCKED.md` and
// `design/hud/item-progress-v2/LOCKED.md` (local): the target's tile border
// is its route, one piece per step, clockwise from the top left; the second
// tile and the gold still needed are in a side panel out of the island.

/// The tiles' well and the column's colours.
pub(super) const WELL: u32 = 0x141211ff;
pub(super) const MUTED: u32 = 0xa8a39dff;
pub(super) const OWNED: u32 = hud_look::PAPER;
pub(super) const WAITING: u32 = 0x34302bff;
pub(super) const FILLING: u32 = 0x8f8a83ff;
pub(super) const BLOCKED: u32 = 0xef6471ff;
pub(super) const SECOND_BORDER: u32 = 0x4b4a49ff;
pub(super) const TURRET_DARK: u32 = 0x2b2825ff;
/// The target tile: 48 px, its route on a 4 px border with 4 px gaps; the
/// border's centre line is 4 x 44 px.
pub const RING: f32 = 48.;
pub(super) const RING_W: f32 = 4.;
pub(super) const RING_SIDE: f32 = RING - RING_W;
pub(super) const RING_GAP: f32 = 4.;
/// The side panel's fill (out of the island's right edge, its top on the
/// island's) and its second tile's size.
pub const PANEL: (f32, f32) = (56., 68.);
pub const PANEL_TILE: f32 = 32.;

/// `len` px of the route border from `from` (along its centre line,
/// clockwise from the top left corner), in `color`.
pub(super) fn ring_run(
    list: &mut DrawList,
    (x, y): (f32, f32),
    from: f32,
    len: f32,
    z: i32,
    color: u32,
) {
    let (s, w) = (RING_SIDE, RING_W);
    let (mut a, end) = (from.max(0.), (from + len).min(4. * s));
    while a < end {
        let side = (a / s).floor().min(3.);
        let t0 = a - side * s;
        let t1 = (end - side * s).min(s);
        let r = match side as u8 {
            0 => (x + t0, y, t1 - t0, w),
            1 => (x + s, y + t0, w, t1 - t0),
            2 => (x + RING - t1, y + s, t1 - t0, w),
            _ => (x, y + RING - t1, w, t1 - t0),
        };
        list.rect(r, z, 0., color);
        a = side * s + t1;
    }
}
/// The target tile: its well and its route.
pub(super) fn route(list: &mut DrawList, at: (f32, f32), c: &ColumnView) {
    use crate::item_progress::Piece;
    list.rect((at.0, at.1, RING, RING), 1002, 0., c.background);
    let perimeter = 4. * RING_SIDE;
    let seg = perimeter / c.pieces.len().max(1) as f32;
    for (i, piece) in c.pieces.iter().enumerate() {
        let from = (i as f32 * seg).round();
        let len = if c.pieces.len() == 1 {
            perimeter
        } else {
            ((i + 1) as f32 * seg - RING_GAP).round() - from
        };
        let color = match piece {
            _ if c.blocked => BLOCKED,
            _ if c.ding == Some(i) => 0xffffffff,
            Piece::Owned => OWNED,
            Piece::Covered => hud_look::YELLOW,
            Piece::Filling(_) | Piece::Waiting => WAITING,
        };
        ring_run(list, at, from, len, 1003, color);
        if let (Piece::Filling(share), false) = (piece, c.blocked) {
            if *share > 0. {
                // Grey up to the share, with a 2 px white leading edge.
                let f = ((len * share / 2.).round() * 2.).max(2.);
                ring_run(list, at, from, f, 1004, FILLING);
                ring_run(list, at, from + f - 2., 2., 1005, 0xffffffff);
            }
        }
    }
}
/// The side panel's fill corner (x, y) in the root: the island's right
/// edge, the island's top.
pub fn panel_at(columns: usize) -> (f32, f32) {
    let (x, y, w, _) = island(columns);
    (x + w, y)
}
/// The panel's second tile's corner (its icon is a tree node 2 px inside).
pub fn panel_tile(columns: usize) -> (f32, f32) {
    let (l, t) = panel_at(columns);
    (l + ((PANEL.0 - PANEL_TILE) / 2.).round(), t + 8.)
}
/// The pin's place: stuck in the panel's top right corner, over its edge.
pub fn pin_rect(columns: usize) -> Rect {
    let (l, t) = panel_at(columns);
    (l + PANEL.0 - 8., t - 12., 14., 18.)
}
/// The panel's footprint with its edge, shadow and pin (clicks and hover).
pub fn panel_bounds(columns: usize) -> Rect {
    let (l, t) = panel_at(columns);
    (l, t - 12., PANEL.0 + 8., PANEL.1 + 16.)
}
/// The second tile: the part the gold goes to, what you would hold now,
/// the next order or the waiting first order (its icon is a tree node).
pub(super) fn second(list: &mut DrawList, (x, y): (f32, f32), c: &ColumnView, marks: bool) {
    let size = PANEL_TILE;
    let ready = c.second == SecondTile::Ready;
    let border = if ready {
        hud_look::YELLOW
    } else {
        SECOND_BORDER
    };
    list.rect((x, y, size, size), 1002, 0., border);
    list.rect((x + 2., y + 2., size - 4., size - 4.), 1002, 0., WELL);
    if ready {
        if let Some(offset) = c.sweep {
            sweep(list, (x, y), size, offset);
        }
        // The islands' cut corners.
        for (dx, dy) in [
            (0., 0.),
            (size - 2., 0.),
            (0., size - 2.),
            (size - 2., size - 2.),
        ] {
            list.rect((x + dx, y + dy, 2., 2.), 1006, 0., hud_look::panel());
        }
    }
    if !marks {
        return;
    }
    match c.second {
        SecondTile::Next => {
            list.rect((x + 20., y - 4., 14., 10.), 1006, 0., hud_look::INK);
            list.sprite(pixel::NEXT_ORDER, (x + 22., y - 2.), 1007, true);
        }
        SecondTile::Paused => {
            list.rect((x + 22., y + 22., 10., 10.), 1006, 0., hud_look::INK);
            list.sprite(pixel::WAIT, (x + 24., y + 24.), 1007, true);
        }
        _ => {}
    }
}
/// The light sweep: a 45 degree band on the 2 px grid (each row 2 px
/// further right going down), a white 4 px core between pale yellow 2 px
/// edges, clipped to the tile.
pub(super) fn sweep(list: &mut DrawList, (x, y): (f32, f32), size: f32, offset: f32) {
    for j in 0..(size / 2.) as usize {
        let x0 = offset + 8. + 2. * j as f32;
        for (dx, w, color) in [
            (0., 2., 0xfff6a6ff),
            (2., 4., 0xffffffff),
            (6., 2., 0xfff6a6ff),
        ] {
            let (a, b) = ((x0 + dx).max(0.), (x0 + dx + w).min(size));
            if a < b {
                list.rect((x + a, y + 2. * j as f32, b - a, 2.), 1005, 0., color);
            }
        }
    }
}
/// The left edge of a row `width` px wide, centred in the column.
pub(super) fn centred(columns: usize, width: f32) -> f32 {
    column_at(columns).0 + ((74. - width) / 2.).round()
}
/// The purchase column: the target tile and its marks, and the gold; the
/// side panel and the turret out of the island.
pub(super) fn column(list: &mut DrawList, o: (f32, f32), v: &HudView) {
    let c = &v.column;
    let (_, cy) = column_at(v.columns);
    if c.shown && !c.pieces.is_empty() {
        let (tx, ty) = next_tile(v.columns);
        let tile = (o.0 + tx, o.1 + ty);
        route(list, tile, c);
        if c.bypass {
            list.rect(
                (tile.0 + 2., tile.1 + 34., 16., 12.),
                1006,
                0.,
                hud_look::INK,
            );
            list.sprite(pixel::BYPASS, (tile.0 + 3., tile.1 + 35.), 1007, true);
        }
        if c.blocked {
            list.sprite(
                pixel::PROGRESS_LOCK,
                (tile.0 + 15., tile.1 + 14.),
                1006,
                true,
            );
        }
    }
    if v.gold.shown {
        let set = gold_set(&v.gold.text);
        let w = pixel_font::width(&v.gold.text, set);
        let (x, y) = (centred(v.columns, 20. + 3. + w), cy + 58.);
        let coin = (o.0 + x, o.1 + y + 1. - c.hop);
        list.sprite(pixel::COIN_TOKEN, coin, 1004, true);
        if let Some(step) = c.glint {
            // A 2 px spark along the rim's light side.
            let (dx, dy) = [(4., 4.), (6., 2.), (8., 2.)][usize::from(step.min(2))];
            list.rect((coin.0 + dx, coin.1 + dy, 2., 2.), 1005, 0., 0xffffffff);
        }
        list.text(
            &v.gold.text,
            at(o, (x + 23., y, w + 4., 22.)),
            1005,
            pixel(set, Align::Start),
            v.gold.color,
        );
    }
    if !v.combat {
        return;
    }
    if c.turret.open > 0. {
        turret(list, o, v.columns, &c.turret);
    }
    if c.panel.open > 0. {
        panel(list, o, v.columns, c);
    }
}
/// The side panel (v2): out of the island's right edge at its top, its top
/// edge continuing the island's; the island's edge runs round it (2 px
/// paper, 4 px stepped corners, 2 px hard shadow right) with no line where
/// they meet. It grows out (`open`, cut on the 2 px grid); its contents
/// fade in once it is out (`alpha`). The pin is stuck in its corner.
pub(super) fn panel(list: &mut DrawList, o: (f32, f32), columns: usize, c: &ColumnView) {
    let p = &c.panel;
    let (l, t) = panel_at(columns);
    let (w, h) = PANEL;
    let (r, b) = (l + w, t + h);
    // Growing out: everything right of `cut` is still inside the island.
    let cut = l + 2. * ((w + 6.) * p.open.clamp(0., 1.) / 2.).round();
    let mut part = |rx: f32, ry: f32, rw: f32, rh: f32, z: i32, color: u32| {
        let x1 = (rx + rw).min(cut);
        if x1 > rx && rh > 0. {
            list.rect(at(o, (rx, ry, x1 - rx, rh)), z, 0., color);
        }
    };
    let (paper, fill) = (hud_look::PAPER, hud_look::panel());
    part(l - 4., t, w + 4., h, 1000, fill);
    // The island's stepped top right corner becomes a straight edge (the
    // turret, when up, meets the panel there with its own wall).
    if c.turret.open <= 0. {
        part(l - 6., t, 6., 6., 1000, fill);
        part(l - 6., t - 2., 8., 2., 1000, paper);
    }
    part(l, t - 2., w - 4., 2., 1000, paper);
    part(r - 4., t - 2., 2., 6., 1000, paper);
    part(r - 4., t + 2., 6., 2., 1000, paper);
    part(r, t + 2., 2., h - 4., 1000, paper);
    part(r - 4., b - 2., 6., 2., 1000, paper);
    part(r - 4., b - 2., 2., 4., 1000, paper);
    part(l, b, w - 4., 2., 1000, paper);
    part(r + 2., t + 6., 2., h - 2., 999, 0x00000073);
    if p.open < 1. || p.alpha <= 0. {
        return;
    }
    // The pixel marks show once the contents are in (sprites cannot fade).
    let marks = p.alpha >= 1.;
    if c.second != SecondTile::None {
        let (x, y) = panel_tile(columns);
        second(list, (o.0 + x, o.1 + y), c, marks);
    }
    if c.need.shown && !c.blocked {
        let tw = pixel_font::width(&c.need.text, Set::S);
        let x = l + ((w - (12. + 3. + tw)) / 2.).round();
        let y = t + 49.;
        if marks {
            list.sprite(pixel::COIN_NEED, (o.0 + x, o.1 + y), 1004, true);
        }
        let a = (c.need.color & !255) | ((c.need.color & 255) as f32 * p.alpha).round() as u32;
        list.text(
            &c.need.text,
            at(o, (x + 15., y - 1., tw + 4., 14.)),
            1005,
            pixel(Set::S, Align::Start),
            a,
        );
    }
    if marks {
        let (px, py, _, _) = pin_rect(columns);
        let pin = if p.pinned {
            pixel::PIN_SET
        } else {
            pixel::PIN_LOOSE
        };
        list.sprite(pin, (o.0 + px, o.1 + py), 1008, true);
    }
}
/// The turret's left wall (over the inventory) and its height above the
/// island's top edge.
pub const TURRET_LEFT: f32 = 997.;
pub(super) const TURRET_H: f32 = 36.;
/// The turret's first order tile (x; the next ones 28 px apart) and the
/// next step's tile (x).
pub const TURRET_TILE: f32 = 1017.;
pub const TURRET_STEP: f32 = 1115.;
/// The island's top edge (2 px above its fill) and the turret's top.
pub fn turret_top() -> (f32, f32) {
    let edge = ISLAND.1 - 2.;
    (edge, edge - TURRET_H)
}
/// The turret's tiles' top (their icons are tree nodes 2 px inside).
pub fn turret_tile_y() -> f32 {
    turret_top().1 + 7.
}
/// A low row out of the island's top over the inventory, continuing the
/// island's edge (2 px paper, 4 px stepped corners, 2 px hard shadow right).
/// It rises out of the island (`open`, cut on the 2 px grid); its contents
/// fade in once it is up (`alpha`). The order and step icons are tree nodes.
pub(super) fn turret(list: &mut DrawList, o: (f32, f32), columns: usize, t: &TurretView) {
    let (x0, _, w, _) = island(columns);
    let (l, r) = (TURRET_LEFT, x0 + w);
    let (edge, top) = turret_top();
    // Rising: everything above `cut` is still inside the island.
    let height = edge + 8. - top;
    let cut = top + 2. * (height * (1. - t.open.clamp(0., 1.)) / 2.).round();
    let mut part = |rx: f32, ry: f32, rw: f32, rh: f32, z: i32, color: u32| {
        let y0 = ry.max(cut);
        if y0 < ry + rh && rw > 0. {
            list.rect(at(o, (rx, y0, rw, ry + rh - y0)), z, 0., color);
        }
    };
    let (paper, fill) = (hud_look::PAPER, hud_look::panel());
    part(l + 2., top + 2., r - l - 2., edge - top + 6., 1000, fill);
    part(r - 6., edge, 6., 6., 1000, fill);
    part(l + 4., top, r - l - 6., 2., 1000, paper);
    part(l + 4., top, 2., 6., 1000, paper);
    part(l, top + 4., 6., 2., 1000, paper);
    part(l, top + 4., 2., edge - top - 2., 1000, paper);
    part(r - 4., top, 2., 6., 1000, paper);
    part(r - 4., top + 4., 6., 2., 1000, paper);
    part(r, top + 4., 2., edge - top + 2., 1000, paper);
    part(r + 2., top + 6., 2., edge - top, 999, 0x00000073);
    if t.open < 1. || t.alpha <= 0. {
        return;
    }
    let a = |c: u32| (c & !255) | ((c & 255) as f32 * t.alpha.clamp(0., 1.)).round() as u32;
    let y = turret_tile_y();
    // The pixel marks show once the contents are in (sprites cannot fade).
    let marks = t.alpha >= 1.;
    if marks && (t.tiles > 0 || t.more.shown) {
        list.sprite(
            pixel::NEXT_ORDER,
            (o.0 + l + 6., o.1 + top + 16.),
            1003,
            true,
        );
    }
    for i in 0..t.tiles {
        let x = TURRET_TILE + 28. * i as f32;
        list.rect(at(o, (x, y, 24., 24.)), 1001, 0., a(SECOND_BORDER));
        list.rect(at(o, (x + 2., y + 2., 20., 20.)), 1002, 0., a(WELL));
    }
    if t.more.shown {
        let x = TURRET_TILE + 28. * t.tiles as f32;
        list.rect(at(o, (x, y, 24., 24.)), 1001, 0., a(TURRET_DARK));
        list.text(
            &t.more.text,
            at(o, (x, y, 24., 24.)),
            1004,
            pixel(Set::S, Align::Center),
            a(t.more.color),
        );
    }
    if t.step {
        list.rect(
            at(o, (TURRET_STEP - 10., top + 9., 2., 20.)),
            1001,
            0.,
            a(TURRET_DARK),
        );
        list.rect(
            at(o, (TURRET_STEP, y, 24., 24.)),
            1001,
            0.,
            a(SECOND_BORDER),
        );
        list.rect(
            at(o, (TURRET_STEP + 2., y + 2., 20., 20.)),
            1002,
            0.,
            a(WELL),
        );
        if t.need.shown {
            if marks {
                // 3 px before the number, as in the side panel.
                list.sprite(
                    pixel::COIN_NEED,
                    (o.0 + TURRET_STEP + 28., o.1 + top + 13.),
                    1003,
                    true,
                );
            }
            list.text(
                &t.need.text,
                at(
                    o,
                    (TURRET_STEP + 43., top + 12., r - TURRET_STEP - 45., 14.),
                ),
                1004,
                pixel(Set::S, Align::Start),
                a(t.need.color),
            );
        }
    }
}
/// The health row: the level block, then health in two tones over the
/// lost part, a tick each 100 (thicker each 1,000), and the numbers.
pub(super) fn health_row(list: &mut DrawList, o: (f32, f32), v: &HudView) {
    let (x, w) = health_bar(v.columns);
    let y = HEALTH_Y;
    if !v.health.0 {
        return;
    }
    list.rect(
        at(o, (LEVEL_X - 2., y - 2., 28., 28.)),
        1001,
        0.,
        hud_look::INK,
    );
    list.rect(at(o, (LEVEL_X, y, 24., 24.)), 1002, 0., hud_look::LEVEL);
    label(
        list,
        &v.level,
        at(o, (LEVEL_X, y, 24., 24.)),
        1005,
        pixel(Set::M, Align::Center),
    );
    let (_, (trail, trail_color), (fill, _)) = v.health;
    list.rect(
        at(o, (x - 2., y - 2., w + 4., 28.)),
        1001,
        0.,
        hud_look::INK,
    );
    // With the experience strip: health 18 px, a 2 px gap, the strip 4 px.
    let hh = if v.exp.is_some() { 18. } else { 24. };
    list.rect(at(o, (x, y, w, hh)), 1002, 0., hud_look::HURT);
    list.rect(at(o, (x, y, w * trail / 100., hh)), 1002, 0., trail_color);
    let (top, bottom) = if fill <= 30. {
        hud_look::HEALTH_LOW
    } else {
        hud_look::HEALTH
    };
    list.rect(at(o, (x, y, w * fill / 100., hh / 2.)), 1003, 0., top);
    list.rect(
        at(o, (x, y + hh / 2., w * fill / 100., hh / 2.)),
        1003,
        0.,
        bottom,
    );
    for (tx, thousand) in v.ticks.iter().flatten() {
        let (tx, tw, th) = if *thousand {
            (x + tx - 1., 3., hh)
        } else {
            (x + tx - 0.5, 2., (hh * 0.7).round())
        };
        list.rect(at(o, (tx, y, tw, th)), 1004, 0., 0x0b0a09bf);
    }
    if let Some(exp) = v.exp {
        list.rect(at(o, (x, y + 20., w, 4.)), 1002, 0., hud_look::EXP_TRACK);
        list.rect(
            at(o, (x, y + 20., w * exp.clamp(0., 1.), 4.)),
            1003,
            0.,
            hud_look::LEVEL,
        );
    }
    let middle = x + w / 2.;
    outlined(
        list,
        &v.hp_current,
        at(o, (x, y, w / 2. + 4., hh)),
        pixel(Set::M, Align::End),
    );
    outlined(
        list,
        &v.hp_max,
        at(o, (middle + 6., y + 1., w / 2. - 6., hh - 1.)),
        pixel(Set::S, Align::Start),
    );
    // The respawn count's skull: the state plate's (1.7.11-dev6).
    if v.hourglass {
        let at = (o.0 + middle - 30., o.1 + y);
        list.sprite(pixel::SKULL_OUTLINE, at, 1005, true);
        list.sprite(pixel::SKULL_FILL, at, 1006, true);
    }
    label(
        list,
        &v.respawn,
        at(o, (middle, y, 40., 24.)),
        1005,
        pixel(Set::B, Align::Center),
    );
}
/// The top right panel: K/D/A, then minions.
pub(super) fn top_right(list: &mut DrawList, o: (f32, f32), v: &HudView) {
    if !v.kda_icon {
        return;
    }
    let (px, py, pw, ph) = TOP_RIGHT;
    let top = (o.0, o.1 - ROOT_TOP);
    hud_look::slab(list, at(top, TOP_RIGHT), 1000);
    // The pixel icons are centred on the digits' 16 px (1.7.11-dev6).
    list.sprite(
        pixel::FIGHTS,
        (top.0 + px + 12., top.1 + py + 6.),
        1003,
        true,
    );
    let row = |x: f32, w: f32| at(top, (x, py, w, ph));
    let style = pixel(Set::B, Align::Start);
    label(list, &v.kills, row(px + 42., 26.), 1005, style);
    label(list, &v.slash[0], row(px + 68., 10.), 1005, style);
    label(list, &v.deaths, row(px + 78., 26.), 1005, style);
    label(list, &v.slash[1], row(px + 104., 10.), 1005, style);
    label(list, &v.assists, row(px + 114., 26.), 1005, style);
    if v.cs_icon {
        list.sprite(
            pixel::FARM,
            (top.0 + px + 148., top.1 + py + 7.),
            1003,
            true,
        );
    }
    label(list, &v.cs, row(px + 172., pw - 174.), 1005, style);
    if let Some(width) = v.hairline {
        list.rect(
            at(top, (px, py + ph - 3., width.min(pw), 2.)),
            1004,
            0.,
            hud_look::YELLOW,
        );
    }
}
/// The cheat tab's fill (in the root): a small panel grown out of the
/// island's right edge at the bottom, its bottom on the island's.
pub fn cheat_tab_rect(columns: usize) -> Rect {
    let (x, y, w, h) = island(columns);
    (x + w, y + h - 24., 26., 24.)
}
/// A cheat is on (1.7.11-dev6, design `design/hud/hud-icons-locked`): the
/// asterisk on the cheat tab. The island's edge runs around the tab with
/// no line where they meet: the tab is a panel of its own (`hud_look::slab`)
/// whose seam is covered by fill, with the edge's two gaps closed.
pub(super) fn cheat_tab(list: &mut DrawList, o: (f32, f32), columns: usize) {
    let (x, y, w, h) = at(o, cheat_tab_rect(columns));
    hud_look::slab(list, (x, y, w, h), 998);
    // The seam: the island's right edge and corner, the tab's left edge and
    // corners, all under fill.
    list.rect((x - 4., y, 8., h), 1000, 0., hud_look::panel());
    // The edge's gaps the cut corners leave: the bottom line, the top joint.
    list.rect((x - 4., y + h, 8., 2.), 999, 0., hud_look::PAPER);
    list.rect((x, y - 2., 4., 2.), 999, 0., hud_look::PAPER);
    list.sprite(pixel::CHEAT, (x + 4., y + 6.), 1003, true);
}
