//! Drawing the Settings window each frame: the frame, the page content,
//! popups and key conflicts.
use super::*;
impl SettingsUi {
    /// The Advanced page's sub-page buttons (only on that page).
    fn render_advanced_nav(&mut self, ctx: &mut StableClient<'_>, cursor: Option<(f32, f32)>) {
        if self.page == NAV_ADVANCED {
            for i in 0..ADVANCED.len() {
                let selected = self.advanced == i;
                self.paint(
                    ctx,
                    &format!("advanced_nav.sub{i}"),
                    true,
                    cursor,
                    if selected {
                        (0xfdee00ff, 0xfdee00ff, 0xddd000ff)
                    } else {
                        (
                            crate::ui_theme::tone(0x3a3837ff),
                            crate::ui_theme::tone(0x5b5958ff),
                            crate::ui_theme::tone(0x4b4a49ff),
                        )
                    },
                    (
                        if selected {
                            0xfdee00ff
                        } else {
                            crate::ui_theme::tone(0x6d6c6aff)
                        },
                        1,
                    ),
                    if selected { 0x393939ff } else { 0xeeececff },
                );
            }
        }
    }

    /// The page buttons down the left side, the open page in yellow.
    fn render_page_nav(&mut self, ctx: &mut StableClient<'_>, cursor: Option<(f32, f32)>) {
        for (i, (title, _, _)) in PAGES.iter().enumerate() {
            let node = format!("nav{i}");
            let selected = self.page == i;
            let hover = !selected && self.hovered(ctx, &node, cursor);
            let back = if selected {
                0xfdee00ff
            } else {
                self.tone(
                    &node,
                    hover,
                    (
                        crate::ui_theme::rgba(0),
                        crate::ui_theme::tone(0x3a3837ff),
                        crate::ui_theme::tone(0x4b4a49ff),
                    ),
                )
            };
            let ink = if selected {
                "393939ff".into()
            } else {
                hud_motion::color(0xcbc9c7ff, 0xffffffff, if hover { 1. } else { 0. })
            };
            self.props(
                ctx,
                &node,
                format!("btn: {{ back_color: #{back:08x}; color: #00000000; stroke: 0; }}"),
            );
            self.props(ctx, &format!("{node}.icon"), format!("color: #{ink};"));
            self.props(
                ctx,
                &format!("{node}.label"),
                format!("color: #{ink}; line_height: 27;"),
            );
            // The design wraps the first title inside its 126 px label column.
            let title = tr(title).replacen(" & ", " &\n", 1);
            self.text(ctx, &format!("{node}.label"), &title);
        }
    }

    /// The close button, Reset, Cancel and Apply (dimmed until the essential
    /// keys are bound), and the status line.
    fn render_footer(&mut self, ctx: &mut StableClient<'_>, cursor: Option<(f32, f32)>) {
        self.paint(
            ctx,
            "close",
            true,
            cursor,
            (
                crate::ui_theme::rgba(0),
                crate::ui_theme::tone(0x3a3837ff),
                crate::ui_theme::tone(0x4b4a49ff),
            ),
            (crate::ui_theme::tone(0x4b4a49ff), 1),
            0xeeececff,
        );
        let close_hover = self.hovered(ctx, "close", cursor);
        self.props(
            ctx,
            "close.icon",
            format!(
                "color: #{};",
                if close_hover { "ffffffff" } else { "cbc9c7ff" }
            ),
        );
        let essential = self.draft.essential() && !self.acquisition.invalid;
        self.paint(
            ctx,
            "reset",
            true,
            cursor,
            (
                crate::ui_theme::rgba(0),
                crate::ui_theme::tone(0x4b4a49ff),
                crate::ui_theme::tone(0x5b5b5bff),
            ),
            (crate::ui_theme::tone(0x4b4a49ff), 1),
            0xcbc9c7ff,
        );
        self.paint(
            ctx,
            "cancel",
            true,
            cursor,
            (
                crate::ui_theme::tone(0x3a3837ff),
                crate::ui_theme::tone(0x4b4a49ff),
                crate::ui_theme::tone(0x5b5b5bff),
            ),
            (crate::ui_theme::tone(0x4b4a49ff), 1),
            0xeeececff,
        );
        if essential {
            self.paint(
                ctx,
                "apply",
                true,
                cursor,
                (0xeeececff, 0xb8b6b5ff, 0x989694ff),
                (0xffffffff, 1),
                0x393939ff,
            );
        } else {
            // Disabled: 40% opacity over the window surface.
            self.paint(
                ctx,
                "apply",
                false,
                cursor,
                (
                    crate::ui_theme::tone(0x6f6d6cff),
                    crate::ui_theme::tone(0x6f6d6cff),
                    crate::ui_theme::tone(0x6f6d6cff),
                ),
                (0x77757480, 1),
                crate::ui_theme::tone(0x3a3837ff),
            );
        }
        let dirty = self.draft.0 != self.original.0;
        self.text(
            ctx,
            "status",
            if self.acquisition.invalid {
                tr("Enter valid acquisition values in Advanced before applying.")
            } else if !essential {
                tr("Bind movement, start and return-to-AI before applying.")
            } else if self.capture.is_some() {
                tr("Listening… Esc cancels; Backspace clears.")
            } else if dirty {
                tr("Unsaved changes")
            } else {
                tr("No changes")
            },
        );
        self.props(
            ctx,
            "status",
            format!(
                "color: #{};",
                if dirty && essential {
                    "b3d543ff"
                } else {
                    "989694ff"
                }
            ),
        );
    }

    pub(super) fn render_frame(&mut self, ctx: &mut StableClient<'_>, cursor: Option<(f32, f32)>) {
        self.visible(ctx, "advanced_nav", self.page == NAV_ADVANCED);
        self.props(
            ctx,
            "mask_top",
            format!(
                "height: {}px;",
                if self.page == NAV_ADVANCED { 172 } else { 112 }
            ),
        );
        self.render_advanced_nav(ctx, cursor);
        self.text(ctx, "page_title", tr(PAGES[self.page].0));
        self.text(ctx, "page_hint", tr(PAGES[self.page].1));
        self.text(
            ctx,
            "position",
            &format!("{:02} / {:02}", self.page + 1, PAGES.len()),
        );
        self.text(ctx, "nav_note", tr("Settings apply to every\nmatch."));
        self.text(
            ctx,
            "pause",
            if self.paused_by_me {
                tr("Paused for settings")
            } else {
                tr("Match already paused")
            },
        );
        self.text(
            ctx,
            "return",
            if self.paused_by_me {
                tr("Match resumes when you close this window")
            } else {
                tr("Match stays paused when you close this window")
            },
        );
        self.render_page_nav(ctx, cursor);
        self.render_footer(ctx, cursor);
    }
    /// Hides the section titles, column heads and rows this page leaves over.
    fn hide_unused_slots(
        &mut self,
        ctx: &mut StableClient<'_>,
        sections: usize,
        heads: usize,
        rows: usize,
    ) {
        for i in sections..SECTIONS {
            self.visible(ctx, &format!("sec{i}"), false);
        }
        for i in heads..HEADS {
            self.visible(ctx, &format!("head{i}"), false);
        }
        for i in rows..ROWS {
            self.props(ctx, &format!("row{i}"), "visible: false;".into());
            for node in [
                "seg0",
                "seg1",
                "field",
                "key0",
                "key1",
                "slider",
                "check_hit",
                "mute",
            ] {
                self.props(
                    ctx,
                    &format!("row{i}.{node}"),
                    "visible: false; ignore_event: true;".into(),
                );
            }
        }
    }

    /// The scrollbar, shown only when the page is taller than the view.
    fn render_scrollbar(&mut self, ctx: &mut StableClient<'_>, top: f32, scroll: f32) {
        // Scrollbar.
        let max = max_scroll(active_page(self.page, self.advanced));
        let view = VIEW_BOTTOM - top;
        self.props(
            ctx,
            "scroll_track",
            format!("y: {top}px; height: {view}px;"),
        );
        self.visible(ctx, "scroll_track", max > 0.);
        self.visible(ctx, "scroll_thumb", max > 0.);
        if max > 0. {
            let thumb = (view * view / (view + max)).max(40.);
            let y = top + (view - thumb) * (scroll / max).clamp(0., 1.);
            self.props(
                ctx,
                "scroll_thumb",
                format!("y: {y:.1}px; height: {thumb:.1}px;"),
            );
        }
    }

    pub(super) fn render_content(
        &mut self,
        ctx: &mut StableClient<'_>,
        cursor: Option<(f32, f32)>,
        keys: Keys,
    ) {
        let page = active_page(self.page, self.advanced);
        let top = view_top(page);
        let (entries, _) = layout(page);
        let scroll = if page == 6 || page == PAGE_CHEATS {
            0.
        } else {
            self.motion.value("scroll", self.scroll, 0.167)
        };
        let pressed = keys.focused && keys.raw.0[1];
        if !pressed {
            (self.slide, self.slide_missed) = (None, false);
        }
        let (mut rows, mut sections, mut heads) = (0, 0, 0);
        let mut hint = false;
        let mut cursor_ex = false;
        let mut acquisition = false;
        let mut cooldowns = false;
        let mut emotes = false;
        let mut notice = false;
        let mut slots = [None; ROWS];
        for (entry, top) in entries {
            let y = view_top(page) + top - scroll;
            if y + entry.height() <= view_top(page) || y >= VIEW_BOTTOM {
                continue;
            }
            let y = y.round() as i32;
            match entry {
                Entry::Hint => {
                    hint = true;
                    self.props(ctx, "hintbox", format!("visible: true; y: {y}px;"));
                    self.text(
                        ctx,
                        "hintbox.text",
                        if self.capture.is_some() {
                            tr(HINT_LISTEN)
                        } else {
                            tr(HINT_IDLE)
                        },
                    );
                }
                Entry::Section(title) if sections < SECTIONS => {
                    let node = format!("sec{sections}");
                    sections += 1;
                    self.props(ctx, &node, format!("visible: true; y: {y}px;"));
                    let title = tr(title);
                    self.text(ctx, &format!("{node}.text"), title);
                    let start = 30. + crate::hud_style::width(title, 16.) * 1.08 + 12.;
                    self.props(
                        ctx,
                        &format!("{node}.line"),
                        format!(
                            "x: {start:.0}px; width: {:.0}px;",
                            (CONTENT_W as f32 - start).max(0.)
                        ),
                    );
                }
                Entry::Head if heads < HEADS => {
                    self.props(
                        ctx,
                        &format!("head{heads}"),
                        format!("visible: true; y: {y}px;"),
                    );
                    heads += 1;
                }
                Entry::Opt(_) | Entry::Bind(_) if rows < ROWS => {
                    slots[rows] = Some(entry);
                    self.render_row(ctx, rows, entry, y, cursor, keys);
                    rows += 1;
                }
                Entry::Cursor => {
                    cursor_ex = true;
                    let size = self.draft.number("cursor_size") as i32;
                    self.props(ctx, "cursor_ex", format!("visible: true; y: {y}px;"));
                    self.props(
                        ctx,
                        "cursor_ex.img",
                        format!(
                            "width: {size}px; height: {size}px; y: {}px;",
                            (32 - size / 2).max(0)
                        ),
                    );
                    self.props(ctx, "cursor_ex.text", format!("x: {}px;", 24 + size + 16));
                }
                Entry::Acquisition => {
                    acquisition = true;
                    let mut panel = std::mem::take(&mut self.acquisition);
                    panel.render(self, ctx, y, cursor, keys);
                    self.acquisition = panel;
                }
                Entry::Cooldowns => {
                    cooldowns = true;
                    let mut panel = std::mem::take(&mut self.cooldowns);
                    panel.render(self, ctx, y, cursor, keys);
                    self.cooldowns = panel;
                }
                Entry::Notice => {
                    notice = true;
                    self.props(ctx, "notice", format!("visible: true; y: {y}px;"));
                }
                Entry::Emotes => {
                    emotes = true;
                    let mut panel = std::mem::take(&mut self.emotes);
                    panel.render(self, ctx, y, cursor, keys);
                    self.emotes = panel;
                }
                _ => {}
            }
        }
        self.slide_missed |= pressed && self.slide.is_none();
        self.slots = slots;
        self.visible(ctx, "hintbox", hint);
        self.visible(ctx, "cursor_ex", cursor_ex);
        self.visible(ctx, "notice", notice);
        self.visible(ctx, "acquisition", acquisition);
        self.visible(ctx, "emote_panel", emotes);
        if !emotes {
            self.emotes.hide();
        }
        if !acquisition {
            self.acquisition.hide();
        }
        self.visible(ctx, "cooldowns", cooldowns);
        if !cooldowns {
            self.cooldowns.hide();
        }
        self.hide_unused_slots(ctx, sections, heads, rows);
        self.render_scrollbar(ctx, top, scroll);
    }
    /// The open select menu's option and the y of its field in this frame;
    /// a menu whose field scrolled away closes (and says why in the log).
    fn locate_open_select(
        &mut self,
        ctx: &mut StableClient<'_>,
        log: &Logger,
    ) -> Option<(usize, i32)> {
        // Locate the open select's field in the current frame; scrolled-away menus close.
        let at = self.drop.and_then(|index| {
            let slot = self
                .slots
                .iter()
                .position(|s| *s == Some(Entry::Opt(index)))?;
            let row = ctx.ui_node_rect(&format!("{PATH}.window.row{slot}"))?;
            let win = ctx.ui_node_rect(&format!("{PATH}.window"))?;
            let scale = win.3 / 850.;
            let y = ((row.1 - win.1) / scale).round() as i32 + 13;
            (y >= VIEW_TOP as i32 && y + 50 <= VIEW_BOTTOM as i32).then_some((index, y))
        });
        if self.drop.is_some() && at.is_none() {
            log.write(&format!(
                "SETTINGS select menu closed: field not found or out of view; open={:?} slots_has={} row_rect={:?}",
                self.drop.map(|i| OPTIONS[i].key),
                self.drop
                    .is_some_and(|i| self.slots.contains(&Some(Entry::Opt(i)))),
                self.drop
                    .and_then(|i| self.slots.iter().position(|s| *s == Some(Entry::Opt(i))))
                    .and_then(|slot| ctx.ui_node_rect(&format!("{PATH}.window.row{slot}")))
            ));
            self.drop = None;
        }
        at
    }

    pub(super) fn render_popup(
        &mut self,
        ctx: &mut StableClient<'_>,
        cursor: Option<(f32, f32)>,
        log: &Logger,
    ) {
        let at = self.locate_open_select(ctx, log);
        let fade = self.motion.tonal(
            "popup",
            f32::from(at.is_some()),
            if at.is_some() { 0.117 } else { 0.05 },
        );
        self.props(
            ctx,
            "popup",
            format!("visible: {};", at.is_some() || fade > 0.02),
        );
        let Some((index, y)) = at else {
            for k in 0..POPUP_MAX {
                self.props(ctx, &format!("popup.opt{k}"), "ignore_event: true;".into());
            }
            // A closed menu's panel would keep catching clicks over the
            // lower half of the field it opened from: move it away.
            if fade <= 0.02 {
                self.props(ctx, "popup", "y: -2000px;".into());
            }
            return;
        };
        let def = &OPTIONS[index];
        let Control::Choice(options) = def.control else {
            return;
        };
        let value = self.draft.number(def.key) as usize;
        let grid = options.len() > 3;
        let (cols, row_h, col_w) = if grid { (2, 40, 193) } else { (1, 64, 386) };
        let rows = options.len().div_ceil(cols) as i32;
        // The field copy (38 px) plus the choices.
        let height = 38 + if grid { rows * row_h + 4 } else { 192 };
        // Open downward unless the menu would leave the window.
        let up = y + 25 + height > 850 - 8;
        let menu = if up { 25 - height } else { 25 };
        let first = if up { menu } else { 63 };
        let rule = if up { -13 } else { 62 };
        let alpha = (fade * 255.) as u8;
        self.props(ctx, "popup", format!("y: {y}px;"));
        self.props(
            ctx,
            "popup.menu",
            format!("y: {menu}px; height: {height}px; color: #d4d2d3{alpha:02x};"),
        );
        self.props(
            ctx,
            "popup.shadow",
            format!(
                "y: {}px; height: {}px; color: #000000{:02x};",
                menu + 3,
                height + 2,
                (f32::from(alpha) * 0.4) as u8
            ),
        );
        self.props(
            ctx,
            "popup.rule",
            format!("y: {rule}px; color: #c6c4c5{alpha:02x};"),
        );
        self.text(ctx, "popup.field.value", tr(options[value]));
        for k in 0..POPUP_MAX {
            let node = format!("popup.opt{k}");
            let present = k < options.len();
            let (col, row) = ((k % cols) as i32, (k / cols) as i32);
            let (ox, oy) = (col * col_w, first + row * row_h);
            if k < 2 {
                self.props(
                    ctx,
                    &format!("popup.div{k}"),
                    format!(
                        "y: {}px; visible: {}; color: #c6c4c5{alpha:02x};",
                        oy + 63,
                        !grid && k + 1 < options.len()
                    ),
                );
            }
            if !present {
                self.props(ctx, &node, "visible: false; ignore_event: true;".into());
                continue;
            }
            let selected = k == value;
            let hover = !selected && self.hovered(ctx, &node, cursor);
            let back = if selected {
                0x5f5f5fff
            } else {
                self.tone(&node, hover, (0xd4d2d300, 0x8a8989ff, 0x707070ff))
            };
            let back = (back & 0xffffff00) | ((back & 0xff) * u32::from(alpha) / 255);
            self.props(ctx,&node,format!("visible: true; ignore_event: false; x: {ox}px; y: {oy}px; width: {col_w}px; height: {}px; btn: {{ back_color: #{back:08x}; color: #00000000; stroke: 0; }}", row_h - 1));
            // List: the template's geometry; grid: smaller rows and text.
            let (text_w, inner, text_size, bar_y, check_y) = if grid {
                (
                    col_w - 66,
                    row_h - 1,
                    15,
                    (row_h - 21) / 2,
                    (row_h - 19) / 2,
                )
            } else {
                (300, 63, 17, 22, 23)
            };
            self.props(
                ctx,
                &format!("{node}.text"),
                format!("width: {text_w}px; height: {inner}px; size: {text_size};"),
            );
            self.props(ctx, &format!("{node}.bar"), format!("y: {bar_y}px;"));
            self.props(
                ctx,
                &format!("{node}.check"),
                format!("x: {}px; y: {check_y}px;", col_w - 40),
            );
            self.text(ctx, &format!("{node}.text"), tr(options[k]));
            let ink = if selected { "ffffff" } else { "393939" };
            self.props(
                ctx,
                &format!("{node}.text"),
                format!("color: #{ink}{alpha:02x};"),
            );
            self.props(
                ctx,
                &format!("{node}.bar"),
                format!("visible: {selected}; color: #ffffff{alpha:02x};"),
            );
            self.props(
                ctx,
                &format!("{node}.check"),
                format!("visible: {selected}; color: #ffffff{alpha:02x};"),
            );
        }
    }
    pub(super) fn render_conflict(
        &mut self,
        ctx: &mut StableClient<'_>,
        cursor: Option<(f32, f32)>,
    ) {
        let on = self.pending.is_some();
        for node in [
            "conflict_shade",
            "conflict",
            "conflict_title",
            "conflict_text",
        ] {
            self.visible(ctx, node, on);
        }
        if !on {
            for node in ["replace", "dismiss"] {
                self.props(ctx, node, "visible: false; ignore_event: true;".into());
            }
            return;
        }
        self.paint(
            ctx,
            "dismiss",
            true,
            cursor,
            (
                crate::ui_theme::tone(0x3a3837ff),
                crate::ui_theme::tone(0x4b4a49ff),
                crate::ui_theme::tone(0x5b5b5bff),
            ),
            (crate::ui_theme::tone(0x4b4a49ff), 1),
            0xeeececff,
        );
        self.paint(
            ctx,
            "replace",
            true,
            cursor,
            (0xeeececff, 0xb8b6b5ff, 0x989694ff),
            (0xffffffff, 1),
            0x393939ff,
        );
        if let Some((index, slot, chord)) = self.pending {
            let names = self
                .draft
                .conflicts(chord, BINDINGS[index].key, slot)
                .into_iter()
                .map(|(key, _)| tr(BINDINGS.iter().find(|d| d.key == key).unwrap().label))
                .collect::<Vec<_>>()
                .join(", ");
            let copy = trf(
                "{key} is assigned to “{names}”. Replace it with “{action}”?",
                &[
                    ("key", &chord.label()),
                    ("names", &names),
                    ("action", &tr(BINDINGS[index].label)),
                ],
            );
            let (copy, _) = crate::hud_style::wrap(&copy, 18., 516.);
            self.text(ctx, "conflict_text", &copy);
        }
    }
}
