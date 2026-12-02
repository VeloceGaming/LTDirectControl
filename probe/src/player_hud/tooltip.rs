//! The HUD's tooltips for skills and items.
use super::*;
/// Item and next purchase tooltips end at the island's right edge.
pub(super) fn tooltip_right(columns: usize) -> f32 {
    let (x, _, w, _) = crate::hud_draw::island(columns);
    x + w
}
/// Whether a hovered HUD tile may show its tooltip: setting 0 on hover,
/// 1 only with the tooltip key held, 2 never; and never while a mouse
/// button is held (a click or drag passing over the HUD).
pub(super) fn tooltip_allowed(setting: f64, key: bool, button: bool) -> bool {
    !button
        && match setting.round() as i64 {
            1 => key,
            2 => false,
            _ => true,
        }
}

/// Where a full tooltip card sits and how far it has faded in: what its
/// parts share in one frame of `HudUi::tooltip`.
#[derive(Clone, Copy)]
struct Card {
    /// A skill's card (else an item's or the next purchase's) and its slot.
    skill: bool,
    i: usize,
    /// The card's left edge, size, and the bottom it stands on.
    x: i32,
    width: usize,
    height: usize,
    bottom: f32,
    /// The text's left edge (after the art) and the title's extra lines.
    left: f32,
    extra: f32,
    /// Fade-in (0 to 1) and the text's alpha.
    fade: f32,
    ink: u8,
}

impl HudUi {
    /// The tile whose tooltip shows: a hovered skill, item or next-purchase
    /// tile, or the open card itself while the pointer is on it (to read or
    /// scroll). None while tooltips are off for now.
    fn hovered_tile(
        &self,
        ctx: &mut StableClient<'_>,
        s: &Snapshot,
        cursor: Option<(f32, f32)>,
    ) -> Option<(bool, usize)> {
        let allowed = tooltip_allowed(
            crate::settings::current_shared().number("hud_tooltips"),
            crate::ui_state::HUD_TOOLTIP_KEY.load(Ordering::Relaxed),
            crate::ui_state::POINTER_BUTTON.load(Ordering::Relaxed),
        );
        let hovered = cursor.filter(|_| allowed).and_then(|cursor| {
            (0..3)
                .map(|i| (true, i))
                .chain((0..s.items.len().min(self.allocated_slots)).map(|i| (false, i)))
                .chain(std::iter::once((false, crate::inventory::PURCHASE)))
                .find(|(skill, i)| {
                    let tile = if *skill {
                        Tile::Skill(*i)
                    } else if *i == crate::inventory::PURCHASE {
                        Tile::Next
                    } else {
                        Tile::Item(*i)
                    };
                    self.tile_hover(tile, Some(cursor))
                })
        });
        // Keep the card open when entering it to read or scroll. The small
        // bridge below it covers the gap from the originating HUD tile.
        let hovered = hovered.or_else(|| {
            let (skill, i) = self.tooltip_source?;
            if !skill
                && i != crate::inventory::PURCHASE
                && i >= s.items.len().min(self.allocated_slots)
            {
                return None;
            }
            let (x, y, w, h) = ctx.ui_node_rect(&format!("{PATH}.tooltip"))?;
            (ctx.ui_visible(&format!("{PATH}.tooltip")) == Some(true)
                && cursor.is_some_and(|p| {
                    Rect {
                        x,
                        y,
                        w,
                        h: h + 24.,
                    }
                    .contains(p)
                }))
            .then_some((skill, i))
        });
        hovered
    }

    /// The card's skill or item art, faded in with the card. Whether there is
    /// any.
    fn render_art(
        &mut self,
        ctx: &mut StableClient<'_>,
        s: &Snapshot,
        skill: bool,
        i: usize,
        ink: u8,
        log: &Logger,
    ) -> bool {
        let icon = if skill {
            self.skill_icon(&s.champion, i)
        } else if i == crate::inventory::PURCHASE {
            self.purchase_icon.clone()
        } else {
            self.item_icon(&s.items[i])
        };
        let has_art = icon.is_some();
        let art = (
            self.cache.node(&format!("{PATH}.tooltip.art.icon")),
            Some(self.cache.node(&format!("{PATH}.tooltip.art.png"))),
        );
        self.icon(ctx, art, icon, log);
        self.props(
            ctx,
            "tooltip.art",
            format!("visible: {has_art}; color: #00000000;"),
            log,
        );
        for node in ["tooltip.art.icon", "tooltip.art.png"] {
            self.props(ctx, node, format!("color: #ffffff{ink:02x};"), log);
        }
        has_art
    }

    /// A compact card (an item without text, or the next purchase while it
    /// is unknown) hides the text parts and shows a status mark instead.
    fn show_compact(
        &mut self,
        ctx: &mut StableClient<'_>,
        compact: bool,
        i: usize,
        ink: u8,
        log: &Logger,
    ) {
        for node in [
            "tooltip.rule",
            "tooltip.meta",
            "tooltip.meta_clock",
            "tooltip.meta_range",
            "tooltip.range",
            "tooltip.text",
            "tooltip.key",
            "tooltip.scroll_track",
            "tooltip.scroll_thumb",
        ] {
            self.props(ctx, node, format!("visible: {};", !compact), log);
        }
        self.props(
            ctx,
            "tooltip.status",
            format!(
                "visible: {}; source: \"asset/lt_direct_control/ui/{}\"; color: #ffffff{ink:02x};",
                compact,
                if i == 6 && self.purchase_ready {
                    "ef_check"
                } else {
                    "ef_unavailable"
                }
            ),
            log,
        );
    }

    /// The compact card: its title only, sized to it.
    fn render_compact(
        &mut self,
        ctx: &mut StableClient<'_>,
        i: usize,
        title: &str,
        alpha: u8,
        ink: u8,
        log: &Logger,
    ) {
        self.props(ctx, "tooltip.art", "visible: false;".into(), log);
        let title = if i == crate::inventory::PURCHASE && !self.purchase_ready {
            crate::lang::tr("Purchase information unavailable")
        } else {
            title
        };
        let width = (crate::hud_style::width(title, 20.) + 64.).clamp(160., 529.);
        let (title, lines) = crate::hud_style::wrap(title, 20., width - 64.);
        let height = lines * 26 + 32;
        self.props(ctx,"tooltip",format!("visible: true; x: {}px; y: {}px; width: {width:.2}px; height: {height}px; color: #~1e1e1d{alpha:02x};",tooltip_right(self.view.columns)-width,-8.-height as f32),log);
        self.props(ctx,"tooltip.title",format!("x: 52px; y: 16px; width: {}px; height: {}px; size: 20; line_height: 26; color: #ffffff{ink:02x};",width-64.,height-32),log);
        self.text(ctx, "tooltip.title", title, log);
    }

    /// The card's scrollbar when its text is longer than the card, and the
    /// area where the wheel scrolls it (card and source tile).
    fn render_scrollbar(
        &mut self,
        ctx: &mut StableClient<'_>,
        card: &Card,
        max_scroll: usize,
        log: &Logger,
    ) {
        let Card {
            skill,
            i,
            x,
            width,
            height,
            bottom,
            extra,
            ..
        } = *card;
        for node in ["tooltip.scroll_track", "tooltip.scroll_thumb"] {
            self.props(ctx, node, format!("visible: {};", max_scroll > 0), log);
        }
        if max_scroll > 0 {
            let view = (self.tooltip_layout.page * crate::tooltip_layout::LINE) as f32;
            let thumb = (view * self.tooltip_layout.page as f32
                / (self.tooltip_layout.page + max_scroll) as f32)
                .max(24.);
            let top = 106. + extra;
            let thumb_y =
                top + (view - thumb) * self.tooltip_layout.first as f32 / max_scroll as f32;
            self.props(
                ctx,
                "tooltip.scroll_track",
                format!("x: {}px; y: {top}px; height: {view}px;", width - 10),
                log,
            );
            self.props(
                ctx,
                "tooltip.scroll_thumb",
                format!("x: {}px; y: {thumb_y}px; height: {thumb}px;", width - 10),
                log,
            );
            let tile = if skill {
                format!("skill{i}")
            } else if i == crate::inventory::PURCHASE {
                "next".into()
            } else {
                format!("item{i}")
            };
            if let Some((tx, ty, tw, th)) = ctx.ui_node_rect(&format!("{PATH}.{tile}")) {
                if let Ok(mut area) = TOOLTIP_SCROLL_AREA.lock() {
                    *area = Some((
                        Rect {
                            x: x as f32,
                            y: bottom - height as f32,
                            w: width as f32,
                            h: height as f32,
                        },
                        Rect {
                            x: tx,
                            y: ty,
                            w: tw,
                            h: th,
                        },
                    ));
                }
            }
        }
    }

    /// The rule under the title, the text (fading in) and the key corner.
    fn render_body(&mut self, ctx: &mut StableClient<'_>, card: &Card, body: &str, log: &Logger) {
        let Card {
            skill,
            i,
            width,
            height,
            extra,
            fade,
            ink,
            ..
        } = *card;
        self.props(
            ctx,
            "tooltip.rule",
            format!(
                "y: {}px; color: #ffffff{:02x};",
                98. + extra,
                (59. * fade) as u8
            ),
            log,
        );
        self.props(
            ctx,
            "tooltip.text",
            format!(
                "y: {}px; width: {}px; height: {}px; color: #d6d6d6{ink:02x};",
                106. + extra,
                width - 36,
                height.saturating_sub(122 + extra as usize)
            ),
            log,
        );
        self.text(
            ctx,
            "tooltip.text",
            crate::hud_motion::fade_rich(body, fade),
            log,
        );
        self.text(
            ctx,
            "tooltip.key",
            // The skill's binding, short (`key_cap`); empty while unbound.
            if skill {
                self.view.keys.skills[i].text().into()
            } else {
                String::new()
            },
            log,
        );
        self.props(
            ctx,
            "tooltip.key",
            format!("color: #d6d6d6{:02x};", (107. * fade) as u8),
            log,
        );
    }

    /// The meta line: a skill's cooldown and range, or an item's price, with
    /// its glyph.
    fn meta_text(
        &self,
        s: &Snapshot,
        skill: bool,
        i: usize,
    ) -> (String, Option<String>, &'static str) {
        if skill {
            let spec = self
                .custom_icons
                .as_ref()
                .and_then(|a| a.descriptions.get(&s.champion))
                .or_else(|| crate::tooltips::base_champion(&s.champion));
            let spec = spec.and_then(|root| crate::tooltips::skill_spec(&s.champion, i, root));
            let spec = spec.as_ref();
            let cd = spec
                .and_then(|s| s.get("cooltime"))
                .and_then(serde_json::Value::as_u64);
            let range = spec
                .and_then(|s| s.get("range"))
                .and_then(serde_json::Value::as_u64)
                .filter(|n| *n > 0);
            (
                cd.map_or(String::new(), |n| format!("{:.1}s", n as f32 / 60.)),
                range.map(|n| format!("{}", n / 1000)),
                crate::drawn_glyphs::pixel::RECHARGE,
            )
        } else {
            let price = if i < 6 {
                self.item_spec(&s.items[i])
                    .and_then(|v| v.get("price"))
                    .and_then(serde_json::Value::as_u64)
            } else {
                self.purchase_price
            };
            (price.map_or(String::new(), |n| n.to_string()), None, COIN)
        }
    }

    /// Draws the meta line: glyph, value, and the range with its own glyph.
    fn render_meta(
        &mut self,
        ctx: &mut StableClient<'_>,
        card: &Card,
        meta: String,
        range: Option<String>,
        meta_glyph: &str,
        log: &Logger,
    ) {
        let Card {
            left, extra, fade, ..
        } = *card;
        let show_meta = !meta.is_empty();
        let show_range = range.is_some();
        self.props(
            ctx,
            "tooltip.meta",
            format!(
                "visible: {show_meta}; x: {}px; y: {}px; color: #d6d6d6{:02x};",
                left + 24.,
                61. + extra,
                (117. * fade) as u8
            ),
            log,
        );
        self.text(ctx, "tooltip.meta", meta.clone(), log);
        // The pixel recharge icon at its own size, crisp; the item coin is a
        // 32 px glyph scaled down, smooth.
        let smooth = meta_glyph == COIN;
        self.props(ctx,"tooltip.meta_clock",format!("visible: {show_meta}; x: {left}px; y: {}px; source: \"{meta_glyph}\"; sample_linear: {smooth}; color: #d6d6d6{:02x};",61.+extra,(117.*fade)as u8),log);
        let range_x = left + 24. + crate::hud_style::width(&meta, 20.) + 20.;
        self.props(
            ctx,
            "tooltip.meta_range",
            format!(
                "visible: {show_range}; x: {range_x}px; y: {}px; source: \"{}\"; color: #d6d6d6{:02x};",
                64. + extra,
                crate::drawn_glyphs::pixel::REACH,
                (117. * fade) as u8
            ),
            log,
        );
        self.props(
            ctx,
            "tooltip.range",
            format!(
                "visible: {show_range}; x: {}px; y: {}px; color: #d6d6d6{:02x};",
                range_x + 28.,
                61. + extra,
                (117. * fade) as u8
            ),
            log,
        );
        self.text(ctx, "tooltip.range", range.unwrap_or_default(), log);
    }

    pub(super) fn tooltip(
        &mut self,
        ctx: &mut StableClient<'_>,
        s: &Snapshot,
        cursor: Option<(f32, f32)>,
        tooltip_node: NodeId,
        log: &Logger,
    ) {
        let hovered = self.hovered_tile(ctx, s, cursor);
        let mut notches = TOOLTIP_SCROLL.swap(0, Ordering::Relaxed);
        let Some((skill, i)) = hovered else {
            self.hover = None;
            self.tooltip_source = None;
            self.vis(ctx, tooltip_node, false, log);
            return;
        };
        let key = if skill {
            format!("skill:{}:{i}", s.champion)
        } else if i == crate::inventory::PURCHASE {
            "purchase".into()
        } else {
            format!("item:{}", s.items[i])
        };
        if self.hover.as_ref().is_none_or(|(old, _)| old != &key) {
            self.hover = Some((key.clone(), crate::clock::now()));
            self.tooltip_layout.reset_scroll();
            notches = 0;
        }
        self.tooltip_source = Some((skill, i));
        if key == "purchase" {
            self.tooltip_text
                .insert(key.clone(), self.purchase_tooltip.clone());
        }
        // A game item text arrived since the item texts were stored (they
        // showed "…" while waiting): build them again.
        let revision = crate::native_tooltips::item_revision();
        if self.item_revision != revision {
            self.item_revision = revision;
            self.tooltip_text.retain(|key, _| !key.starts_with("item:"));
        }
        // Native results arrive on the next viewer callback. Refresh eligible
        // skill text even while hovered; item and other champion caches stay put.
        if !self.tooltip_text.contains_key(&key)
            || (skill && crate::native_tooltips::enabled_for(&s.champion))
        {
            let text = if skill {
                let spec = self
                    .custom_icons
                    .as_ref()
                    .and_then(|a| a.descriptions.get(&s.champion))
                    .or_else(|| crate::tooltips::base_champion(&s.champion));
                crate::tooltips::skill(ctx, &s.champion, i, spec)
            } else {
                crate::tooltips::item(ctx, &s.items[i], self.item_spec(&s.items[i]))
            };
            if self.tooltip_text.get(&key) != Some(&text) {
                log.write(&format!(
                    "HUD TOOLTIP key={key} chars={}",
                    text.chars().count()
                ));
                self.tooltip_text.insert(key.clone(), text);
            }
        }
        let mut full = self.tooltip_text[&key].clone();
        // Skill values computed from your current stats, like League; Ctrl
        // shows the game's own "base + percentage" wording.
        if skill && !crate::ui_state::DETAIL_KEY.load(Ordering::Relaxed) {
            if let Some(own) = crate::stats_panel::snapshot().0 {
                full = crate::tooltips::computed(&full, own.values[0], own.values[1]);
            }
        }
        let (raw_title, body) = full.split_once('\n').unwrap_or((&full, ""));
        let body = body.trim();
        // The title's slot letter goes: the key corner names the binding.
        let title = if skill {
            raw_title
                .strip_prefix(&format!("{}   ", crate::tooltips::SKILL_LETTERS[i]))
                .unwrap_or(raw_title)
        } else {
            raw_title
        };
        let fade = self.hover.as_ref().map_or(1., |(_, at)| {
            crate::hud_motion::easing(
                (crate::clock::since(at).as_secs_f32() / 0.117).min(1.),
                true,
            )
        });
        let alpha = (217. * fade).round() as u8;
        let ink = (255. * fade).round() as u8;
        let has_art = self.render_art(ctx, s, skill, i, ink, log);
        let compact = !skill && body.is_empty();
        self.show_compact(ctx, compact, i, ink, log);
        if compact {
            self.render_compact(ctx, i, title, alpha, ink, log);
            return;
        }
        let left = if has_art { 76. } else { 16. };
        // Above the island: skills from its left edge, items and the next
        // purchase from its right edge (1.7.7-dev3).
        let bottom = (1080 - HEIGHT) as f32 - 8.;
        self.tooltip_layout.prepare(
            title,
            body,
            has_art,
            (bottom - crate::tooltip_layout::TOP) as usize,
        );
        self.tooltip_layout.scroll(notches);
        let width = self.tooltip_layout.width;
        let height = self.tooltip_layout.height;
        let title_lines = self.tooltip_layout.title_lines;
        let title = self.tooltip_layout.title.clone();
        let body = self.tooltip_layout.text();
        let extra = self.tooltip_layout.extra as f32;
        let max_scroll = self.tooltip_layout.max();
        let x = if skill {
            crate::hud_draw::ISLAND.0 as i32
        } else {
            tooltip_right(self.view.columns) as i32 - width as i32
        };
        let y = -8 - height as i32;
        self.props(ctx,"tooltip",format!("visible: true; x: {x}px; y: {y}px; width: {width}px; height: {height}px; color: #~1e1e1d{alpha:02x};"),log);
        self.props(ctx,"tooltip.title",format!("x: {left}px; y: 23px; width: {}px; height: {}px; size: 27; line_height: 32; color: #ffffff{ink:02x};",width as f32-34.-left,32.*title_lines as f32),log);
        self.text(ctx, "tooltip.title", title, log);
        self.props(
            ctx,
            "tooltip.rule",
            format!("width: {}px;", width - 32),
            log,
        );
        self.props(ctx, "tooltip.key", format!("x: {}px;", width - 42), log);
        let card = Card {
            skill,
            i,
            x,
            width,
            height,
            bottom,
            left,
            extra,
            fade,
            ink,
        };
        self.render_scrollbar(ctx, &card, max_scroll, log);
        self.render_body(ctx, &card, &body, log);
        let (meta, range, meta_glyph) = self.meta_text(s, skill, i);
        self.render_meta(ctx, &card, meta, range, meta_glyph, log);
    }
    /// The strip's opaque surfaces on screen (clicks there are not
    /// battlefield orders), added to `out`: combat (2 px taller), strip,
    /// tooltip and feedback while shown, then item tiles above the strip.
    pub fn bounds(&self, ctx: &StableClient<'_>, out: &mut Vec<Rect>) {
        if ctx.ui_visible(PATH) != Some(true) || !self.view.shown {
            return;
        }
        // Only the panels block input; the battlefield runs between them.
        let ingame = ctx.ui_node_rect("ingame");
        let dy = crate::hud_draw::slide_offset(self.view.slide);
        let drawn = |r: (f32, f32, f32, f32)| {
            let (x, y, w, h) = crate::hud_draw::screen(ingame, crate::hud_look::slab_bounds(r));
            Rect { x, y: y + dy, w, h }
        };
        if self.view.combat {
            out.push(drawn(crate::hud_draw::island(self.view.columns)));
            if self.view.cheat {
                out.push(drawn(crate::hud_draw::cheat_tab_rect(self.view.columns)));
            }
            // The side panel and its pin while out (a click on it is not an
            // order).
            if self.view.column.panel.open > 0. {
                let (x, y, w, h) = crate::hud_draw::panel_bounds(self.view.columns);
                let (sx, sy, _, _) = crate::hud_draw::screen(ingame, (x, y, 0., 0.));
                out.push(Rect {
                    x: sx,
                    y: sy + dy,
                    w,
                    h,
                });
            }
        }
        if self.view.kda_icon {
            let (x, y, w, h) = crate::hud_look::slab_bounds(crate::hud_draw::TOP_RIGHT);
            out.push(Rect { x, y, w, h });
        }
        if let Some(nodes) = self.nodes.as_ref() {
            let tooltip = self.cache.path(nodes.tooltip);
            if ctx.ui_visible(tooltip) == Some(true) {
                if let Some((x, y, w, h)) = ctx.ui_node_rect(tooltip) {
                    let r = Rect { x, y, w, h };
                    if r.valid() {
                        out.push(r);
                    }
                }
            }
        }
    }
}
