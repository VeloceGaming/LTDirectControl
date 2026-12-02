//! The HUD each frame: spawning the window, loading its art and applying the
//! sample to every node.
use super::*;
impl HudUi {
    pub(super) fn load_icons(&mut self, log: &Logger) {
        if self.custom_icons.is_none() {
            let icons = hud_icons::enabled_assets();
            log.write(&format!(
                "PLAYER HUD enabled custom PNG champions={} overridden item tags={}",
                icons.champions.len(),
                icons.item_tags.len()
            ));
            self.custom_icons = Some(icons);
        }
    }
    pub(super) fn refresh_assets(
        &mut self,
        ctx: &StableClient<'_>,
        snapshot: &Snapshot,
        hud: &PlayerHud,
        log: &Logger,
    ) {
        self.load_icons(log);
        let identity = (snapshot.key, snapshot.player);
        if self.item_identity != Some(identity) {
            self.item_identity = Some(identity);
            self.inventory_count = None;
            self.live_items.clear();
            self.registered_items = None;
            self.tooltip_text.clear();
            self.purchase_inputs = None;
            self.item_read = None;
        }
        if let Some(items) = hud.item_metadata(snapshot.key) {
            if self
                .registered_items
                .as_ref()
                .is_none_or(|old| !Arc::ptr_eq(old, &items))
            {
                self.live_items = (*items).clone();
                self.tooltip_text.clear();
                self.purchase_inputs = None;
                self.registered_items = Some(items);
                log.write(&format!(
                    "PLAYER HUD effective registered metadata count={}",
                    self.live_items.len()
                ));
            }
            return;
        }
        let missing = snapshot
            .items
            .iter()
            .chain(snapshot.build.iter().flatten())
            .any(|key| !self.live_items.contains_key(key));
        if self
            .item_read
            .is_some_and(|at| !missing || crate::clock::since(at) < Duration::from_secs(2))
        {
            return;
        }
        self.item_read = Some(crate::clock::now());
        let table = ctx
            .setting_get_json(SettingTargetV1::ItemSetting, "")
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        if let Some(table) = table.and_then(|v| v.as_object().cloned()) {
            let mut entries = HashMap::new();
            for (name, mut spec) in table {
                if !spec.is_object() {
                    continue;
                }
                spec["name"] = name.clone().into();
                if let Some(key) = spec.get("key").and_then(serde_json::Value::as_str) {
                    entries.insert(key.to_owned(), spec.clone());
                }
                entries.insert(name, spec);
            }
            if entries != self.live_items {
                self.tooltip_text.clear();
                self.purchase_inputs = None;
                log.write(&format!(
                    "PLAYER HUD active item metadata aliases={}",
                    entries.len()
                ));
            }
            self.live_items = entries;
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        ctx: &mut StableClient<'_>,
        active: bool,
        playing: bool,
        snapshot: Option<&Snapshot>,
        artwork: Option<&Artwork>,
        skills: HudSkills,
        chip: Option<crate::hud_draw::Chip>,
        cursor: Option<(f32, f32)>,
        pressed: bool,
        hud: &PlayerHud,
        log: &Logger,
    ) {
        // The node table lives outside `self` while the frame writes.
        let mut nodes = self
            .nodes
            .take()
            .unwrap_or_else(|| Nodes::new(&mut self.cache));
        let frame = Frame {
            active,
            playing,
            snapshot,
            artwork,
            skills,
            chip,
            cursor,
            pressed,
        };
        self.apply_with(ctx, &mut nodes, frame, hud, log);
        self.nodes = Some(nodes);
    }
    /// Motion state: reset for a new athlete; the death dim (B6) and the
    /// stats hairline (D1).
    fn update_motion(&mut self, snapshot: Option<&Snapshot>, playing: bool) {
        let shown = snapshot.filter(|_| playing);
        if let Some(s) = shown {
            if self.motion_identity != Some((s.key, s.player)) {
                self.motion.reset();
                self.pass.reset(); // motion: pass
                self.cooldown_peak = [0; 3];
                self.cooling = [false; 3];
                self.ready_at = [None; 3];
                self.motion_identity = Some((s.key, s.player));
            }
        }
        // motion: B6
        self.view.veils =
            pass::b6_death_dim(&mut self.pass, shown.map(|s| s.alive), playing).view();
        // motion: D1
        self.view.hairline =
            pass::d1_stats_hairline(&mut self.pass, shown.map(|s| s.kda.0), playing).view();
    }

    /// The shop button: hover tint over 100 ms; a press-and-release opens
    /// the shop.
    fn update_shop_button(&mut self, playing: bool, cursor: Option<(f32, f32)>, pressed: bool) {
        // Shop button: hover tint over 100 ms; a press-and-release opens the shop.
        let shop_hover = playing
            && cursor.is_some_and(|p| {
                self.root_rect.is_some_and(|(rx, ry, rw, rh)| {
                    let (x, y, w, h) = crate::hud_draw::shop_hit(self.view.columns);
                    let (sx, sy) = (rw / WIDTH as f32, rh / HEIGHT as f32);
                    Rect {
                        x: rx + x * sx,
                        y: ry + y * sy,
                        w: w * sx,
                        h: h * sy,
                    }
                    .contains(p)
                })
            });
        if shop_hover && self.shop_pressed && !pressed {
            self.shop_click = true;
        }
        self.shop_pressed = pressed && (shop_hover || self.shop_pressed);
        let tint = self.motion.tonal("shop_hover", f32::from(shop_hover), 0.1);
        let back = crate::hud_motion::color_rgba(
            crate::ui_theme::tone(0x3a38_3700),
            crate::ui_theme::tone(0x3a38_37ff),
            tint,
        );
        self.view.shop_hit.1 = back;
    }

    /// K/D/A, CS, gold (rolling, B2) and level (lifting, B4), and the
    /// experience strip by this match's curve.
    fn render_stats(&mut self, ctx: &mut StableClient<'_>, s: &Snapshot, log: &Logger) {
        // motion: B2 (restore `s.gold`)
        let gold = pass::b2_gold_roll(&mut self.pass, s.gold);
        let v = &mut self.view;
        for (label, value) in [
            (&mut v.kills, s.kda.0),
            (&mut v.deaths, s.kda.1),
            (&mut v.assists, s.kda.2),
            (&mut v.cs, s.cs),
            (&mut v.gold, gold),
            (&mut v.level, s.level),
        ] {
            label.put(format_args!("{value}"));
        }
        // motion: B4
        self.view.level.color = pass::b4_level_lift(&mut self.pass, s.level, 0xffffffff);
        // The experience strip: the curve as this match has it.
        if self.exp_table.as_ref().is_none_or(|(k, _)| *k != s.key) {
            let json =
                ctx.setting_get_json(mod_api_stable::SettingTargetV1::GameSetting, "need_exp");
            let table = json.as_deref().and_then(crate::hud_exp::table);
            log.write(&format!(
                "EXP TABLE need_exp={json:?} levels={}",
                table.as_ref().map_or(0, |t| t.len() + 1)
            ));
            self.exp_table = Some((s.key, table));
        }
        self.view.exp = self
            .exp_table
            .as_ref()
            .and_then(|(_, t)| t.as_deref())
            .zip(crate::hud_exp::total(Some((s.key, s.player))))
            .and_then(|(t, total)| crate::hud_exp::share(total, s.level, t));
    }

    /// Health with its damage trail (B1) and ticks, or the respawn timer
    /// while dead.
    fn render_health(&mut self, s: &Snapshot) {
        let v = &mut self.view;
        v.hourglass = !s.alive;
        v.respawn.shown = !s.alive;
        match (s.alive, s.respawn) {
            (false, respawn) if respawn > 0 => {
                v.respawn.put(format_args!("{}", respawn.div_ceil(60)))
            }
            (false, _) => v.respawn.set("—"),
            _ => v.respawn.set(""),
        }
        v.hp_current.shown = s.alive;
        v.hp_max.shown = s.alive;
        match s.hp {
            Some((hp, max)) => {
                v.hp_current.put(format_args!("{hp}"));
                v.hp_max.put(format_args!(" / {max}"));
            }
            None => {
                v.hp_current.set("—");
                v.hp_max.set(" / —");
            }
        }
        let health_fill = self.motion.value("hp", hp_percent(s), 0.2);
        let health_fill = if s.alive { health_fill } else { 0. };
        self.view.health.2 = (hundredths(health_fill), 0x2e7d46ff);
        let trail = self.motion.value("hp_trail", hp_percent(s), 0.5);
        let trail = if s.alive { trail } else { 0. };
        // motion: B1 (restore the trail colour as 0xefe6cfff)
        let trail_color = pass::b1_damage_chunk(&mut self.pass, hp_percent(s), 0xefe6cfff);
        self.view.health.1 = (hundredths(trail), trail_color);
        self.health_ticks(s.hp.filter(|_| s.alive).map(|(_, max)| max));
    }

    pub(super) fn apply_with(
        &mut self,
        ctx: &mut StableClient<'_>,
        n: &mut Nodes,
        f: Frame<'_>,
        hud: &PlayerHud,
        log: &Logger,
    ) {
        let Frame {
            active,
            playing,
            snapshot,
            artwork,
            skills,
            chip,
            cursor,
            pressed,
        } = f;
        if let Ok(mut area) = TOOLTIP_SCROLL_AREA.lock() {
            *area = None;
        }
        self.root_rect = None;
        // Drawn only once the root shows this frame (it may be missing:
        // removed for a rebuild, its spawn not due yet).
        self.view.shown = false;
        self.view.slide = self.presence.step(active && !crate::ui_root::hidden());
        if !active && !self.presence.away() && !crate::ui_root::hidden() && ctx.ui_exists(PATH) {
            // Handed back: the last frame's panels slide away, then hide.
            self.slide_root(ctx);
            self.view.shown = true;
            self.root_rect = ctx.ui_node_rect(PATH);
            self.hover = None;
            self.pid(ctx, n.tooltip, "visible: false;", log);
            return;
        }
        if !active || crate::ui_root::hidden() {
            if !active {
                self.hover = None;
                self.tooltip_source = None;
                TOOLTIP_SCROLL.store(0, Ordering::Relaxed);
                self.motion.reset();
                self.pass.reset(); // motion: pass
                self.motion_identity = None;
                self.spawn_attempted = None;
            }
            // Write only on a change (this runs every frame).
            crate::ui_root::hide(ctx, PATH);
            if !active {
                return;
            }
        }
        if !self.ensure_spawned(ctx, log) {
            return;
        }
        // A fresh spawn resets the view: keep the slide's place.
        self.view.slide = self.presence.eased();
        crate::ui_root::show(ctx, PATH);
        self.view.shown = !crate::ui_root::hidden();
        self.slide_root(ctx);
        self.root_rect = ctx.ui_node_rect(PATH);
        let drawn = crate::hud_draw::origin(ctx.ui_node_rect("ingame"));
        crate::draw_list::check_origin(
            "HUD strip",
            drawn,
            self.root_rect,
            &mut self.origin_checked,
            log,
        );
        self.playing = playing;
        self.pass.frame(); // motion: pass
                           // motion: B6, D1
        self.update_motion(snapshot, playing);
        let blank = self.purchase_blank;
        for (k, id) in n.shown_while_playing.iter().enumerate() {
            let node = crate::hud_nodes::SHOWN_WHILE_PLAYING[k];
            self.vis(ctx, *id, playing && !(blank && node == "next"), log);
        }
        self.view.shown_while_playing(playing, blank);
        // The cooldown cheat changes the real match: its tab shows on the
        // island while it is on (`hud_draw::cheat_tab`).
        self.view.cheat = playing && crate::cheats::shown().is_some();
        self.update_shop_button(playing, cursor, pressed);
        if !playing {
            self.hover = None;
            self.tooltip_source = None;
            TOOLTIP_SCROLL.store(0, Ordering::Relaxed);
            n.grow_items(&mut self.cache, self.allocated_slots);
            self.view.grow_items(self.allocated_slots);
            for i in 0..self.allocated_slots {
                self.vis(ctx, n.items[i].root, false, log);
                self.view.items[i].shown = false;
            }
            self.health_ticks(None);
            self.purchase_inputs = None;
            for id in n.hidden_while_watching {
                self.vis(ctx, id, false, log);
            }
            self.view.hidden_while_watching();
            self.hide_column(ctx, log);
            return;
        }
        self.view.chip = chip;
        for slash in &mut self.view.slash {
            slash.set("/");
        }
        let Some(s) = snapshot else {
            self.no_sample(ctx, n, artwork, log);
            return;
        };
        self.refresh_assets(ctx, s, hud, log);
        let count = crate::inventory::slots(
            s.build.as_ref().map(Vec::len),
            s.items.len(),
            self.inventory_count,
        );
        self.inventory_layout(ctx, n, count, Some((s.key, s.player)), log);
        self.render_stats(ctx, s, log);
        self.purchase(ctx, Some(s), log);
        self.purchase_motion(ctx, n, (s.alive, cursor, pressed), log);
        for id in [n.purchase_coin, n.purchase_check] {
            // motion: A1 (restore one `color: #fdee00ff` for both and the coin)
            let color = pass::a1_purchase_breathe(&mut self.pass, self.purchase_ready, 0xfdee00ff);
            self.pk(ctx, id, S1, (color,), color_source, log);
        }
        self.render_health(s);
        for (i, unlock_level) in UNLOCK_LEVELS.into_iter().enumerate() {
            self.skill_slot(
                ctx,
                &n.skills[i],
                i,
                unlock_level,
                s,
                skills,
                cursor,
                pressed,
                log,
            );
        }
        for i in 0..count {
            let icon = s.items.get(i).and_then(|key| self.item_icon(key));
            let unknown = s.items.get(i).is_some() && icon.is_none();
            self.icon(ctx, (n.items[i].icon, None), icon, log);
            self.view.items[i].unknown = unknown;
        }
        for i in (0..count).chain(std::iter::once(crate::inventory::PURCHASE)) {
            self.item_tile(ctx, n, i, s, cursor, pressed, log);
        }
        self.tooltip(ctx, s, cursor, n.tooltip, log);
    }
    /// The root follows the panels' slide, carrying the tree's icons with
    /// the drawn tiles (written only on a change).
    pub(super) fn slide_root(&mut self, ctx: &mut StableClient<'_>) {
        let y = crate::hud_draw::slide_offset(self.view.slide);
        crate::hud_look::set_bottom_slide(y);
        if self.root_y != Some(y) && ctx.ui_set_properties(PATH, &format!("y: {y}px;")) {
            self.root_y = Some(y);
        }
    }
    /// Spawn the strip if it is missing; false while it does not exist.
    /// One try a second.
    pub fn ensure_spawned(&mut self, ctx: &mut StableClient<'_>, log: &Logger) -> bool {
        if ctx.ui_exists(PATH) {
            return true;
        }
        if self
            .spawn_attempted
            .is_some_and(|t| crate::clock::since(t) < Duration::from_secs(1))
        {
            return false;
        }
        self.spawn_attempted = Some(crate::clock::now());
        self.root_y = None;
        self.cache.clear();
        self.icons_shown.clear();
        self.allocated_slots = 6;
        self.view.reset(6);
        self.purchase_inputs = None;
        self.failed = false;
        let spawned = ctx.ui_spawn_source("ingame", &crate::ui_theme::themed(&template()));
        log.write(&format!(
            "PLAYER HUD spawn={spawned} exists={}",
            ctx.ui_exists(PATH)
        ));
        spawned && ctx.ui_exists(PATH)
    }
    /// Control has started, before the first sample of your athlete.
    pub(super) fn no_sample(
        &mut self,
        ctx: &mut StableClient<'_>,
        n: &mut Nodes,
        artwork: Option<&Artwork>,
        log: &Logger,
    ) {
        if artwork.is_some() {
            self.load_icons(log);
        }
        let v = &mut self.view;
        for label in [
            &mut v.kills,
            &mut v.deaths,
            &mut v.assists,
            &mut v.cs,
            &mut v.gold,
            &mut v.level,
        ] {
            label.set("—");
        }
        v.respawn.set("");
        v.hp_current.set("—");
        v.hp_max.set(" / —");
        v.hourglass = false;
        v.hp_current.shown = true;
        v.hp_max.shown = true;
        self.purchase(ctx, None, log);
        self.view.health.1 .0 = 0.;
        self.view.health.2 .0 = 0.;
        self.health_ticks(None);
        for i in 0..3 {
            let k = &n.skills[i];
            self.skill_feedback(i, None, 0., ChargeDisplay::Hidden);
            let icon = artwork.and_then(|a| self.skill_icon(&a.champion, i));
            self.icon(ctx, (k.icon, Some(k.png)), icon, log);
            let v = &mut self.view.skills[i];
            // The shade keeps its height.
            v.shade.0 = true;
            v.shade.2 = 0x00000088;
            v.cooldown.set("--");
            v.uses.set("");
            v.lock = false;
            v.border = 0x555555ff;
        }
        let retained = artwork
            .filter(|a| self.item_identity == Some(a.identity))
            .and(self.inventory_count);
        let count = crate::inventory::slots(None, artwork.map_or(0, |a| a.items.len()), retained);
        self.inventory_layout(ctx, n, count, artwork.map(|a| a.identity), log);
        for i in 0..count {
            let icon = artwork
                .filter(|a| self.item_identity == Some(a.identity))
                .and_then(|a| a.items.get(i))
                .and_then(|key| self.item_icon(key));
            self.icon(ctx, (n.items[i].icon, None), icon, log);
            self.view.items[i].unknown = false;
        }
        self.pid(ctx, n.tooltip, "visible: false;", log);
    }
}
