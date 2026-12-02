//! The Settings window's layout template: its nodes, rows, buttons and pages,
//! as the game's UI tree reads it.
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
    format!("#{name}:label {{ @\"asset/base/style/main#{style}\"; x: {x}px; y: {y}px; width: {w}px; height: {h}px; size: {size}; text: {}; color: #{color}; align_x: {align}; align_y: Center; ignore_event: true; z: {z}; }}\n",json(text))
}
pub(super) fn image(
    name: &str,
    glyph: &str,
    (x, y, s): (i32, i32, i32),
    color: &str,
    z: i32,
) -> String {
    format!("#{name}:image {{ x: {x}px; y: {y}px; width: {s}px; height: {s}px; source: \"asset/lt_direct_control/ui/{glyph}\"; color: #{color}; ignore_event: true; z: {z}; }}\n")
}
pub(super) fn rect(name: &str, (x, y, w, h): (i32, i32, i32, i32), color: &str, z: i32) -> String {
    format!("#{name}:color {{ x: {x}px; y: {y}px; width: {w}px; height: {h}px; color: #{color}; ignore_event: true; z: {z}; }}\n")
}
/// A clickable surface; its visible styling is updated every frame.
#[allow(clippy::too_many_arguments)]
pub(super) fn button(
    name: &str,
    (x, y, w, h): (i32, i32, i32, i32),
    rounding: i32,
    text: &str,
    size: i32,
    z: i32,
    children: &str,
) -> String {
    format!("#{name}:color_icon_button {{ x: {x}px; y: {y}px; width: {w}px; height: {h}px; z: {z}; btn: {{ color: #~4b4a49ff; back_color: #00000000; stroke: 0; rounding: Uniform {{ rounding: {rounding}; }} }} text: {{ @\"asset/base/style/main#bold_label\"; align_x: Center; align_y: Center; text: {}; size: {size}; color: #eeececff; }} {children}}}\n",json(text))
}

/// Native UI has no CSS blur. Two translucent plates give raised controls the
/// lab's contact shadow while the button stroke supplies its crisp outline.
#[allow(clippy::too_many_arguments)]
pub(super) fn raised_button(
    name: &str,
    at: (i32, i32, i32, i32),
    rounding: i32,
    text: &str,
    size: i32,
    z: i32,
    children: &str,
) -> String {
    let (_, _, w, h) = at;
    let mut layers = format!(
        "#shadow_outer:color {{ x: -2px; y: 2px; width: {}px; height: {}px; color: #00000024; rounding: Uniform {{ rounding: {rounding}; }} ignore_event: true; z: {}; }}\n#shadow_contact:color {{ x: -1px; y: 3px; width: {}px; height: {}px; color: #00000050; rounding: Uniform {{ rounding: {rounding}; }} ignore_event: true; z: {}; }}\n",
        w + 4,
        h + 4,
        z - 2,
        w + 2,
        h + 1,
        z - 1,
    );
    layers.push_str(children);
    button(name, at, rounding, text, size, z, &layers)
}
pub(super) fn row_template(i: usize) -> String {
    let mut c = String::new();
    c.push_str(&rect("edge", (0, 0, CONTENT_W, 1), "~4b4a49ff", 2004));
    c.push_str(&rect("shade", (0, 83, CONTENT_W, 1), "~292726ff", 2004));
    // A compact checkbox row is itself the hit target, as in the updated preview.
    c.push_str("#check_box:color { x: 24px; y: 13px; width: 30px; height: 30px; color: #201e1dff; rounding: Uniform { rounding: 2; } ignore_event: true; visible: false; z: 2006; #fill:color { x: 2px; y: 2px; width: 26px; height: 26px; color: #eeececff; ignore_event: true; z: 2007; } #rail:color { x: 4px; y: 6px; width: 3px; height: 18px; color: #fdee00ff; ignore_event: true; visible: false; z: 2008; } #mark:image { x: 6px; y: 6px; width: 18px; height: 18px; source: \"asset/lt_direct_control/ui/ef_check\"; color: #ffffffff; ignore_event: true; visible: false; z: 2008; } }\n");
    c.push_str(&label(
        "check_label",
        (72, 3, 282, 50),
        21,
        "",
        true,
        "ffffffff",
        "Left",
        2007,
    ));
    c.push_str(&label(
        "check_hint",
        (354, 4, 660, 48),
        14,
        "",
        false,
        "989694ff",
        "Left",
        2007,
    ));
    c.push_str(&button(
        "check_hit",
        (0, 0, CONTENT_W, 56),
        2,
        "",
        1,
        2009,
        "",
    ));
    c.push_str(&label(
        "label",
        (24, 13, 600, 30),
        21,
        "",
        true,
        "ffffffff",
        "Left",
        2005,
    ));
    c.push_str(&label(
        "hint",
        (24, 45, 590, 22),
        14,
        "",
        false,
        "989694ff",
        "Left",
        2005,
    ));
    // Segmented control: one track, one sliding indicator, two labels.
    c.push_str(&format!("#track:color {{ x: {CONTROL_X}px; y: 13px; width: 386px; height: 50px; color: #~5b5b5bff; rounding: Uniform {{ rounding: 25; }} ignore_event: true; z: 2005; #pill_shadow:color {{ x: -2px; y: -2px; width: 207px; height: 54px; color: #00000059; rounding: Uniform {{ rounding: 27; }} ignore_event: true; z: 2005; }} #ind:color {{ x: 0px; y: 0px; width: 203px; height: 50px; color: #eeececff; rounding: Uniform {{ rounding: 25; }} ignore_event: true; z: 2006; #upper:color {{ x: 20px; y: 0px; width: 163px; height: 1px; color: #ffffffff; ignore_event: true; z: 2007; }} #lower:color {{ x: 20px; y: 49px; width: 163px; height: 1px; color: #ffffffff; ignore_event: true; z: 2007; }} }} "));
    for j in 0..2 {
        c.push_str(&label(
            &format!("opt{j}"),
            (j * 193, 0, 193, 50),
            18,
            "",
            true,
            "b8b6b5ff",
            "Center",
            2007,
        ));
    }
    c.push_str("}\n");
    for j in 0..2 {
        c.push_str(&button(
            &format!("seg{j}"),
            (CONTROL_X + j * 193, 13, 193, 50),
            25,
            "",
            18,
            2008,
            "",
        ));
    }
    // Select field (the open menu is a separate popup group).
    let mut field = label(
        "value",
        (22, 0, 300, 50),
        18,
        "",
        false,
        "393939ff",
        "Left",
        2006,
    );
    field.push_str(&image(
        "caret",
        "ef_chevron_down",
        (344, 15, 20),
        "393939ff",
        2006,
    ));
    c.push_str(&raised_button(
        "field",
        (CONTROL_X, 13, 386, 50),
        25,
        "",
        18,
        2005,
        &field,
    ));
    // Slider: native input node with drawn track, fill and capsule thumb.
    c.push_str(&format!("#slider:slider {{ x: {CONTROL_X}px; y: 13px; width: 270px; height: 50px; z: 2006; background: Color {{ prop: {{ color: #00000000; }} }} foreground: Color {{ prop: {{ color: #00000000; }} }} view_min_ratio: 0.0; ratio: 0.0; #track:color {{ y: 22px; width: 100%; height: 6px; color: #~6d6c6aff; rounding: Uniform {{ rounding: 3; }} ignore_event: true; z: 2007; }} #fill:color {{ y: 22px; width: 50%; height: 6px; color: #eeececff; rounding: Uniform {{ rounding: 3; }} ignore_event: true; z: 2008; }} #thumb:color {{ x: 0px; y: 16px; width: 50px; height: 18px; pivot_x: 0.5; rounding: Uniform {{ rounding: 9; }} color: #eeececff; ignore_event: true; z: 2009; }} }}\n"));
    // A volume row's mute button (1.7.10), at the control column's end.
    c.push_str(&raised_button(
        "mute",
        (CONTROL_X + 342, 16, 44, 44),
        2,
        "",
        18,
        2006,
        &image("icon", "ef_volume", (11, 11, 22), "cbc9c7ff", 2007),
    ));
    c.push_str(&label(
        "number",
        (CONTROL_X + 276, 13, 110, 50),
        21,
        "",
        true,
        "eeececff",
        "Right",
        2006,
    ));
    for j in 0..2 {
        c.push_str(&raised_button(
            &format!("key{j}"),
            (664 + j * 184, 14, 172, 42),
            2,
            "",
            18,
            2005,
            "",
        ));
    }
    // Swatches (1.7.9-dev9): a row of colour squares, the chosen colour's
    // name under them.
    for j in 0..SWATCHES {
        c.push_str(&button(
            &format!("sw{j}"),
            (CONTROL_X + j as i32 * 48, 10, 40, 40),
            2,
            "",
            1,
            2006,
            "",
        ));
    }
    c.push_str(&label(
        "sw_name",
        (CONTROL_X, 54, 386, 22),
        14,
        "",
        false,
        "b8b6b5ff",
        "Left",
        2006,
    ));
    // Colour: the shared text field plus a swatch of the typed colour.
    c.push_str(&format!(
        "#hex_box:empty {{ x: {CONTROL_X}px; y: 17px; width: 386px; height: 50px; visible: false; ignore_event: true; z: 2006;\n{}#swatch:color {{ x: 266px; y: 0px; width: 120px; height: 50px; color: #~6d6c6aff; back_color: #{}; stroke: 1; rounding: Uniform {{ rounding: 2; }} ignore_event: true; z: 2007; }}\n}}\n",
        acquisition_panel::edit("hex", (0, 0, 250, 50), "#1c1a18"),
        crate::ui_theme::hex(0xff)
    ));
    format!("#row{i}:color {{ x: {CONTENT_X}px; y: 0px; width: {CONTENT_W}px; height: 84px; color: #~3a3837ff; rounding: Uniform {{ rounding: 2; }} ignore_event: true; visible: false; z: 2003;\n{c}}}\n")
}
pub(super) fn template() -> String {
    let mut s = String::from("lt_settings:color { width: 1920px; height: 1080px; z: 1999; color: #~100f0de0; ignore_event: false; visible: false;\n#window:color { x: 280px; y: 115px; width: 1360px; height: 850px; color: #~4b4a49ff; z: 2000; ignore_event: false; rounding: Uniform { rounding: 2; }\n");
    s.push_str(&rect(
        "fill",
        (1, 1, 1358, 848),
        &crate::ui_theme::hex(0xff),
        2001,
    ));
    // Header.
    s.push_str(&label(
        "eyebrow",
        (37, 27, 450, 18),
        13,
        "LT TAKEOVER / PREFERENCES",
        false,
        "989694ff",
        "Left",
        2015,
    ));
    s.push_str(&label(
        "title",
        (37, 45, 400, 42),
        34,
        tr("Settings"),
        true,
        "ffffffff",
        "Left",
        2015,
    ));
    s.push_str(&label(
        "pause",
        (855, 33, 400, 24),
        17,
        tr("Paused for settings"),
        false,
        "b3d543ff",
        "Right",
        2015,
    ));
    s.push_str(&label(
        "return",
        (855, 60, 400, 20),
        14,
        tr("Match resumes when you close this window"),
        false,
        "989694ff",
        "Right",
        2015,
    ));
    s.push_str(&raised_button(
        "close",
        (1283, 35, 44, 44),
        2,
        "",
        18,
        2015,
        &image("icon", "ef_x", (11, 11, 22), "cbc9c7ff", 2016),
    ));
    s.push_str(&rect("head_rule", (1, 112, 1358, 1), "~4b4a49ff", 2015));
    s.push_str(&rect("nav_rule", (238, 113, 1, 647), "~4b4a49ff", 2015));
    // Navigation.
    for (i, (_, _, glyph)) in PAGES.iter().enumerate() {
        // Seven entries: 66 px tall every 74 px (72 every 80 for six).
        let mut children = image("icon", glyph, (18, 21, 25), "cbc9c7ff", 2017);
        children.push_str(&label(
            "label",
            (59, 6, 140, 54),
            20,
            "",
            true,
            "cbc9c7ff",
            "Left",
            2017,
        ));
        s.push_str(&button(
            &format!("nav{i}"),
            (21, 141 + i as i32 * 74, 203, 66),
            2,
            "",
            20,
            2016,
            &children,
        ));
    }
    s.push_str(&label(
        "nav_note",
        (39, 664, 170, 50),
        14,
        "",
        false,
        "989694ff",
        "Left",
        2015,
    ));
    // Scrolling content. Masks above and below clip partially visible rows.
    s.push_str(&format!("#hintbox:color {{ x: {CONTENT_X}px; y: 0px; width: {CONTENT_W}px; height: 45px; color: #~3a3837ff; rounding: Uniform {{ rounding: 2; }} ignore_event: true; visible: false; z: 2003;\n{}{}}}\n",rect("bar",(0,0,3,45),"fdee00ff",2004),label("text",(16,0,1010,45),15,"",false,"cbc9c7ff","Left",2004)));
    for i in 0..SECTIONS {
        s.push_str(&format!("#sec{i}:color {{ x: {CONTENT_X}px; y: 0px; width: {CONTENT_W}px; height: 22px; color: #00000000; ignore_event: true; visible: false; z: 2003;\n{}{}{}}}\n",
            image("chev","ef_chevron_right",(0,2,18),"a3a19fff",2004),
            label("text",(30,-2,600,26),16,"",true,"cbc9c7ff","Left",2004),
            rect("line",(160,10,880,1),"~4b4a49ff",2004)));
    }
    for i in 0..HEADS {
        s.push_str(&format!(
            "#head{i}:color {{ x: {CONTENT_X}px; y: 0px; width: {CONTENT_W}px; height: 29px; color: #00000000; ignore_event: true; visible: false; z: 2003;\n{}{}{}}}\n",
            label("action", (24, 0, 300, 19), 14, tr("Action"), false, "989694ff", "Left", 2004),
            label("primary", (662, 0, 172, 19), 14, tr("Primary"), false, "989694ff", "Left", 2004),
            label("secondary", (846, 0, 172, 19), 14, tr("Secondary"), false, "989694ff", "Left", 2004)
        ));
    }
    for i in 0..ROWS {
        s.push_str(&row_template(i));
    }
    s.push_str(&acquisition_panel::template());
    s.push_str(&cooldown_panel::template());
    s.push_str(&emote_panel::template());
    s.push_str(&format!("#cursor_ex:color {{ x: {CONTENT_X}px; y: 0px; width: {CONTENT_W}px; height: 64px; color: #00000000; ignore_event: true; visible: false; z: 2003;\n{}{}}}\n",
        "#img:image { x: 24px; y: 16px; width: 32px; height: 32px; source: \"asset/lt_direct_control/ui/cursor_preview\"; ignore_event: true; z: 2004; }\n",
        label("text",(72,21,300,22),14,tr("Cursor size preview"),false,"989694ff","Left",2004)));
    s.push_str(&format!("#notice:color {{ x: {CONTENT_X}px; y: 0px; width: {CONTENT_W}px; height: 40px; color: #00000000; ignore_event: true; visible: false; z: 2003;\n{}}}\n",
        label("text",(4,10,1030,22),14,tr(SOUND_NOTICE),false,"989694ff","Left",2004)));
    s.push_str(&"#mask_top:color { x: 239px; y: 113px; width: 1120px; height: 112px; color: #1c1a18ff; ignore_event: false; z: 2012; }\n#mask_bottom:color { x: 1px; y: 760px; width: 1358px; height: 89px; color: #1c1a18ff; ignore_event: false; z: 2012; }\n".replace("#1c1a18ff", &format!("#{}", crate::ui_theme::hex(0xff))));
    // The enclosing input layer must clear the clipping masks as well as
    // the buttons' draw layers. Declare this subtree after the blockers and
    // ignore events on its empty container so only its buttons receive clicks.
    s.push_str(&format!("#advanced_nav:empty {{ x: {CONTENT_X}px; y: 225px; width: {CONTENT_W}px; height: 54px; visible: false; ignore_event: true; z: 2013;"));
    for (i, title) in ADVANCED.iter().enumerate() {
        s.push_str(&raised_button(
            &format!("sub{i}"),
            (i as i32 * 190, 0, 180, 40),
            2,
            tr(title),
            17,
            2014,
            "",
        ));
    }
    s.push_str(&rect("line", (0, 53, CONTENT_W, 1), "~4b4a49ff", 2013));
    s.push('}');
    s.push_str(&rect("foot_rule", (1, 760, 1358, 1), "~4b4a49ff", 2015));
    s.push_str(&rect(
        "scroll_track",
        (1351, 225, 5, 535),
        "~3a3837ff",
        2013,
    ));
    s.push_str(&rect("scroll_thumb", (1351, 225, 5, 120), "989694ff", 2014));
    // Page heading.
    s.push_str(&label(
        "page_title",
        (273, 138, 700, 38),
        26,
        "",
        true,
        "ffffffff",
        "Left",
        2015,
    ));
    s.push_str(&label(
        "page_hint",
        (273, 180, 900, 24),
        15,
        "",
        false,
        "989694ff",
        "Left",
        2015,
    ));
    s.push_str(&label(
        "position",
        (1175, 139, 150, 20),
        13,
        "",
        false,
        "989694ff",
        "Right",
        2015,
    ));
    // Footer.
    s.push_str(&raised_button(
        "reset",
        (33, 781, 206, 48),
        2,
        tr("Restore this page"),
        18,
        2015,
        "",
    ));
    s.push_str(&label(
        "status",
        (255, 783, 700, 44),
        15,
        tr("No changes"),
        false,
        "989694ff",
        "Left",
        2015,
    ));
    s.push_str(&raised_button(
        "cancel",
        (1028, 781, 114, 48),
        2,
        tr("Cancel"),
        18,
        2015,
        "",
    ));
    s.push_str(&raised_button(
        "apply",
        (1159, 781, 168, 48),
        2,
        tr("Apply & close"),
        18,
        2015,
        "",
    ));
    // Select menu: opens from the field's vertical centre, behind a copy of the field.
    let mut popup = String::from("#popup:color { x: 907px; y: 0px; width: 386px; height: 50px; color: #00000000; ignore_event: true; visible: false; z: 2030;\n#shadow:color { x: -2px; y: 28px; width: 390px; height: 232px; color: #00000066; rounding: Uniform { rounding: 6; } ignore_event: true; z: 2029; }\n#menu:color { x: 0px; y: 25px; width: 386px; height: 230px; color: #d4d2d3ff; rounding: Uniform { rounding: 6; } ignore_event: false; z: 2030; }\n");
    popup.push_str(&rect("rule", (0, 62, 386, 1), "c6c4c5ff", 2031));
    // Up to three choices list under the field; longer lists (the mod
    // language) use a two-column grid, positioned when the menu opens.
    for k in 0..POPUP_MAX {
        let mut children = label(
            "text",
            (22, 0, 300, 63),
            17,
            "",
            false,
            "393939ff",
            "Left",
            2033,
        );
        children.push_str(&rect("bar", (3, 22, 2, 20), "ffffffff", 2033));
        children.push_str(&image("check", "ef_check", (346, 23, 18), "ffffffff", 2033));
        popup.push_str(&button(
            &format!("opt{k}"),
            (0, 63 + k as i32 % 3 * 64, 386, 63),
            0,
            "",
            17,
            2031,
            &children,
        ));
        if k < 2 {
            popup.push_str(&rect(
                &format!("div{k}"),
                (0, 126 + k as i32 * 64, 386, 1),
                "c6c4c5ff",
                2032,
            ));
        }
    }
    let mut field = label(
        "value",
        (22, 0, 300, 50),
        18,
        "",
        false,
        "393939ff",
        "Left",
        2035,
    );
    field.push_str(&image(
        "caret",
        "ef_chevron_up",
        (344, 15, 20),
        "393939ff",
        2035,
    ));
    popup.push_str(&format!("#field:color {{ x: 0px; y: 0px; width: 386px; height: 50px; color: #eeececff; rounding: Uniform {{ rounding: 25; }} ignore_event: true; z: 2034;\n{field}}}\n"));
    popup.push_str("}\n");
    s.push_str(&popup);
    // Binding conflict dialog.
    s.push_str(&"#conflict_shade:color { x: -280px; y: -115px; width: 1920px; height: 1080px; color: #~100f0dcc; ignore_event: false; visible: false; z: 2049; }\n#conflict:color { x: 390px; y: 235px; width: 580px; height: 250px; color: #989694ff; ignore_event: false; visible: false; z: 2050; #fill:color { x: 1px; y: 1px; width: 578px; height: 248px; color: #1c1a18ff; ignore_event: true; z: 2051; } }\n".replace("#1c1a18ff", &format!("#{}", crate::ui_theme::hex(0xff))));
    s.push_str(&label(
        "conflict_title",
        (422, 263, 516, 36),
        25,
        tr("Binding already used"),
        true,
        "ffffffff",
        "Left",
        2052,
    ));
    s.push_str(&label(
        "conflict_text",
        (422, 305, 516, 80),
        18,
        "",
        false,
        "cbc9c7ff",
        "Left",
        2052,
    ));
    s.push_str(&raised_button(
        "dismiss",
        (612, 405, 114, 48),
        2,
        tr("Cancel"),
        17,
        2052,
        "",
    ));
    s.push_str(&raised_button(
        "replace",
        (742, 405, 196, 48),
        2,
        tr("Replace binding"),
        17,
        2052,
        "",
    ));
    // motion: S6 (inside the window, above everything in it)
    s.push_str(&crate::hud_motion_pass::s6_nodes((1360, 850), 2090));
    s.push_str("}\n}");
    crate::hud_style::fonts(s)
}
