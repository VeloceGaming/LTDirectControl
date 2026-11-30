//! The stats panels' draw list (1.6.0-perf-dev3): the frames, value texts,
//! the target's face box, level badge and health bar, drawn from the unit
//! `stats_ui.rs` shows. The stat icons (frames of the game's stat sheet,
//! drawn at 18 px), the champion portrait and the unit glyph stay image
//! nodes in the tree; their templates use the same geometry from here.
use crate::draw_list::{anchored, at, Align, DrawList, Rect, TextStyle};
use crate::stats_panel::{Shown, Unit, FORMATS, STATS};

/// The own panel's root: the HUD's (1920 wide, bottom-centred) 4 px taller.
pub const OWN_ROOT: (f32, f32) = (1920., 150.);
/// The stats wing (1.7.7-dev3): left of the bottom-centre island, its
/// bottom level with the island's, between the bottom-left button panel
/// (it ends at x 494) and the island (720). Its key switches it.
pub const OWN_PANEL: Rect = (504., 48., 208., 92.);
pub const OWN_CELLS: ((f32, f32), (f32, f32)) = ((7., 5.), (67., 21.));
/// The target panel (1.7.7-dev5, design `hud-redesign-4.html`): top left,
/// clear of the other mod's button under it (y 183). A health bar like the
/// island's (the level in its purple block), then the face box beside the
/// stats grid.
pub const TARGET_AT: (f32, f32) = (10., 50.);
pub const TARGET_PANEL: Rect = (0., 0., 272., 126.);
pub const TARGET_CELLS: ((f32, f32), (f32, f32)) = ((82., 34.), (62., 21.));
/// The target's face box (panel units): a team-colour frame around the
/// portrait the game fits in 62 x 62, as before the redesign (1.7.7-dev7),
/// centred beside the four stat rows (34-118).
pub const FACE: Rect = (8., 43., 66., 66.);
const LEVEL: Rect = (8., 8., 20., 20.);
const HP_BACK: Rect = (32., 8., 232., 20.);
/// The health bar's full width.
pub const HP_WIDTH: f32 = 232.;

/// Cell `k`'s top-left corner in its panel.
pub fn cell(((x0, y0), (dx, dy)): ((f32, f32), (f32, f32)), k: usize) -> (f32, f32) {
    (x0 + (k % 3) as f32 * dx, y0 + (k / 3) as f32 * dy)
}
/// The own panel's root corner on screen.
pub fn own_origin(ingame: Option<Rect>) -> (f32, f32) {
    anchored(ingame, OWN_ROOT, (0.5, 1.), (0.5, 1.), (0., 0.))
}
pub fn target_origin(ingame: Option<Rect>) -> (f32, f32) {
    anchored(
        ingame,
        (TARGET_PANEL.2, TARGET_PANEL.3),
        (0., 0.),
        (0., 0.),
        TARGET_AT,
    )
}
fn values(
    list: &mut DrawList,
    panel: (f32, f32),
    grid: ((f32, f32), (f32, f32)),
    values: &[f64; STATS],
) {
    for (k, (value, format)) in values.iter().zip(FORMATS).enumerate() {
        let (x, y) = cell(grid, k);
        list.text_fmt(
            format_args!("{}", Shown(*value, format)),
            at(panel, (x + 23., y, grid.1 .0 - 25., 18.)),
            1004,
            TextStyle::pixel(crate::pixel_font::Set::ThinM, Align::Start),
            0xeeececff,
        );
    }
}
/// Your champion's stats wing.
pub fn own(unit: &Unit, ingame: Option<Rect>, list: &mut DrawList) {
    let panel = at(own_origin(ingame), OWN_PANEL);
    crate::hud_look::slab(list, panel, 999);
    values(list, (panel.0, panel.1), OWN_CELLS, &unit.values);
}

/// The selected unit's panel, top left.
pub fn target(unit: &Unit, ingame: Option<Rect>, list: &mut DrawList) {
    use crate::hud_look;
    let panel = at(target_origin(ingame), TARGET_PANEL);
    let corner = (panel.0, panel.1);
    hud_look::slab(list, panel, 999);
    let face = at(corner, FACE);
    let side = if unit.friendly {
        hud_look::BLUE
    } else {
        hud_look::RED
    };
    list.rect(face, 1003, 0., side);
    list.rect(
        (face.0 + 2., face.1 + 2., face.2 - 4., face.3 - 4.),
        1004,
        0.,
        hud_look::INK,
    );
    let level = at(corner, LEVEL);
    list.rect(
        (level.0 - 2., level.1 - 2., level.2 + 4., level.3 + 4.),
        1003,
        0.,
        hud_look::INK,
    );
    list.rect(level, 1004, 0., hud_look::LEVEL);
    list.text_fmt(
        format_args!("{}", unit.level),
        level,
        1007,
        TextStyle::pixel(crate::pixel_font::Set::Badge, Align::Center),
        0xffffffff,
    );
    let back = at(corner, HP_BACK);
    list.rect(
        (back.0 - 2., back.1 - 2., back.2 + 4., back.3 + 4.),
        1003,
        0.,
        hud_look::INK,
    );
    list.rect(back, 1003, 0., hud_look::HURT);
    let (hp, max) = unit.hp;
    let ratio = if max > 0 { hp as f32 / max as f32 } else { 0. };
    let fill = (HP_WIDTH * ratio.clamp(0., 1.)).round();
    // Allies green, enemies their team red; an ally at 30 % or less turns
    // the island's low-health red.
    let (top, bottom) = if !unit.friendly {
        (hud_look::RED, 0xb83f4cff)
    } else if ratio <= 0.3 {
        hud_look::HEALTH_LOW
    } else {
        hud_look::HEALTH
    };
    list.rect((back.0, back.1, fill, back.3 / 2.), 1004, 0., top);
    list.rect(
        (back.0, back.1 + back.3 / 2., fill, back.3 / 2.),
        1004,
        0.,
        bottom,
    );
    if max > 0 {
        let step = max.div_ceil(32 * 100).max(1) * 100;
        let mut value = step;
        while value < max {
            let x = back.0 + (HP_WIDTH * value as f32 / max as f32).round();
            let (w, h) = if value % 1000 == 0 {
                (3., back.3)
            } else {
                (2., 13.)
            };
            list.rect((x - w / 2., back.1, w, h), 1004, 0., 0x0b0a09bf);
            value += step;
        }
    }
    let style = TextStyle::pixel(crate::pixel_font::Set::S, Align::Center);
    // "hp / max", then " (+shield)" while a shield holds.
    let shield = unit.shield;
    if shield > 0 {
        list.outlined_fmt(
            format_args!("{hp} / {max} (+{shield})"),
            back,
            1005,
            style,
            (0xffffffff, 0x000000ff),
        );
    } else {
        list.outlined_fmt(
            format_args!("{hp} / {max}"),
            back,
            1005,
            style,
            (0xffffffff, 0x000000ff),
        );
    }
    values(list, corner, TARGET_CELLS, &unit.values);
}
