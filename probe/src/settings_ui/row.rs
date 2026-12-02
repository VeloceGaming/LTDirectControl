//! One settings row: toggles, choices, keys, sliders and colours.
use super::*;
/// The thumb's centre for `ratio` on a slider `width` design pixels wide.
pub(super) fn thumb_x_in(ratio: f64, width: f64) -> f64 {
    THUMB_HALF + ratio.clamp(0., 1.) * (width - 2. * THUMB_HALF)
}
/// The value (0 to 1) that puts the thumb's centre under a cursor at screen
/// `cursor_x`, for a slider `design` pixels wide drawn from screen `x` over
/// `width`. Past either end is exactly 0 or 1.
pub(super) fn slide_ratio_in(cursor_x: f32, x: f32, width: f32, design: f64) -> f64 {
    if width <= 0. {
        return 0.;
    }
    let at = f64::from((cursor_x - x) / width) * design;
    ((at - THUMB_HALF) / (design - 2. * THUMB_HALF)).clamp(0., 1.)
}
/// A fixed panel's slider node (Acquisition, Cheats), drawn like the rows'.
pub(super) fn panel_slider_node(name: &str, (x, y, w): (i32, i32, i32)) -> String {
    format!("#{name}:slider {{ x: {x}px; y: {y}px; width: {w}px; height: 30px; z: 2006; background: Color {{ prop: {{ color: #00000000; }} }} foreground: Color {{ prop: {{ color: #00000000; }} }} view_min_ratio: 0.0; ratio: 0.0; #track:color {{ y: 12px; width: 100%; height: 6px; color: #~6d6c6aff; rounding: Uniform {{ rounding: 3; }} ignore_event: true; z: 2007; }} #fill:color {{ y: 12px; width: 50%; height: 6px; color: #eeececff; rounding: Uniform {{ rounding: 3; }} ignore_event: true; z: 2008; }} #thumb:color {{ x: 0px; y: 6px; width: 50px; height: 18px; pivot_x: 0.5; rounding: Uniform {{ rounding: 9; }} color: #eeececff; ignore_event: true; z: 2009; }} }}")
}
pub(super) fn hex_step(
    (shown_index, shown_text, shown_colour): &(Option<usize>, String, u32),
    shown_row: &str,
    row: &str,
    index: usize,
    current: u32,
    text: &str,
) -> HexStep {
    if *shown_index != Some(index) {
        HexStep::Show
    } else if shown_row != row {
        HexStep::Moved
    } else if text != shown_text {
        HexStep::Typed
    } else if current != *shown_colour {
        HexStep::Show
    } else {
        HexStep::Same
    }
}

impl SettingsUi {
    /// Tonal hover/press colour for a surface: (rest, hover, press).
    /// A fixed panel's slider (`panel_slider_node`, `width` design pixels)
    /// with the rows' drag: it grabs only when the press starts on it, then
    /// follows the cursor's own position, also outside its box, and reaches
    /// both ends; the thumb stays under the cursor. `key` names the drag.
    /// Shows `ratio` while not dragged; returns the dragged ratio.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn panel_slider(
        &mut self,
        ctx: &mut StableClient<'_>,
        node: &str,
        key: &'static str,
        width: f64,
        ratio: f64,
        editable: bool,
        cursor: Option<(f32, f32)>,
        keys: Keys,
    ) -> Option<f64> {
        let path = format!("{PATH}.window.{node}");
        let hover = editable && self.hovered(ctx, node, cursor);
        if hover
            && keys.focused
            && keys.raw.0[1]
            && self.drop.is_none()
            && self.slide.is_none()
            && !self.slide_missed
        {
            self.slide = Some(key);
        }
        let dragging = editable && self.slide == Some(key);
        let dragged = dragging
            .then(|| {
                let (cx, _) = cursor?;
                let (x, _, w, _) = ctx.ui_node_rect(&path)?;
                Some(slide_ratio_in(cx, x, w, width))
            })
            .flatten();
        if dragged.is_none() {
            ctx.ui_set_slider_ratio(&path, ratio.clamp(0., 1.));
        }
        let shown = dragged.unwrap_or(ratio);
        let thumb = if editable {
            self.tone(
                &format!("thumb_{key}"),
                hover || dragging,
                (0xeeececff, 0x8e8e8eff, 0x8e8e8eff),
            )
        } else {
            0x6d6c6aff
        };
        self.props(ctx, node, format!("ignore_event: {};", !editable));
        self.props(
            ctx,
            &format!("{node}.fill"),
            format!(
                "width: {:.2}px; color: #{};",
                thumb_x_in(shown, width),
                if editable { "eeececff" } else { "6d6c6aff" }
            ),
        );
        self.props(
            ctx,
            &format!("{node}.thumb"),
            format!("x: {:.2}px; color: #{thumb:08x};", thumb_x_in(shown, width)),
        );
        dragged
    }
    pub(super) fn render_row(
        &mut self,
        ctx: &mut StableClient<'_>,
        i: usize,
        entry: Entry,
        y: i32,
        cursor: Option<(f32, f32)>,
        keys: Keys,
    ) {
        let row = format!("row{i}");
        let h = entry.height() as i32;
        self.props(
            ctx,
            &row,
            format!("visible: true; y: {y}px; height: {h}px;"),
        );
        self.props(ctx, &format!("{row}.shade"), format!("y: {}px;", h - 1));
        let hidden = "visible: false; ignore_event: true;";
        let mut show = [false; 8]; // segmented, field, slider, checkbox, colour, keys, swatches, mute
        match entry {
            Entry::Bind(index) => {
                let def = &BINDINGS[index];
                self.text(ctx, &format!("{row}.label"), tr(def.label));
                self.props(
                    ctx,
                    &format!("{row}.label"),
                    "visible: true; y: 14px; height: 42px;".into(),
                );
                self.props(ctx, &format!("{row}.hint"), "visible: false;".into());
                show[5] = true;
                for j in 0..2 {
                    let node = format!("{row}.key{j}");
                    let capturing = self.capture == Some((index, j));
                    let chord = self.draft.binding(def.key)[j];
                    let text = if capturing {
                        tr("Press input…").to_string()
                    } else {
                        chord.map_or_else(|| tr("Unbound").into(), Chord::label)
                    };
                    self.props(ctx, &node, format!("text: {{ text: {}; }}", json(&text)));
                    let (colors, border, ink) = if capturing {
                        ((0xfdee00ff, 0xfdee00ff, 0xfdee00ff), 0xfdee00ff, 0x393939ff)
                    } else if chord.is_some() {
                        ((0xeeececff, 0xb8b6b5ff, 0x989694ff), 0xffffffff, 0x393939ff)
                    } else {
                        (
                            (
                                crate::ui_theme::tone(0x3a3837ff),
                                crate::ui_theme::tone(0x3a3837ff),
                                crate::ui_theme::tone(0x4b4a49ff),
                            ),
                            crate::ui_theme::tone(0x5b5b5bff),
                            0x989694ff,
                        )
                    };
                    self.paint(ctx, &node, true, cursor, colors, (border, 1), ink);
                }
            }
            Entry::Opt(index) => {
                let def = &OPTIONS[index];
                self.text(ctx, &format!("{row}.label"), tr(def.label));
                self.text(ctx, &format!("{row}.hint"), tr(def.hint));
                self.props(
                    ctx,
                    &format!("{row}.label"),
                    "y: 13px; height: 30px;".into(),
                );
                self.props(
                    ctx,
                    &format!("{row}.hint"),
                    format!("visible: {};", !matches!(def.control, Control::Toggle)),
                );
                self.props(
                    ctx,
                    &format!("{row}.label"),
                    format!("visible: {};", !matches!(def.control, Control::Toggle)),
                );
                let value = self.draft.number(def.key);
                match def.control {
                    Control::Toggle => {
                        show[3] = true;
                        let hit = format!("{row}.check_hit");
                        let hover = self.hovered(ctx, &hit, cursor);
                        let checked = value >= 0.5;
                        let fill = self.tone(
                            &format!("check_{}_{checked}", def.key),
                            hover,
                            if checked {
                                (0x434242ff, 0x383737ff, 0x2e2d2dff)
                            } else {
                                (0xeeececff, 0x8e8e8eff, 0x707070ff)
                            },
                        );
                        let border = if checked { "302f2eff" } else { "201e1dff" };
                        self.props(
                            ctx,
                            &format!("{row}.check_box"),
                            format!("visible: true; color: #{border};"),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.check_box.fill"),
                            format!("color: #{fill:08x};"),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.check_box.rail"),
                            format!(
                                "visible: {checked}; width: {}px;",
                                if hover { 4 } else { 3 }
                            ),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.check_box.mark"),
                            format!("visible: {checked}; x: {}px;", if hover { 7 } else { 6 }),
                        );
                        self.text(ctx, &format!("{row}.check_label"), tr(def.label));
                        self.text(ctx, &format!("{row}.check_hint"), tr(def.hint));
                        for node in ["check_label", "check_hint"] {
                            self.visible(ctx, &format!("{row}.{node}"), true);
                        }
                        self.props(
                            ctx,
                            &hit,
                            "visible: true; ignore_event: false; btn: { back_color: #00000000; color: #00000000; stroke: 0; }".into(),
                        );
                    }
                    Control::Choice(options) if options.len() == 2 => {
                        show[0] = true;
                        let hover =
                            (0..2).any(|j| self.hovered(ctx, &format!("{row}.seg{j}"), cursor));
                        let at =
                            self.motion
                                .value(&format!("ind_{}", def.key), value as f32, 0.167);
                        let track = self.tone(
                            &format!("track_{}", def.key),
                            hover,
                            (crate::ui_theme::tone(0x5b5b5bff), 0x7f7f7fff, 0x6a6a6aff),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.track"),
                            format!("visible: true; color: #{track:08x};"),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.track.ind"),
                            format!("x: {:.1}px; color: #eeececff;", at * 183.),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.track.pill_shadow"),
                            format!("x: {:.1}px;", at * 183. - 2.),
                        );
                        for (j, text) in options.iter().enumerate() {
                            let sel = self.motion.tonal(
                                &format!("sel_{}_{j}", def.key),
                                f32::from(value as usize == j),
                                0.1,
                            );
                            self.text(ctx, &format!("{row}.track.opt{j}"), tr(text));
                            self.props(
                                ctx,
                                &format!("{row}.track.opt{j}"),
                                format!(
                                    "color: #{};",
                                    hud_motion::color(0xb8b6b5ff, 0x393939ff, sel)
                                ),
                            );
                            self.props(
                                ctx,
                                &format!("{row}.seg{j}"),
                                "visible: true; ignore_event: false; btn: { back_color: #00000000; color: #00000000; stroke: 0; }".into(),
                            );
                        }
                    }
                    Control::Choice(options) => {
                        show[1] = true;
                        let open = self.drop == Some(index);
                        let hover = !open && self.hovered(ctx, &format!("{row}.field"), cursor);
                        let back = self.tone(
                            &format!("field_{}", def.key),
                            hover,
                            (0xeeececff, 0x8e8e8eff, 0x707070ff),
                        );
                        let ink = if hover { "ffffffff" } else { "393939ff" };
                        self.props(ctx,&format!("{row}.field"),format!("visible: true; ignore_event: false; btn: {{ back_color: #{back:08x}; color: #~242221ff; stroke: 1; }}"));
                        self.text(
                            ctx,
                            &format!("{row}.field.value"),
                            tr(options[value as usize]),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.field.value"),
                            format!("color: #{ink};"),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.field.caret"),
                            format!("color: #{ink};"),
                        );
                    }
                    Control::Color => {
                        show[4] = true;
                        self.render_color(ctx, &row, index, value as u32);
                    }
                    Control::Swatches(colours) => {
                        show[6] = true;
                        for j in 0..SWATCHES {
                            let node = format!("{row}.sw{j}");
                            let Some((_, rgb)) = colours.get(j) else {
                                self.props(ctx, &node, hidden.into());
                                continue;
                            };
                            let chosen = value as usize == j;
                            let hover = self.hovered(ctx, &node, cursor);
                            let (edge, stroke) = if chosen {
                                ("eeececff", 3)
                            } else if hover {
                                ("b8b6b5ff", 2)
                            } else {
                                ("4b4a49ff", 1)
                            };
                            self.props(ctx, &node, format!("visible: true; ignore_event: false; btn: {{ back_color: #{rgb:06x}ff; color: #{edge}; stroke: {stroke}; }}"));
                        }
                        // The names are the ring's (the one swatch option).
                        let name = crate::attack_ring::names()
                            .get(value as usize)
                            .copied()
                            .unwrap_or("");
                        self.text(ctx, &format!("{row}.sw_name"), name);
                        self.visible(ctx, &format!("{row}.sw_name"), true);
                    }
                    Control::Slider(..) | Control::Volume(_) => {
                        show[2] = true;
                        let volume = matches!(def.control, Control::Volume(_));
                        let (lo, hi, step, unit) = match def.control {
                            Control::Slider(lo, hi, step, unit) => (lo, hi, step, unit),
                            _ => (0., 100., 5., "%"),
                        };
                        let width = if volume { VOLUME_W } else { SLIDER_W };
                        // A muted volume keeps its level, shown dimmed.
                        let muted = match def.control {
                            Control::Volume(mute) => self.draft.number(mute) == 1.,
                            _ => false,
                        };
                        self.props(
                            ctx,
                            &format!("{row}.slider"),
                            format!("visible: true; ignore_event: false; width: {width}px;"),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.number"),
                            format!(
                                "visible: true; x: {}px; width: {}px; color: #{};",
                                if volume {
                                    CONTROL_X + 222
                                } else {
                                    CONTROL_X + 276
                                },
                                if volume { 100 } else { 110 },
                                if muted { "6d6c6aff" } else { "eeececff" }
                            ),
                        );
                        if let Control::Volume(mute) = def.control {
                            show[7] = true;
                            self.render_mute(ctx, &row, mute, cursor);
                        }
                        let node = format!("{PATH}.window.{row}.slider");
                        let hover = self.hovered(ctx, &format!("{row}.slider"), cursor);
                        if keys.focused
                            && keys.raw.0[1]
                            && hover
                            && self.drop.is_none()
                            && self.slide.is_none()
                            && !self.slide_missed
                        {
                            self.slide = Some(def.key);
                        }
                        let dragging = self.slide == Some(def.key);
                        let mut number = value;
                        if dragging {
                            // The cursor's own position, not the native
                            // slider's: the drag continues outside its box.
                            if let (Some((cx, _)), Some((x, _, w, _))) =
                                (cursor, ctx.ui_node_rect(&node))
                            {
                                let r = slide_ratio_in(cx, x, w, width);
                                number = if def.key == "cursor_size" {
                                    crate::cursor::size_from_ratio(r) as f64
                                } else {
                                    ((lo + r * (hi - lo)) / step).round() * step
                                };
                                self.draft.set(def.key, number);
                            }
                        } else {
                            ctx.ui_set_slider_ratio(&node, (value - lo) / (hi - lo));
                        }
                        let ratio = if def.key == "cursor_size" {
                            crate::cursor::ratio_from_size(number as u32)
                        } else {
                            (number - lo) / (hi - lo)
                        };
                        let thumb = self.tone(
                            &format!("thumb_{}", def.key),
                            hover || dragging,
                            if muted {
                                (0x6d6c6aff, 0x8e8e8eff, 0x8e8e8eff)
                            } else {
                                (0xeeececff, 0x8e8e8eff, 0x8e8e8eff)
                            },
                        );
                        self.props(
                            ctx,
                            &format!("{row}.slider.fill"),
                            format!(
                                "width: {:.2}px; color: #{};",
                                thumb_x_in(ratio, width),
                                if muted { "6d6c6aff" } else { "eeececff" }
                            ),
                        );
                        self.props(
                            ctx,
                            &format!("{row}.slider.thumb"),
                            format!("x: {:.2}px; color: #{thumb:08x};", thumb_x_in(ratio, width)),
                        );
                        self.text(
                            ctx,
                            &format!("{row}.number"),
                            &if step >= 1. {
                                format!("{}{unit}", number as i32)
                            } else {
                                format!("{number:.1}{unit}")
                            },
                        );
                    }
                    Control::Mute => {}
                }
            }
            _ => {}
        }
        if !show[7] {
            self.props(ctx, &format!("{row}.mute"), hidden.into());
        }
        if !show[0] {
            self.props(ctx, &format!("{row}.track"), "visible: false;".into());
            for j in 0..2 {
                self.props(ctx, &format!("{row}.seg{j}"), hidden.into());
            }
        }
        if !show[3] {
            for node in ["check_box", "check_label", "check_hint"] {
                self.visible(ctx, &format!("{row}.{node}"), false);
            }
            self.props(ctx, &format!("{row}.check_hit"), hidden.into());
        }
        if !show[1] {
            self.props(ctx, &format!("{row}.field"), hidden.into());
        }
        if !show[2] {
            self.props(ctx, &format!("{row}.slider"), hidden.into());
            self.props(ctx, &format!("{row}.number"), "visible: false;".into());
        }
        if !show[5] {
            for j in 0..2 {
                self.props(ctx, &format!("{row}.key{j}"), hidden.into());
            }
        }
        if !show[4] {
            self.visible(ctx, &format!("{row}.hex_box"), false);
        }
        if !show[6] {
            for j in 0..SWATCHES {
                self.props(ctx, &format!("{row}.sw{j}"), hidden.into());
            }
            self.visible(ctx, &format!("{row}.sw_name"), false);
        }
    }
    /// The colour row: typed text updates the draft when it is a valid
    /// "#rrggbb"; a draft changed elsewhere (Reset) rewrites the text. The
    /// native field draws beneath the window, so its text is mirrored.
    pub(super) fn render_color(
        &mut self,
        ctx: &mut StableClient<'_>,
        row: &str,
        index: usize,
        current: u32,
    ) {
        let def = &OPTIONS[index];
        self.visible(ctx, &format!("{row}.hex_box"), true);
        let node = format!("{PATH}.window.{row}.hex_box.hex");
        if let Some(text) = ctx.ui_text_edit_text(&node) {
            match hex_step(&self.hex, &self.hex_row, row, index, current, &text) {
                HexStep::Show => {
                    let shown = crate::ui_theme::format(current);
                    ctx.ui_set_text_edit_text(&node, &shown);
                    self.hex = (Some(index), shown, current);
                    self.hex_row = row.into();
                }
                HexStep::Moved => {
                    ctx.ui_set_text_edit_text(&node, &self.hex.1);
                    self.hex_row = row.into();
                }
                HexStep::Typed => {
                    if let Some(rgb) = crate::ui_theme::parse(&text) {
                        self.draft.set(def.key, f64::from(rgb));
                        self.hex.2 = rgb;
                    }
                    self.hex.1 = text;
                }
                HexStep::Same => {}
            }
        }
        let valid = crate::ui_theme::parse(&self.hex.1).is_some();
        let editing = ctx
            .ui_state_json(&node)
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("is_editing").and_then(serde_json::Value::as_bool))
            .unwrap_or(false);
        let label = format!("{row}.hex_box.hex_value");
        let text = self.hex.1.clone();
        self.text(ctx, &label, &text);
        self.props(
            ctx,
            &label,
            format!("color: #{};", if valid { "eeececff" } else { "ff642eff" }),
        );
        self.props(
            ctx,
            &format!("{row}.hex_box.hex_plate"),
            acquisition_panel::edit_plate(editing),
        );
        self.props(
            ctx,
            &format!("{row}.hex_box.swatch"),
            // On a stroked node `color` is the edge, `back_color` the fill.
            format!("back_color: #{:06x}ff;", self.hex.2),
        );
    }
}
