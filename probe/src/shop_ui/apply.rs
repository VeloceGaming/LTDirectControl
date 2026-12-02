//! The shop window each frame: the top bar, the window hint and the per-frame
//! update of every part.
use super::*;
impl ShopUi {
    /// A new match: the window closes and forgets the last match's choices.
    fn reset_for_match(&mut self, match_key: Option<crate::native_timing::MatchKey>) {
        if match_key != self.match_key {
            self.match_key = match_key;
            self.open = false;
            self.sounded_open = false;
            self.root = None;
            self.focus = None;
            self.recipes = RecipeBrowser::default();
            self.choices.clear();
            self.recipe.clear();
            self.into.clear();
            self.names.clear();
            self.bodies.clear();
            self.description = Description::default();
            self.band_first = 0;
            self.drag = None;
            self.undo = None;
        }
    }

    /// Opens or closes the window: P toggles it, Esc and a click outside
    /// close it, and it is shut while you do not control your athlete.
    fn update_open(
        &mut self,
        active: bool,
        shop_edge: bool,
        escape_edge: bool,
        click_outside: bool,
        modal: bool,
        log: &Logger,
    ) {
        if !active {
            self.open = false;
            self.sounded_open = false;
        } else if shop_edge && !modal {
            self.open = !self.open;
        } else if escape_edge && self.open {
            self.open = false;
        } else if click_outside && self.open && !modal {
            self.open = false;
            log.write("SHOP UI closed by a left-click outside it");
        }
    }

    /// Holds the last in-base answer while paused, and tells the rest of the
    /// mod whether the window is up and where it is.
    fn publish_shown(
        &mut self,
        view: &mut Option<shop::View>,
        timing: &crate::native_timing::NativeTiming,
        shown: bool,
    ) {
        // The buyer only asks while the simulation runs: hold the last
        // in-base answer while the match is paused.
        if let Some(v) = view.as_mut() {
            if timing.phase() == Some(crate::native_timing::Phase::Paused) {
                v.in_base = self.last_in_base;
            } else {
                self.last_in_base = v.in_base;
            }
        }
        crate::ui_state::SHOP_OPEN.store(shown, Ordering::Relaxed);
        if let Ok(mut area) = AREA.lock() {
            *area = shown.then_some(Rect {
                x: WINDOW.0,
                y: WINDOW.1,
                w: WINDOW.2,
                h: WINDOW.3,
            });
        }
    }

    /// One click or key from the window's event queue.
    fn handle_event(
        &mut self,
        ctx: &mut StableClient<'_>,
        hud: &HudUi,
        view: &shop::View,
        event: Event,
        log: &Logger,
    ) {
        match event {
            Event::Close => self.open = false,
            Event::Tab(tab) => {
                if self.tab != tab {
                    self.tab = tab;
                    self.scroll = 0.;
                }
            }
            Event::Build(click) => self.build_click(click, view, log),
            Event::Filter(i) => {
                match self.filters.get(i).copied() {
                    Some(None) => self.active.clear(),
                    Some(Some(f)) => {
                        if let Some(at) = self.active.iter().position(|a| *a == f) {
                            self.active.remove(at);
                        } else {
                            self.active.push(f);
                        }
                    }
                    None => {}
                }
                self.scroll = 0.;
            }
            Event::Vanilla => {
                let on = crate::settings::option("shop_vanilla_order") == 1.;
                crate::settings::set_option("shop_vanilla_order", if on { 0. } else { 1. });
            }
            Event::Pause => {
                let on = crate::settings::option("shop_pause") == 1.;
                crate::settings::set_option("shop_pause", if on { 0. } else { 1. });
            }
            Event::QueueBuild => {
                if !view.manual {
                    self.say(tr(
                        "Manual shopping is off: turn it on in Settings › Advanced › General",
                    ));
                } else {
                    let added = shop::SHOP
                        .enqueue_back(&view.live.build, |item| self.choices.get(&item).cloned());
                    log.write(&format!("SHOP UI queue whole build added={added}"));
                    self.say(if added == 0 {
                        tr("The whole build is already queued or owned").to_owned()
                    } else if added == 1 {
                        tr("Queued 1 item from the build").to_owned()
                    } else {
                        trf("Queued {count} items from the build", &[("count", &added)])
                    });
                }
            }
            // Picking from the list or Builds into sets the tree root and
            // focus; clicks inside the tree only move the focus (League).
            Event::Tile(i) => self.pick(self.tiles.get(i).copied().flatten()),
            Event::Rec(i) => self.pick(self.recs.get(i).copied()),
            Event::Slot(i) => self.pick(view.live.owned.get(i).copied()),
            Event::Recipe(i) => {
                if let Some(item) = self.recipe.get(i).copied().flatten() {
                    self.focus = Some(item);
                    if let Some(path) = self.recipes.paths.get(i / RECIPE_COLS) {
                        self.recipes.browsed = path.clone();
                    }
                }
            }
            Event::RecipePage(next) => {
                self.recipes.page = if next {
                    self.recipes.page.saturating_add(1)
                } else {
                    self.recipes.page.saturating_sub(1)
                };
                self.recipes.column = 0;
            }
            Event::RecipeColumns(next) => {
                self.recipes.column = if next {
                    self.recipes.column.saturating_add(1)
                } else {
                    self.recipes.column.saturating_sub(1)
                };
            }
            Event::RecipeAuto => {
                if let Some(root) = self.root {
                    self.choices.remove(&root);
                    self.recipes.browsed.clear();
                    self.recipes.cached = None;
                    self.focus = Some(root);
                    self.say(tr("Automatic cheapest path · applies to new purchases"));
                }
            }
            Event::RecipeUse(row) => {
                if let (Some(root), Some(path)) = (self.root, self.recipes.paths.get(row).cloned())
                {
                    if self.recipes.total() > 1 {
                        self.choices.insert(root, path);
                        self.focus = Some(root);
                        self.say(tr("Chosen path · applies to new purchases"));
                    }
                }
            }
            // Builds into moves up the tree: the clicked item becomes the root.
            Event::Into(i) => {
                if let (Some(focus), Some(target)) = (self.focus, self.into.get(i).copied()) {
                    self.recipes.follow(focus, target);
                    self.root = Some(target);
                    self.focus = Some(target);
                }
            }
            Event::QTile(k) => {
                let item = self
                    .band
                    .get(k)
                    .copied()
                    .flatten()
                    .and_then(|o| view.orders.get(o));
                self.pick(item.map(|o| o.item));
            }
            Event::QRemove => {
                if let Some(o) = self.band_x.take() {
                    self.remove_orders(ctx, hud, view, &[o], log);
                }
            }
            Event::QPrev => self.band_first = self.band_first.saturating_sub(QTILES - 1),
            Event::QNext => self.band_first += QTILES - 1,
            Event::Clear => {
                let all: Vec<usize> = (0..view.orders.len()).collect();
                self.remove_orders(ctx, hud, view, &all, log);
            }
            Event::Undo => self.undo_last(log),
            Event::Buy => {
                if let Some(item) = self.focus {
                    self.buy(view, item, log);
                }
            }
        }
    }

    /// The wheel scrolls the band a tile a notch, or the item list on All.
    fn scroll_by_wheel(
        &mut self,
        ctx: &mut StableClient<'_>,
        notches: i32,
        height: f32,
        cursor: Option<(f32, f32)>,
    ) {
        // The wheel over the band scrolls it a tile a notch.
        if notches != 0 && Self::hovered(ctx, "bottom", cursor) {
            let n = notches.unsigned_abs() as usize;
            self.band_first = if notches > 0 {
                self.band_first.saturating_sub(n)
            } else {
                self.band_first + n
            };
        }
        if self.tab == Tab::All {
            let grid_notches = if Self::hovered(ctx, "grid_view", cursor) {
                notches
            } else {
                0
            };
            self.scroll = (self.scroll - grid_notches as f32 * NOTCH).clamp(0., max_scroll(height));
        }
    }

    /// With nothing picked yet: the build's first item not owned.
    fn pick_default_root(&mut self, view: &shop::View) {
        if self.root.is_none() {
            let first = view
                .live
                .build
                .iter()
                .copied()
                .find(|t| !view.live.owned.contains(t))
                .or(view.live.build.first().copied());
            self.pick(first);
        }
    }

    /// The top bar, the filter column (sliding with the tab) and the open
    /// tab's list.
    fn render_lists(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        entries: &[(Entry, i32, f32)],
        height: f32,
        cursor: Option<(f32, f32)>,
    ) {
        // The filter column slides out on Recommended and My builds (and
        // back in on All items) over 167 ms; the list and the build plan
        // band move with it (1.7.8-dev4).
        let column = self.motion.value(
            "rail",
            if self.tab == Tab::All {
                RAIL_W as f32
            } else {
                0.
            },
            0.167,
        );
        self.rail = column.round() as i32 - RAIL_W;
        self.render_top(ctx, view, cursor);
        self.render_rail(ctx, view, cursor);
        if self.tab != Tab::All {
            self.hide_grid(ctx);
        }
        if self.tab == Tab::Recommended {
            self.render_recommended(ctx, view, hud, cursor);
        } else {
            self.hide_recommended(ctx);
        }
        if self.tab == Tab::All {
            self.render_grid(ctx, view, hud, entries, height, cursor);
        }
    }

    /// The message (with Undo after a removal): fades in over 117 ms, shows
    /// for 2.5 s (with Undo, 4 s), disappears at once.
    fn render_toast(&mut self, ctx: &mut StableClient<'_>) {
        // Message: fades in over 117 ms, shows for 2.5 s (with Undo, 4 s),
        // disappears at once.
        let undo = self
            .undo
            .as_ref()
            .is_some_and(|u| u.at.elapsed() < UNDO_FOR && u.key == self.match_key);
        let shown_for = if undo {
            UNDO_FOR
        } else {
            Duration::from_millis(2500)
        };
        let toast = self
            .toast
            .as_ref()
            .filter(|(_, at, _)| at.elapsed() < shown_for)
            .cloned();
        self.visible(ctx, "toast", toast.is_some());
        let undo = undo && toast.is_some();
        // A removal's message sits just above the band, with Undo at its end;
        // other messages stay under the Buy button.
        let y = if undo { BAND_Y - 44 } else { BUY_Y as i32 + 54 };
        self.props(ctx, "toast", format!("y: {y}px;"));
        self.props(
            ctx,
            "toast.text",
            format!(
                "width: {}px;",
                if undo { TOAST_W - 126 } else { TOAST_W - 26 }
            ),
        );
        self.props(
            ctx,
            "toast_undo",
            format!("visible: {undo}; y: {y}px; text: {{ color: #fdee00ff; }}"),
        );
        self.visible(ctx, "buy_hint", toast.is_none());
        if let Some((t, at, tone)) = toast {
            let fade = hud_motion::easing((at.elapsed().as_secs_f32() / 0.117).min(1.), true);
            let alpha = (242. * fade).round() as u8;
            self.props(ctx, "toast", format!("color: #~1e1e1d{alpha:02x};"));
            self.props(ctx, "toast.bar", format!("color: #{tone};"));
            self.text(ctx, "toast.text", &t);
        }
    }

    /// Per client frame. `active`: battlefield under direct control.
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        ctx: &mut StableClient<'_>,
        keys: Keys,
        active: bool,
        timing: &crate::native_timing::NativeTiming,
        hud: &HudUi,
        log: &Logger,
    ) -> Vec<Rect> {
        let match_key = timing.match_key();
        let shop_edge = keys.shop && !self.previous_shop && keys.focused;
        let escape_edge = keys.raw.0[0x1b] && !self.previous_escape;
        let right_edge = keys.raw.0[2] && !self.previous_right && keys.focused;
        self.previous_shop = keys.shop;
        self.previous_escape = keys.raw.0[0x1b];
        self.previous_right = keys.raw.0[2];
        self.reset_for_match(match_key);
        let modal = crate::ui_state::SETTINGS_OPEN.load(Ordering::Relaxed);
        // A left-click on empty ground (movement input decides).
        let click_outside = crate::ui_state::SHOP_CLOSE.swap(false, Ordering::Relaxed);
        self.update_open(active, shop_edge, escape_edge, click_outside, modal, log);
        let mut view = shop::SHOP.view();
        // The session owns this startup-only claim. Spectator start/Watch/AI
        // handoff discard it, so a late build plan cannot open the shop at the
        // first recall/death after takeover. P remains independent of the claim.
        if active
            && view.as_ref().is_some_and(|v| v.manual && v.planned)
            && timing.claim_startup_shop()
        {
            self.open = true;
            self.tab = Tab::Recommended;
            log.write("SHOP UI opened by itself: build plan complete");
        }
        let shown = self.open && !modal && view.is_some();
        // Opened or closed by the player (P, the button row, Esc, a click
        // outside, the close button or the build plan's first opening),
        // this frame or by a window event last frame.
        if self.open != self.sounded_open {
            self.sounded_open = self.open;
            crate::ui_sound::click();
        }
        // motion: pass
        self.pass.frame();
        // motion: S6
        let s6 = crate::hud_motion_pass::s6_shop_entrance(&mut self.pass, shown);
        self.update_pause(
            timing,
            shown && crate::settings::option("shop_pause") == 1.,
            modal,
            log,
        );
        self.publish_shown(&mut view, timing, shown);
        let Some(mut view) = view.filter(|_| shown) else {
            // Write only on a change (this runs every frame).
            crate::ui_root::hide(ctx, PATH);
            SCROLL.store(0, Ordering::Relaxed);
            return Vec::new();
        };
        // Show the result of queued purchases right away: in base the game
        // makes them one per frame (and only after resuming when paused), so
        // prices, dimming and Buy all use the projected inventory and gold.
        self.paused = timing.phase() == Some(crate::native_timing::Phase::Paused);
        self.real = view.live.clone();
        self.pending.clear();
        if view.manual && view.in_base {
            let (projected, bought) = projected(&view);
            view.live = projected;
            self.pending = bought;
        }
        if !ctx.ui_exists(PATH) {
            if self
                .spawn
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            {
                return Vec::new();
            }
            self.spawn = Some(Instant::now());
            if !self.spawn_window(ctx, log) {
                self.open = false;
                log.write("SHOP UI spawn failed");
                return Vec::new();
            }
            log.write("SHOP UI window spawned");
        }
        if !self.registered {
            self.registered = true;
            self.register(ctx);
        }
        crate::ui_root::show(ctx, PATH);
        crate::hud_motion_pass::write(ctx, &mut self.cache, PATH, s6); // motion: S6
        let cursor = keys.cursor.filter(|_| keys.focused);
        refresh_passive_stats(ctx, hud, &view, log);
        let (entries, height) = layout(&view.cat, &self.active);
        let events = self
            .events
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        // A drag's release can land on a button (Buy, a checkbox, a tile):
        // drop clicks while a tile moves and just after it is let go.
        let dragging = self.drag.is_some_and(|d| d.moving)
            || self
                .drag_ended
                .is_some_and(|t| t.elapsed() < Duration::from_millis(150));
        for event in events.into_iter().filter(|_| !dragging) {
            self.handle_event(ctx, hud, &view, event, log);
        }
        if !self.open {
            ctx.ui_set_visible(PATH, false);
            return Vec::new();
        }
        let notches = SCROLL.swap(0, Ordering::Relaxed);
        self.scroll_by_wheel(ctx, notches, height, cursor);
        self.update_drag(ctx, hud, &view, keys.raw.0[1], cursor, log);
        // Hover shows a tooltip at the cursor; right-click buys the hovered
        // item, or takes a band tile out of the queue.
        let dragging = self.drag.is_some_and(|d| d.moving);
        let hovered = self.hovered_item(ctx, &view, cursor).filter(|_| !dragging);
        if right_edge && !dragging {
            if let Some(o) = self.band_tile(ctx, cursor).and_then(|k| self.band[k]) {
                self.remove_orders(ctx, hud, &view, &[o], log);
            } else if let Some(item) = hovered {
                self.focus = Some(item);
                self.buy(&view, item, log);
            }
        }
        self.pick_default_root(&view);
        self.render_lists(ctx, &view, hud, &entries, height, cursor);
        self.use_hint = None;
        if let (Some(root), Some(focus)) = (self.root, self.focus) {
            self.render_detail(ctx, &view, hud, root, focus, cursor, notches);
        }
        // After the detail: its text tooltip includes Use this path.
        self.render_builds(ctx, &view, hud, cursor, log);
        self.render_bottom(ctx, &view, hud, cursor);
        let note = self.tip_note(ctx, &view, cursor);
        self.render_tip(ctx, &view, hud, hovered, cursor, note);
        self.render_toast(ctx);
        vec![Rect {
            x: WINDOW.0,
            y: WINDOW.1,
            w: WINDOW.2,
            h: WINDOW.3,
        }]
    }

    pub(super) fn render_top(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        cursor: Option<(f32, f32)>,
    ) {
        let steps = self.pending.len();
        let (text, color, icon) = if !view.manual {
            (
                tr("Manual shopping off · the game auto-buys").to_owned(),
                "ff642eff",
                "ef_unavailable",
            )
        } else if view.in_base && steps > 0 && self.paused {
            (
                if steps == 1 {
                    tr("Paused · 1 purchase applies when the match resumes").to_owned()
                } else {
                    trf(
                        "Paused · {count} purchases apply when the match resumes",
                        &[("count", &steps)],
                    )
                },
                "fdee00ff",
                "ef_clock",
            )
        } else if view.in_base && steps > 0 {
            (
                if steps == 1 {
                    tr("In base · buying 1 step…").to_owned()
                } else {
                    trf("In base · buying {count} steps…", &[("count", &steps)])
                },
                "7fd36bff",
                "ef_recall",
            )
        } else if view.in_base {
            (
                tr("In base · purchases happen now").to_owned(),
                "7fd36bff",
                "ef_recall",
            )
        } else {
            (
                tr("Away · purchases wait for your next base visit").to_owned(),
                "cbc9c7ff",
                "ef_clock",
            )
        };
        // Shrunk to fit its pill in a long language.
        let mut size = PILL_SIZE;
        while size > 11. && crate::hud_style::label_width(&text, size) * 1.06 > PILL_TEXT_W - 4. {
            size -= 1.;
        }
        self.text(ctx, "pill_text", &text);
        self.props(ctx, "pill_text", format!("color: #{color}; size: {size};"));
        self.props(
            ctx,
            "pill_icon",
            format!("color: #{color}; source: \"asset/lt_direct_control/ui/{icon}\";"),
        );
        // Gold left after the projected purchases.
        let gold = if steps > 0 {
            format!("{} → {}", number(self.real.gold), number(view.live.gold))
        } else {
            number(view.live.gold)
        };
        self.props(
            ctx,
            "gold",
            format!("size: {};", if steps > 0 { 19 } else { 24 }),
        );
        self.text(ctx, "gold", &gold);
        // The two options: an outlined icon button, its icon yellow when on;
        // hover lightens the outline. Close is outlined the same way.
        for (node, option) in [("pause", "shop_pause"), ("vanilla", "shop_vanilla_order")] {
            let on = crate::settings::option(option) == 1.;
            self.outlined(ctx, node, cursor);
            self.props(
                ctx,
                &format!("{node}.icon"),
                format!("color: #{};", if on { "fdee00ff" } else { "6f6d6bff" }),
            );
        }
        self.outlined(ctx, "close", cursor);
    }
    /// Names for the window's icon-only buttons (header options, filters,
    /// Use this path), shown in the text tooltip.
    pub(super) fn window_hint(
        &self,
        ctx: &StableClient<'_>,
        cursor: Option<(f32, f32)>,
    ) -> Option<String> {
        if Self::hovered(ctx, "pause", cursor) {
            return Some(tr("Pause while open").to_owned());
        }
        if Self::hovered(ctx, "vanilla", cursor) {
            return Some(tr("Vanilla order").to_owned());
        }
        self.filter_hint
            .clone()
            .or_else(|| self.use_hint.map(str::to_owned))
    }
    /// A small outlined button (header): the outline lightens on hover.
    pub(super) fn outlined(
        &mut self,
        ctx: &mut StableClient<'_>,
        node: &str,
        cursor: Option<(f32, f32)>,
    ) {
        let hover = Self::hovered(ctx, node, cursor);
        let back = self.tone(node, hover);
        self.props(
            ctx,
            node,
            format!(
                "btn: {{ back_color: #{back:08x}; color: #{}; stroke: 1; }}",
                if hover { "989694ff" } else { "~4b4a49ff" }
            ),
        );
    }

    /// Wrap to `width` and cut to `lines` with an ellipsis.
    pub(super) fn clip(body: &str, width: f32, lines: usize) -> (String, usize) {
        let (wrapped, n) = crate::hud_style::wrap(body, BODY_SIZE, width);
        if n <= lines {
            return (wrapped, n);
        }
        let mut cut: Vec<&str> = wrapped.lines().take(lines).collect();
        let last = format!("{}…", cut.pop().unwrap_or(""));
        cut.push(&last);
        (cut.join("\n"), lines)
    }
}
