//! The shop window's template (moved from shop_ui.rs in 1.7.8-dev3): its
//! nodes and their places in the window, and the small builders the
//! band and My builds templates use too.
use super::*;

pub(super) fn json(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}
#[allow(clippy::too_many_arguments)]
pub(super) fn label(
    name: &str,
    (x, y, w, h): (i32, i32, i32, i32),
    size: i32,
    text: &str,
    bold: bool,
    color: &str,
    align: &str,
    z: i32,
) -> String {
    let style = if bold { "bold_label" } else { "label" };
    format!("#{name}:label {{ @\"asset/base/style/main#{style}\"; x: {x}px; y: {y}px; width: {w}px; height: {h}px; size: {size}; text: {}; color: #{color}; align_x: {align}; align_y: Center; ignore_event: true; z: {z}; }}\n", json(text))
}
pub(super) fn glyph(
    name: &str,
    glyph: &str,
    (x, y, s): (i32, i32, i32),
    color: &str,
    z: i32,
) -> String {
    format!("#{name}:image {{ x: {x}px; y: {y}px; width: {s}px; height: {s}px; source: \"asset/lt_direct_control/ui/{glyph}\"; color: #{color}; ignore_event: true; z: {z}; }}\n")
}
/// Item art; its source/rect_tag is set per frame from the HUD's item icon.
pub(super) fn art(name: &str, (x, y, s): (i32, i32, i32), z: i32) -> String {
    format!("#{name}:image {{ x: {x}px; y: {y}px; width: {s}px; height: {s}px; color: #ffffffff; ignore_event: true; visible: false; z: {z}; }}\n")
}
pub(super) fn rect(name: &str, (x, y, w, h): (i32, i32, i32, i32), color: &str, z: i32) -> String {
    format!("#{name}:color {{ x: {x}px; y: {y}px; width: {w}px; height: {h}px; color: #{color}; ignore_event: true; z: {z}; }}\n")
}
/// A rectangle with its four corners cut by `n` px (as hud_look::step):
/// two rectangles, `name` and `name_b`.
pub(super) fn cut_rect(
    name: &str,
    (x, y, w, h): (i32, i32, i32, i32),
    n: i32,
    color: &str,
    z: i32,
) -> String {
    rect(name, (x + n, y, w - 2 * n, h), color, z)
        + &rect(&format!("{name}_b"), (x, y + n, w, h - 2 * n), color, z)
}
/// A tab's left edge (`i` = 3 gives the list's right edge).
pub(super) fn tab_x(i: usize) -> i32 {
    if i >= 3 {
        LIST_W
    } else {
        i as i32 * TAB_W
    }
}
pub(super) fn button(
    name: &str,
    (x, y, w, h): (i32, i32, i32, i32),
    text: &str,
    size: i32,
    z: i32,
    children: &str,
) -> String {
    format!("#{name}:color_icon_button {{ x: {x}px; y: {y}px; width: {w}px; height: {h}px; z: {z}; btn: {{ color: #00000000; back_color: #00000000; stroke: 0; rounding: Uniform {{ rounding: 2; }} }} text: {{ @\"asset/base/style/main#label\"; align_x: Center; align_y: Center; text: {}; size: {size}; color: #1c1a18ff; }} {children}}}\n", json(text))
}

/// Same two contact-shadow layers as the settings buttons, with a crisp
/// stroke supplied by the button itself. Selection uses fill, never a glyph.
pub(super) fn recipe_choice_button(name: &str, bounds: (i32, i32, i32, i32), text: &str) -> String {
    let (_, _, w, h) = bounds;
    let mut c = rect("shadow_outer", (-2, 2, w + 4, h + 3), "00000024", 1521);
    c.push_str(&rect(
        "shadow_contact",
        (-1, 3, w + 2, h + 1),
        "00000050",
        1522,
    ));
    button(name, bounds, text, 16, 1523, &c)
}

pub(super) fn template() -> String {
    let (w, h) = (WINDOW.2 as i32, WINDOW.3 as i32);
    // The window's panel, as the HUD's (hud_look::slab): a hard shadow, a
    // light edge 2 px outside, then the fill, all with cut corners.
    let mut s = format!("lt_shop:color {{ x: {}px; y: {}px; width: {w}px; height: {h}px; z: 1500; color: #00000000; ignore_event: false; visible: false;\n", WINDOW.0, WINDOW.1);
    s.push_str(&cut_rect("shadow", (4, 4, w, h), 4, "0b0a098c", 1497));
    s.push_str(&cut_rect(
        "edge",
        (-2, -2, w + 4, h + 4),
        5,
        "eeececff",
        1498,
    ));
    s.push_str(&cut_rect(
        "fill",
        (0, 0, w, h),
        4,
        &crate::ui_theme::hex(0xff),
        1499,
    ));
    // Grid layer (z 1505-1509) sits under the masks and panels (z 1520+).
    for i in 0..HEADS {
        s.push_str(&format!("#head{i}:color {{ x: {GRID_X}px; y: 0px; width: {GRID_W}px; height: 30px; color: #00000000; ignore_event: true; visible: false; z: 1505;\n{}{}}}\n",
            label("text", (0, 0, 300, 24), 13, "", false, "989694ff", "Left", 1506),
            rect("line", (170, 12, GRID_W - 170, 1), "~4b4a49ff", 1506)));
    }
    for i in 0..TILES {
        let mut c = rect("frame", (7, 3, 50, 50), "~4b4a49ff", 1506);
        c.push_str(&rect("fill", (8, 4, 48, 48), "161513ff", 1506));
        c.push_str(&art("icon", (8, 4, 48), 1507));
        c.push_str(&label(
            "price",
            (0, 56, TILE_W, 20),
            14,
            "",
            false,
            "eeececff",
            "Center",
            1507,
        ));
        c.push_str(&rect("badge", (46, 0, 18, 18), "eeececff", 1508));
        c.push_str(&label(
            "badge_text",
            (46, 0, 18, 18),
            12,
            "",
            true,
            "393939ff",
            "Center",
            1509,
        ));
        c.push_str(&glyph(
            "badge_check",
            "ef_check",
            (48, 2, 14),
            "393939ff",
            1509,
        ));
        s.push_str(&button(
            &format!("tile{i}"),
            (GRID_X, 0, TILE_W, TILE_H as i32),
            "",
            12,
            1505,
            &c,
        ));
    }
    // Recommended list.
    for i in 0..RECS {
        let mut c = rect("plate", (0, 0, GRID_W, REC_H), "~292726ff", 1505);
        c.push_str(&art("icon", (10, 6, 48), 1506));
        c.push_str(&label(
            "name",
            (70, 5, 300, 26),
            17,
            "",
            false,
            "eeececff",
            "Left",
            1506,
        ));
        c.push_str(&label(
            "sub",
            (70, 31, 300, 22),
            14,
            "",
            false,
            "989694ff",
            "Left",
            1506,
        ));
        c.push_str(&label(
            "state",
            (300, 0, GRID_W - 312, REC_H),
            15,
            "",
            false,
            "fdee00ff",
            "Right",
            1506,
        ));
        s.push_str(&button(
            &format!("rec{i}"),
            (GRID_X, REC_Y + i as i32 * REC_STEP, GRID_W, REC_H),
            "",
            12,
            1505,
            &c,
        ));
    }
    s.push_str(&label(
        "rec_head",
        (GRID_X, VIEW_TOP as i32, GRID_W - 210, 26),
        13,
        tr("YOUR CHAMPION'S BUILD (FROM THE GAME)"),
        false,
        "989694ff",
        "Left",
        1505,
    ));
    s.push_str(&button(
        "queue_build",
        (GRID_X + GRID_W - 200, VIEW_TOP as i32, 200, 26),
        tr("Queue whole build"),
        14,
        1505,
        "",
    ));
    // A two-line paragraph under the list.
    s.push_str(&format!("#rec_note:label {{ @\"asset/base/style/main#label\"; x: {GRID_X}px; y: 0px; width: {GRID_W}px; height: 40px; size: 14; text: \"\"; color: #989694ff; align_x: Left; align_y: Top; ignore_event: true; z: 1505; }}
"));
    // Masks clip partly visible grid rows.
    s.push_str(&rect(
        "mask_top",
        (RAIL_W + 1, 0, LIST_W - RAIL_W - 1, VIEW_TOP as i32),
        &crate::ui_theme::hex(0xff),
        1520,
    ));
    s.push_str(&rect(
        "mask_bottom",
        (
            RAIL_W + 1,
            VIEW_BOTTOM as i32,
            LIST_W - RAIL_W - 1,
            band::BAND_Y - VIEW_BOTTOM as i32,
        ),
        &crate::ui_theme::hex(0xff),
        1520,
    ));
    let view_h = (VIEW_BOTTOM - VIEW_TOP) as i32;
    s.push_str(&rect(
        "scroll_track",
        (LIST_W - 8, VIEW_TOP as i32, 4, view_h),
        "~3a3837ff",
        1521,
    ));
    s.push_str(&rect(
        "scroll_thumb",
        (LIST_W - 8, VIEW_TOP as i32, 4, 120),
        "989694ff",
        1522,
    ));
    s.push_str(&rect(
        "grid_view",
        (GRID_X, VIEW_TOP as i32, LIST_W - GRID_X, view_h),
        "00000000",
        1501,
    ));
    // Header: the stamp, the shop's state, the two options as icon
    // buttons (named on hover), gold and close.
    // Strips are the background + 6 (design: #22201e on #1c1a18).
    // Cut at the window's top corners only.
    let strip = crate::ui_theme::shade(6, 0xff);
    s.push_str(&rect("top", (4, 0, w - 8, TOP_H), &strip, 1521));
    s.push_str(&rect("top_b", (0, 4, w, TOP_H - 4), &strip, 1521));
    s.push_str(&rect("top_rule", (0, TOP_H, w, 1), "~4b4a49ff", 1522));
    // Full-colour user artwork; the asset wrapper supplies the 7.5° CCW tilt.
    s.push_str("#title:image { x: 8px; y: 0px; width: 52px; height: 52px; source: \"asset/lt_direct_control/ui/nerdge_stamp\"; color: #ffffffff; ignore_event: true; z: 1523; }");
    s.push_str(&rect("pill", (64, 10, 380, 32), "~121110ff", 1523));
    s.push_str(&glyph(
        "pill_icon",
        "ef_recall",
        (74, 17, 18),
        "7fd36bff",
        1524,
    ));
    s.push_str(&label(
        "pill_text",
        (100, 10, PILL_TEXT_W as i32, 32),
        15,
        "",
        false,
        "7fd36bff",
        "Left",
        1524,
    ));
    // Pause while open and Vanilla order (finish one item before the
    // next, the game's own rule): saved like settings; yellow when on.
    for (name, icon, x) in [("pause", "ef_pause", 454), ("vanilla", "ef_sort", 496)] {
        s.push_str(&button(
            name,
            (x, 9, 34, 34),
            "",
            12,
            1523,
            &glyph("icon", icon, (8, 8, 18), "6f6d6bff", 1524),
        ));
    }
    s.push_str(&glyph(
        "gold_icon",
        "ef_coin",
        (790, 14, 24),
        "fdee00ff",
        1523,
    ));
    s.push_str(&label(
        "gold",
        (820, 6, 170, 40),
        24,
        "",
        false,
        "fdee00ff",
        "Left",
        1523,
    ));
    s.push_str(&button(
        "close",
        (w - 44, 8, 36, 36),
        "",
        12,
        1523,
        &glyph("icon", "ef_x", (8, 8, 20), "cbc9c7ff", 1524),
    ));
    // Tabs across the list's top: the open one is a lighter block with a
    // yellow bar along its bottom; the others sit on a darker strip.
    s.push_str(&rect(
        "tabs_back",
        (0, TABS_Y, LIST_W, TABS_H),
        &crate::ui_theme::shade(-10, 0xff),
        1521,
    ));
    s.push_str(&rect(
        "tab_fill",
        (TAB_W, TABS_Y, TAB_W, TABS_H),
        &crate::ui_theme::shade(30, 0xff),
        1522,
    ));
    s.push_str(&rect(
        "tab_indicator",
        (TAB_W, TABS_Y + TABS_H - 4, TAB_W, 4),
        "fdee00ff",
        1523,
    ));
    s.push_str(&rect(
        "tabs_rule",
        (0, TABS_Y + TABS_H, LIST_W, 1),
        "~4b4a49ff",
        1522,
    ));
    for (i, (name, text, icon)) in [
        ("tab_rec", tr("Recommended"), "ef_star"),
        ("tab_all", tr("All items"), "ef_grid"),
        ("tab_builds", tr("My builds"), "ef_bookmark"),
    ]
    .iter()
    .enumerate()
    {
        let mut c = glyph("icon", icon, (16, 13, 18), "6f6c68ff", 1524);
        c.push_str(&label(
            "label",
            (42, 0, TAB_W - 50, TABS_H),
            16,
            text,
            false,
            "6f6c68ff",
            "Left",
            1524,
        ));
        s.push_str(&button(
            name,
            (tab_x(i), TABS_Y, tab_x(i + 1) - tab_x(i), TABS_H),
            "",
            12,
            1523,
            &c,
        ));
    }
    // Filter column: down the left edge to the window's bottom; the build
    // plan band starts right of it.
    s.push_str(&rect(
        "rail_rule",
        (RAIL_W, TABS_Y + TABS_H, 1, h - TABS_Y - TABS_H),
        "~4b4a49ff",
        1521,
    ));
    for i in 0..FILTERS {
        s.push_str(&button(
            &format!("filter{i}"),
            (6, FILTER_Y + i as i32 * FILTER_STEP, 40, 36),
            "",
            12,
            1523,
            &glyph("all", "ef_grid", (10, 8, 20), "eeececff", 1525),
        ));
    }
    for i in 0..FILTER_GROUPS.len() {
        s.push_str(&rect(
            &format!("fsep{i}"),
            (14, 0, 24, 2),
            "~4b4a49ff",
            1523,
        ));
    }
    // Filter icons: above each filter button (not inside it).
    for i in 0..FILTERS {
        for (f, icon) in STAT_ICONS.iter().enumerate() {
            s.push_str(&icon.node(
                &format!("ficon{i}_{f}"),
                (16, FILTER_Y + i as i32 * FILTER_STEP + 8, 20),
                1526,
            ));
        }
    }
    // Detail panel.
    let panel_w = w - LIST_W - 1;
    s.push_str(&rect(
        "detail_rule",
        (LIST_W, TABS_Y, 1, band::BAND_Y - TABS_Y),
        "~4b4a49ff",
        1521,
    ));
    s.push_str(&rect(
        "detail_fill",
        (LIST_W + 1, TABS_Y, panel_w, band::BAND_Y - TABS_Y),
        &crate::ui_theme::hex(0xff),
        1521,
    ));
    // Right panel, League order: Builds into (focused item) → recipe tree
    // (root, fixed until an item is picked from the list) → Buy → detail.
    s.push_str(&label(
        "into_head",
        (SIDE_X, 66, SIDE_W, 20),
        13,
        tr("BUILDS INTO"),
        false,
        "989694ff",
        "Left",
        1523,
    ));
    s.push_str(&label(
        "into_none",
        (SIDE_X, 90, SIDE_W, 40),
        14,
        tr("Final item"),
        false,
        "6f6d6bff",
        "Left",
        1523,
    ));
    for i in 0..INTO {
        let mut c = rect("frame", (3, 1, 38, 38), "~4b4a49ff", 1524);
        c.push_str(&rect("fill", (4, 2, 36, 36), "161513ff", 1524));
        c.push_str(&art("icon", (4, 2, 36), 1525));
        c.push_str(&label(
            "price",
            (-3, 40, 50, 18),
            12,
            "",
            false,
            "cbc9c7ff",
            "Center",
            1525,
        ));
        c.push_str(&glyph("check", "ef_check", (10, 8, 24), "eeececff", 1526));
        s.push_str(&button(
            &format!("into{i}"),
            (SIDE_X + i as i32 * INTO_STEP, 88, 44, 58),
            "",
            12,
            1523,
            &c,
        ));
    }
    s.push_str(&rect(
        "into_rule",
        (LIST_W + 1, 154, panel_w, 1),
        "~4b4a49ff",
        1522,
    ));
    s.push_str(&label(
        "recipe_head",
        (SIDE_X, 164, 220, 20),
        12,
        tr("RECIPE"),
        false,
        "989694ff",
        "Left",
        1523,
    ));
    s.push_str(&recipe_choice_button(
        "recipe_auto",
        (SIDE_X, RECIPE_Y as i32, 224, 40),
        tr("Automatic (cheapest)"),
    ));
    let right = SIDE_X + SIDE_W;
    s.push_str(&label(
        "recipe_pages",
        (right - 128, 164, 72, 20),
        12,
        "",
        false,
        "989694ff",
        "Center",
        1523,
    ));
    s.push_str(&button(
        "recipe_prev",
        (right - 52, 164, 24, 20),
        "<",
        14,
        1523,
        "",
    ));
    s.push_str(&button(
        "recipe_next",
        (right - 24, 164, 24, 20),
        ">",
        14,
        1523,
        "",
    ));
    for row in 0..RECIPE_ROWS {
        s.push_str(&label(
            &format!("recipe_path{row}"),
            (
                SIDE_X,
                RECIPE_Y as i32 + row as i32 * RECIPE_ROW_H as i32,
                SIDE_W,
                18,
            ),
            12,
            "",
            false,
            "989694ff",
            "Left",
            1523,
        ));
        // Use this path: a tick button (named on hover), after the row's
        // tiles; yellow when it is the chosen path.
        let mut c = rect("shadow_outer", (-2, 2, 52, 43), "00000024", 1521);
        c.push_str(&rect("shadow_contact", (-1, 3, 50, 41), "00000050", 1522));
        c.push_str(&glyph("check", "ef_check", (14, 10, 20), "eeececff", 1524));
        s.push_str(&button(
            &format!("recipe_use{row}"),
            (
                USE_X,
                (RECIPE_Y + RECIPE_MODE_H + 28.) as i32 + row as i32 * RECIPE_ROW_H as i32,
                48,
                40,
            ),
            "",
            12,
            1523,
            &c,
        ));
    }
    s.push_str(&label(
        "recipe_steps",
        (STEPS_X, RECIPE_Y as i32, STEPS_W, 18),
        12,
        "",
        false,
        "989694ff",
        "Right",
        1523,
    ));
    s.push_str(&button(
        "recipe_left",
        (right - 52, RECIPE_Y as i32, 24, 18),
        "<",
        14,
        1523,
        "",
    ));
    s.push_str(&button(
        "recipe_right",
        (right - 24, RECIPE_Y as i32, 24, 18),
        ">",
        14,
        1523,
        "",
    ));
    for i in 0..RECIPE {
        let col = i % RECIPE_COLS;
        let y = RECIPE_Y as i32 + 20 + (i / RECIPE_COLS) as i32 * RECIPE_ROW_H as i32;
        let mut c = rect("frame", (3, 1, 38, 38), "~4b4a49ff", 1524);
        c.push_str(&rect("fill", (4, 2, 36, 36), "161513ff", 1524));
        c.push_str(&art("icon", (4, 2, 36), 1525));
        c.push_str(&label(
            "price",
            (-6, 40, 56, 18),
            12,
            "",
            false,
            "cbc9c7ff",
            "Center",
            1525,
        ));
        // Owned parts: dimmed icon with a tick over it.
        c.push_str(&glyph("check", "ef_check", (10, 8, 24), "eeececff", 1526));
        s.push_str(&button(
            &format!("recipe{i}"),
            (SIDE_X + col as i32 * RECIPE_STEP, y, 44, 58),
            "",
            12,
            1523,
            &c,
        ));
        if col + 1 < RECIPE_COLS {
            s.push_str(&rect(
                &format!("recipe_link{i}"),
                (
                    SIDE_X + 44 + col as i32 * RECIPE_STEP,
                    y + 20,
                    RECIPE_STEP - 44,
                    2,
                ),
                "~4b4a49ff",
                1523,
            ));
        }
    }
    // Buy: outlined, its colour set per frame.
    s.push_str(&button(
        "buy",
        (SIDE_X, BUY_Y as i32, SIDE_W, BUY_H),
        "",
        18,
        1523,
        "",
    ));
    s.push_str(&label(
        "buy_hint",
        (SIDE_X, BUY_Y as i32 + BUY_H + 4, SIDE_W, 20),
        13,
        "",
        false,
        "989694ff",
        "Center",
        1523,
    ));
    s.push_str(&rect(
        "d_rule",
        (LIST_W + 1, DETAIL_Y as i32 - 12, panel_w, 1),
        "~4b4a49ff",
        1522,
    ));
    s.push_str(&rect(
        "d_frame",
        (SIDE_X - 1, DETAIL_Y as i32, 66, 66),
        "~4b4a49ff",
        1522,
    ));
    s.push_str(&art("d_icon", (SIDE_X, DETAIL_Y as i32 + 1, 64), 1523));
    s.push_str(&label(
        "d_name",
        (SIDE_X + 80, DETAIL_Y as i32 - 2, SIDE_W - 80, 32),
        22,
        "",
        false,
        "eeececff",
        "Left",
        1523,
    ));
    s.push_str(&label(
        "d_cost",
        (SIDE_X + 80, DETAIL_Y as i32 + 30, SIDE_W - 80, 24),
        15,
        "",
        false,
        "cbc9c7ff",
        "Left",
        1523,
    ));
    // The stat tags under the picture, the panel's full width, with room
    // for a second line (three stats and the level wrap in some languages).
    s.push_str(&format!("#d_tags:label {{ @\"asset/base/style/main#label\"; x: {SIDE_X}px; y: {}px; width: {SIDE_W}px; height: 36px; size: 12; text: \"\"; color: #989694ff; align_x: Left; align_y: Top; ignore_event: true; z: 1523; }}\n", DETAIL_Y as i32 + TAGS_DY as i32));
    s.push_str(&rect(
        "d_view",
        (SIDE_X, BODY_Y as i32, BODY_W as i32, 300),
        "00000000",
        1521,
    ));
    s.push_str(&format!("#d_body:label {{ @\"asset/base/style/main#label\"; x: {SIDE_X}px; y: {}px; width: {BODY_TEXT_W}px; height: 300px; size: {}; text: \"\"; color: #d6d6d6ff; align_x: Left; align_y: Top; line_height: {}; ignore_event: true; z: 1523; }}\n", BODY_Y as i32, BODY_SIZE as i32, LINE_H as i32));
    s.push_str(&rect(
        "d_scroll_track",
        (right - 4, BODY_Y as i32, 4, 300),
        "~3a3837ff",
        1523,
    ));
    s.push_str(&rect(
        "d_scroll_thumb",
        (right - 4, BODY_Y as i32, 4, 40),
        "989694ff",
        1524,
    ));
    // Hover tooltip, following the cursor while it stays over the item.
    let mut tip = rect("art_frame", (15, 15, 50, 50), "~4b4a49ff", 1551);
    tip.push_str(&art("art", (16, 16, 48), 1552));
    tip.push_str(&label(
        "title",
        (76, 12, 330, 30),
        22,
        "",
        true,
        "ffffffff",
        "Left",
        1552,
    ));
    tip.push_str(&label(
        "price",
        (76, 42, 330, 22),
        15,
        "",
        true,
        "fdee00ff",
        "Left",
        1552,
    ));
    tip.push_str(&rect("rule", (16, 76, 388, 1), "ffffff3b", 1551));
    tip.push_str(&format!("#body:label {{ @\"asset/base/style/main#label\"; x: 16px; y: 86px; width: 388px; height: 100px; size: {}; text: \"\"; color: #d6d6d6ff; align_x: Left; align_y: Top; line_height: {}; ignore_event: true; z: 1552; }}\n", BODY_SIZE as i32, LINE_H as i32));
    s.push_str(&format!("#tip:color {{ x: 0px; y: 0px; width: {TIP_W}px; height: 160px; color: #~1e1e1dd9; rounding: Uniform {{ rounding: 8; }} ignore_event: true; visible: false; z: 1550;\n{tip}}}\n"));
    // Bottom bar.
    s.push_str(&band::template());
    s.push_str(&my_builds::template());
    // Message plate under the Buy button: solid, with a tone marker bar.
    let mut toast = rect("bar", (0, 0, 4, 34), "fdee00ff", 1531);
    toast.push_str(&label(
        "text",
        (16, 0, TOAST_W - 26, 34),
        15,
        "",
        false,
        "ffffffff",
        "Left",
        1531,
    ));
    s.push_str(&format!("#toast:color {{ x: {TOAST_X}px; y: {}px; width: {TOAST_W}px; height: 34px; color: #~1e1e1df2; rounding: Uniform {{ rounding: 4; }} ignore_event: true; visible: false; z: 1530;\n{toast}}}\n", BUY_Y as i32 + 54));
    s.push_str(&button(
        "toast_undo",
        (TOAST_X + TOAST_W - 96, BUY_Y as i32 + 54, 96, 34),
        tr("Undo"),
        15,
        1532,
        "",
    ));
    // motion: S6 (inside the root, above everything in the window)
    s.push_str(&crate::hud_motion_pass::s6_shop_nodes(
        (WINDOW.2 as usize, WINDOW.3 as usize),
        1590,
    ));
    s.push_str("}\n");
    crate::hud_style::fonts(s)
}
