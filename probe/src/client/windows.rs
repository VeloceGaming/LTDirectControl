//! The client's windows each frame: Tab, the HUD strip, the session bar,
//! settings, the shop and the screen effect, the screen areas where a click
//! is not an order, and the pointer.
use super::*;
impl Client {
    /// The HUD strip (with the recall bar), the state plate, the score bar and
    /// the stats panel. Returns the hovered HUD skill.
    fn apply_hud(
        &self,
        ctx: &mut StableClient<'_>,
        observations: &mut ClientObservations,
        frame: &Frame,
        hud_bounds: &mut Vec<camera::Rect>,
    ) -> Option<usize> {
        let Frame {
            keys,
            battlefield,
            controls,
            ref snapshot,
            ref artwork,
            skills,
            chip,
            ..
        } = *frame;
        let mut hovered_skill = None;
        let t = perf::time(perf::Section::Hud);
        // The turret and the side panel hold still while paused.
        observations.hud_ui.paused = self.timing.phase() == Some(native_timing::Phase::Paused);
        observations.hud_ui.apply(
            ctx,
            controls,
            matches!(
                self.timing.phase(),
                Some(native_timing::Phase::Running | native_timing::Phase::Paused)
            ),
            snapshot.as_deref(),
            artwork.as_ref(),
            skills,
            chip,
            keys.cursor.filter(|_| keys.focused),
            keys.left && keys.focused && !keys.emote_capture,
            &self.hud,
            &self.logger,
        );
        if controls
            && keys.focused
            && !keys.emote_capture
            && snapshot.as_ref().is_some_and(|s| s.alive)
        {
            hovered_skill = observations.hud_ui.hovered_skill(ctx, keys.cursor);
        }
        // motion: A2
        write_recall_progress(
            ctx,
            &mut observations.hud_ui,
            self.movement.recalling(),
            controls && snapshot.as_ref().is_some_and(|s| s.alive),
        );
        // The state plate under the game's clock (paused, dead, AI). The
        // worker keeps sampling in AI control, and the frame's snapshot
        // keeps the last values when samples stop; the plate checks
        // freshness in AI control so a stale dead state cannot stick.
        let phase = self.timing.phase();
        let plate_snapshot = if phase == Some(native_timing::Phase::Ai) {
            self.hud.fresh_snapshot(self.movement.hud_identity())
        } else {
            snapshot.clone()
        };
        observations
            .state_plate
            .apply(ctx, phase, plate_snapshot.as_deref(), &self.logger);
        observations.hud_ui.bounds(ctx, hud_bounds);
        observations.score_bar.apply(
            ctx,
            native_adapter::battlefield_full(),
            self.timing.match_key(),
            &self.logger,
        );
        hud_bounds.extend(observations.score_bar.bounds());
        observations.stats_ui.apply(
            ctx,
            battlefield,
            controls,
            keys.stats_panel && keys.focused && !keys.emote_capture,
            &self.logger,
            hud_bounds,
        );
        drop(t);
        hovered_skill
    }

    /// The team panel, while it is open and you play.
    fn apply_team(
        &self,
        ctx: &mut StableClient<'_>,
        observations: &mut ClientObservations,
        keys: platform_input::Keys,
        controls: bool,
        team_open: bool,
    ) {
        let t = perf::time(perf::Section::Team);
        {
            let ClientObservations {
                team_ui, hud_ui, ..
            } = &mut *observations;
            let team_active = controls && keys.focused && team_open;
            let roster = if team_active {
                self.team.snapshot(self.timing.match_key())
            } else {
                Vec::new()
            };
            team_ui.match_key = self.timing.match_key();
            team_ui.apply(
                ctx,
                team_active,
                &roster,
                self.movement.selected(),
                hud_ui,
                &self.logger,
            );
        }
        drop(t);
    }

    /// The session bar (its swap closes on Escape, its gear opens settings)
    /// and the settings window (a changed camera lock reaches the camera).
    /// Returns your team's players, read once for the strip and the audit.
    fn apply_session_and_settings(
        &self,
        ctx: &mut StableClient<'_>,
        observations: &mut ClientObservations,
        keys: platform_input::Keys,
        hud_bounds: &mut Vec<camera::Rect>,
    ) -> Vec<crate::own_selection::PlayerIdentity> {
        let t = perf::time(perf::Section::Session);
        // One read of your team's players for the strip and the audit.
        let own_players = self.movement.own_players();
        observations.session_ui.apply(
            ctx,
            &self.timing,
            &own_players,
            self.movement.selected(),
            &self.camera,
            &self.settings,
            keys.cursor.filter(|_| keys.focused),
            keys.left && keys.focused && !keys.emote_capture,
            &self.logger,
            hud_bounds,
        );
        if keys.raw.0[0x1b] {
            observations.session_ui.close_swap();
        }
        if observations.session_ui.take_settings() {
            observations
                .settings_ui
                .open(&self.timing, &self.settings, keys, &self.logger);
            self.movement.clear_commands();
            self.abilities.clear_commands();
        }
        drop(t);
        let t = perf::time(perf::Section::Settings);
        let camera_lock_before = self.settings.number("camera_lock");
        hud_bounds.extend(observations.settings_ui.apply(
            ctx,
            &self.timing,
            &self.settings,
            keys,
            &self.logger,
        ));
        let camera_lock_after = self.settings.number("camera_lock");
        if camera_lock_before != camera_lock_after {
            self.camera.set_locked(camera_lock_after == 1.);
        }
        drop(t);
        own_players
    }

    /// The shop, open from champion lock until control returns to the AI.
    fn apply_shop(
        &self,
        ctx: &mut StableClient<'_>,
        observations: &mut ClientObservations,
        keys: platform_input::Keys,
        battlefield: bool,
        snapshot: &Option<std::sync::Arc<player_hud::Snapshot>>,
        hud_bounds: &mut Vec<camera::Rect>,
    ) {
        let t = perf::time(perf::Section::Shop);
        {
            let ClientObservations {
                shop_ui, hud_ui, ..
            } = &mut *observations;
            if hud_ui.take_shop_click() {
                shop_ui.toggle();
            }
            // Open from champion lock (incl. the Start-control wait, to
            // buy starting items) until control returns to the AI.
            let shop_active = battlefield
                && self.movement.hud_identity().is_some()
                && matches!(
                    self.timing.phase(),
                    Some(
                        native_timing::Phase::Ready
                            | native_timing::Phase::Running
                            | native_timing::Phase::Paused
                    )
                );
            // Caught here so one failing frame closes the shop instead of
            // freezing it on screen with the rest of the interface.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // My builds: what the champion holds (last-match card),
                // its side, and the result screen (win–loss record).
                let side = shop_active
                    .then(|| self.movement.own_players().first().map(|p| p.side))
                    .flatten();
                shop_ui.observe(ctx, snapshot.as_deref(), shop_active, side, &self.logger);
                shop_ui.apply(ctx, keys, shop_active, &self.timing, hud_ui, &self.logger)
            })) {
                Ok(bounds) => hud_bounds.extend(bounds),
                Err(_) => shop_ui.recover(ctx, &self.timing, &self.logger),
            }
        }
        drop(t);
    }

    /// Emotes (which may capture the keys), pings, the screen effect and the
    /// interface sounds.
    fn apply_effects(
        &self,
        ctx: &mut StableClient<'_>,
        observations: &mut ClientObservations,
        frame: &mut Frame,
        hud_bounds: &mut Vec<camera::Rect>,
    ) {
        let Frame {
            keys,
            battlefield,
            controls,
            running,
            dt_micros,
            ref snapshot,
            ..
        } = *frame;
        let t = perf::time(perf::Section::Effect);
        let mut emote_keys = keys;
        let mut emote_context = self.emote_context(keys, battlefield, running);
        emote_context.alive &= snapshot.as_ref().is_none_or(|s| s.alive);
        observations.emotes.input(&mut emote_keys, emote_context);
        frame.keys.emote_capture = emote_keys.emote_capture;
        observations.emotes.apply(
            ctx,
            &self.camera,
            self.movement.cosmetic_anchor().and_then(|a| a.position),
            controls
                && battlefield
                && keys.focused
                && !ui_state::SETTINGS_OPEN.load(Ordering::Relaxed)
                && !ui_state::SHOP_OPEN.load(Ordering::Relaxed),
            emotes::Config::from_values(&settings::current_shared()),
            &self.logger,
        );
        let ping_keys = &mut frame.keys;
        hud_bounds.extend(self.ping_frame(ctx, observations, ping_keys, battlefield));
        observations.screen_effect.update(
            self.settings.low_health(),
            controls && battlefield,
            snapshot.as_deref(),
            dt_micros,
        );
        observations.screen_effect.apply(&self.camera, &self.logger);
        observations.sounds.flush(
            ctx,
            ui_sound::Config::from_values(&settings::current_shared()),
            snapshot.as_ref().is_some_and(|s| s.alive),
            &self.logger,
        );
        drop(t);
    }

    /// The result audit, and while you choose your athlete the windows built
    /// ahead of their first use.
    fn audit_and_prespawn(
        &self,
        ctx: &mut StableClient<'_>,
        observations: &mut ClientObservations,
        battlefield: bool,
        own_players: &[crate::own_selection::PlayerIdentity],
    ) {
        let _t = perf::time(perf::Section::Audit);
        let last_player = self.hud.snapshot(self.movement.hud_identity());
        let own_athletes = own_players.iter().map(|p| p.athlete).collect::<Vec<_>>();
        observations.result_audit.update(
            ctx,
            self.timing.match_key(),
            self.timing.generation(),
            battlefield,
            last_player.as_deref(),
            &own_athletes,
            &self.logger,
        );
        drop(_t);
        // While you choose your athlete: windows built ahead of their
        // first use (prewarm.rs). After the HUD strip exists, which it
        // does in Ready (`phase` is None while Loading).
        if battlefield
            && self.timing.phase() == Some(native_timing::Phase::Ready)
            && ctx.ui_exists(player_hud::PATH)
        {
            let ClientObservations {
                prespawn,
                stats_ui,
                state_plate,
                team_ui,
                shop_ui,
                settings_ui,
                emotes,
                pings,
                ..
            } = &mut *observations;
            prespawn.step(
                ctx,
                &mut [
                    stats_ui,
                    state_plate,
                    team_ui,
                    shop_ui,
                    settings_ui,
                    emotes,
                    pings,
                ],
                &self.logger,
            );
        }
    }

    /// All native UI this mod owns: Tab, HUD strip, session buttons, settings,
    /// shop, screen effect and the result audit. Returns the screen areas they
    /// cover (clicks there are not battlefield orders) and the hovered HUD skill.
    pub(super) fn apply_windows(
        &self,
        ctx: &mut StableClient<'_>,
        frame: &mut Frame,
        hud_bounds: &mut Vec<camera::Rect>,
    ) -> Option<usize> {
        let Frame {
            keys,
            battlefield,
            controls,
            ref snapshot,
            ..
        } = *frame;
        let mut hovered_skill = None;
        if let Ok(mut observations) = self.observations.lock() {
            let team_open = keys.team_info || observations.session_ui.team_open();
            let t = perf::time(perf::Section::Info);
            observations.info.apply(
                ctx,
                self.timing.client_controls(None),
                keys.focused,
                false, // The styled Tab panel owns visibility during direct control.
                &self.logger,
            );
            drop(t);
            hovered_skill = self.apply_hud(ctx, &mut observations, frame, hud_bounds);
            self.apply_team(ctx, &mut observations, keys, controls, team_open);
            let own_players =
                self.apply_session_and_settings(ctx, &mut observations, keys, hud_bounds);
            self.apply_shop(
                ctx,
                &mut observations,
                keys,
                battlefield,
                snapshot,
                hud_bounds,
            );
            self.apply_effects(ctx, &mut observations, frame, hud_bounds);
            self.audit_and_prespawn(ctx, &mut observations, battlefield, &own_players);
        }
        hovered_skill
    }
    /// Tell the camera which screen areas are UI, so clicks there are not orders.
    pub(super) fn block_native_ui(&self, ctx: &StableClient<'_>, hud_bounds: &[camera::Rect]) {
        BLOCKED.with(|lists| self.block_native_ui_into(ctx, hud_bounds, &mut lists.borrow_mut()));
    }
    pub(super) fn block_native_ui_into(
        &self,
        ctx: &StableClient<'_>,
        hud_bounds: &[camera::Rect],
        (blocked, command_blocked): &mut (Vec<camera::Rect>, Vec<camera::Rect>),
    ) {
        // Read native UI geometry, respecting ancestor visibility. The native
        // renderer's minimap is separately excluded by CameraFrame.
        blocked.clear();
        blocked.extend_from_slice(hud_bounds);
        command_blocked.clear();
        command_blocked.extend_from_slice(hud_bounds);
        // The game's top bar is a compact panel over the full battlefield
        // (`score_bar`, in `hud_bounds`); its full width blocks otherwise.
        let header = (!native_adapter::battlefield_full()).then_some("ingame.header");
        for path in header.into_iter().chain([
            "ingame.player_info",
            "ingame.wide_data.camera_buttons",
            "ingame.wide_bottom",
            "ingame.center_data.camera_buttons",
            "ingame.option_buttons",
            "ingame.speed_buttons",
            "ingame.strategy_info",
            "ingame.player_detail",
        ]) {
            let visible = ctx.ui_visible(path) == Some(true)
                && path
                    .match_indices('.')
                    .all(|(end, _)| ctx.ui_visible(&path[..end]) != Some(false));
            if visible {
                if let Some((x, y, w, h)) = ctx.ui_node_rect(path) {
                    let rect = camera::Rect { x, y, w, h };
                    if rect.valid() {
                        blocked.push(rect);
                        if path != "ingame.player_info" {
                            command_blocked.push(rect);
                        }
                    }
                }
            }
        }
        self.camera.set_blocked(blocked);
        self.camera.set_command_blocked(command_blocked);
    }
    /// Hover target, sprite outlines and the cursor shape.
    pub(super) fn update_pointer(
        &self,
        keys: platform_input::Keys,
        battlefield: bool,
        controls: bool,
        gameplay_active: bool,
        snapshot: Option<&player_hud::Snapshot>,
        hovered_skill: Option<usize>,
    ) {
        self.abilities.set_hud_hover(hovered_skill);
        store_cursor(keys.cursor);
        let hover_timer = perf::time(perf::Section::Hover);
        let (hover, attack) = self.movement.refresh_hover(
            &self.camera,
            self.native_enabled
                && gameplay_active
                && battlefield
                && keys.focused
                && !keys.emote_capture,
            self.abilities.hover_target(keys.alt),
        );
        let outline_enabled = self.settings.number("hover_outline") == 1.;
        native_adapter::set_outline_targets(
            hover.filter(|_| outline_enabled),
            attack.filter(|_| outline_enabled),
            self.movement
                .attack_click_feedback()
                .filter(|_| outline_enabled),
        );
        drop(hover_timer);
        let cursor_timer = perf::time(perf::Section::Cursor);
        // The reason is diagnostic only (0.65 cursor trace).
        let cursor_style = (|| {
            if !(self.native_enabled && battlefield && controls) {
                return Err("not_controlling");
            }
            if !keys.focused {
                return Err("unfocused");
            }
            let point = keys.cursor.ok_or("no_cursor_point")?;
            let frame = self.camera.frame().ok_or("no_camera_frame")?;
            // An armed ping (1.7.1-dev15): its ring wherever the click pings,
            // the minimap too; the on-target ring over a unit it names.
            if let Some(target) = crate::pings::armed_cursor() {
                return Ok(if target {
                    cursor::Style::PingTarget
                } else {
                    cursor::Style::Ping
                });
            }
            if self.camera.command_blocked(point) {
                return Err("over_hud_or_minimap");
            }
            if frame.unproject(point).is_none() {
                return Err("off_battlefield");
            }
            let playable = gameplay_active && snapshot.as_ref().is_some_and(|s| s.alive);
            Ok(cursor::Style::choose(
                keys.champion_only,
                playable && self.movement.attack_move_armed(),
                playable && self.movement.cursor_enemy().is_some(),
                playable
                    .then(|| self.abilities.cursor_feedback(keys.alt))
                    .flatten(),
            ))
        })();
        // Debounced save of changed settings, once per frame.
        self.settings.flush(false, &self.logger);
        self.cursor.update(cursor_style, keys.cursor, &self.logger);
        drop(cursor_timer);
    }
}
