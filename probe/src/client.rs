//! The SDK client extension: runs on the client thread every frame (input,
//! session controls, HUD, Tab, settings, shop, cursor and battlefield drawing).
use super::*;

#[derive(Default)]
pub(crate) struct ClientObservations {
    pub(crate) elapsed_micros: u64,
    pub(crate) last_sample_micros: u64,
    pub(crate) scene: String,
    pub(crate) timer: Option<String>,
    pub(crate) playback_states: String,
    pub(crate) info: team_info::TeamInfo,
    pub(crate) hud_ui: player_hud::HudUi,
    pub(crate) state_plate: player_hud::StatePlate,
    /// The top score panel over the full battlefield (1.7.7-dev3).
    pub(crate) score_bar: score_bar::ScoreBar,
    pub(crate) targeting: platform_input::ChampionOnlyToggle,
    pub(crate) session_ui: session_ui::SessionUi,
    pub(crate) settings_ui: settings_ui::SettingsUi,
    pub(crate) shop_ui: shop_ui::ShopUi,
    pub(crate) stats_ui: stats_ui::StatsUi,
    pub(crate) result_audit: result_audit::ResultAudit,
    pub(crate) team_ui: team_status::TeamUi,
    pub(crate) early_input: Option<(u64, platform_input::Keys)>,
    pub(crate) screen_effect: screen_effect::Effect,
    pub(crate) ai_handback: ai_handback::AiHandback,
    pub(crate) emotes: emotes::Emotes,
    pub(crate) pings: pings::Pings,
    pub(crate) sounds: ui_sound::Sounds,
    pub(crate) language: lang::Probe,
    /// Windows built hidden before the match (1.6.0, prewarm.rs).
    pub(crate) prespawn: crate::prewarm::Schedule,
}

pub(crate) struct Client {
    pub(crate) logger: Arc<Logger>,
    pub(crate) observations: Mutex<ClientObservations>,
    pub(crate) timing: Arc<native_timing::NativeTiming>,
    pub(crate) movement: Arc<movement::Movement>,
    pub(crate) camera: Arc<camera::CameraControl>,
    pub(crate) cursor: cursor::Cursor,
    pub(crate) settings: Arc<settings::Settings>,
    pub(crate) abilities: Arc<abilities::Abilities>,
    pub(crate) hud: Arc<player_hud::PlayerHud>,
    pub(crate) team: Arc<team_status::TeamStatus>,
    pub(crate) native_enabled: bool,
    pub(crate) install_attempted: AtomicBool,
    pub(crate) management_seen: AtomicBool,
    pub(crate) session_gate: Arc<RwLock<()>>,
    /// Ground ring fades and lock-on across frames.
    pub(crate) rings: Mutex<ground_ring::GroundRings>,
}

impl Drop for Client {
    fn drop(&mut self) {
        ui_state::SETTINGS_OPEN.store(false, Ordering::Relaxed);
        ui_state::EMOTE_CAPTURE.store(false, Ordering::Relaxed);
        self.settings.flush(true, &self.logger);
        self.cursor.shutdown();
        pointer_clip::shutdown();
        wheel::shutdown();
        self.timing
            .cancel("Client extension detached", &self.logger);
    }
}

impl Client {
    /// Unit highlight as ground rings: chosen, or standing in for an outline
    /// that stepped aside for another mod holding the unit renderer.
    /// Ground rings while the match runs; frozen as they were while paused;
    /// forgotten otherwise.
    fn draw_ground_rings(&self, ctx: &mut StableClient<'_>) {
        let Ok(mut rings) = self.rings.lock() else {
            return;
        };
        let paused = self.timing.ui_phase() == Some(native_timing::Phase::Paused);
        if !self.ground_rings() || !(paused || self.timing.client_running()) {
            rings.clear();
            return;
        }
        let Some(frame) = self.camera.frame() else {
            return;
        };
        let marks = if paused {
            rings.paused()
        } else {
            let (hover, attack, click) = self.movement.ring_inputs();
            rings.update(hover, attack, click)
        };
        ground_ring::draw(ctx, frame, &marks);
    }
    fn ground_rings(&self) -> bool {
        movement::ground_rings(
            self.settings.number("hover_outline"),
            native_adapter::outline_installed(),
        )
    }
    fn resolve_targeting(&self, keys: &mut platform_input::Keys, controls: bool) {
        if let Ok(mut o) = self.observations.lock() {
            let before = o.targeting.enabled;
            keys.champion_only = o
                .targeting
                .update(*keys, controls, self.movement.hud_identity());
            if before != keys.champion_only {
                self.logger.write(&format!(
                    "CHAMPION_ONLY enabled={} buttons={:?} active={controls}",
                    keys.champion_only, keys.champion_toggle
                ));
            }
        }
    }
    /// `paused`: the match is paused for this player, so only the plain
    /// left-click (select a unit, clear the selection, close the shop) works.
    fn gameplay_input(&self, mut keys: platform_input::Keys, active: bool, paused: bool) {
        // Every update takes the presses, so none waits to fire later.
        crate::mouse_presses::take(&mut keys);
        camera::publish_vision(self.camera.vision());
        let action = self
            .abilities
            .update(keys, active, &self.camera, &self.logger);
        self.movement.apply_ability_action(action);
        self.movement.update_mouse_with_cast(
            keys,
            active,
            &self.camera,
            &self.logger,
            // An armed ping owns the left click (1.7.1-dev15).
            action.left_reserved || crate::pings::left_reserved(),
            paused,
        );
    }
}

impl Client {
    fn emote_context(
        &self,
        keys: platform_input::Keys,
        battlefield: bool,
        running: bool,
    ) -> emotes::Context {
        let anchor = self.movement.cosmetic_anchor();
        let identity = anchor.map(|a| emotes::Identity {
            generation: self.timing.generation(),
            key: a.key,
            player: a.player,
        });
        let alive = anchor.is_some_and(|a| a.position.is_some());
        emotes::Context {
            identity,
            tick: self.timing.presentation_tick(),
            controlling: battlefield && self.timing.client_controls(None),
            running,
            alive,
            enabled: self.settings.number("emotes") == 1.,
            cooldown_ticks: emotes::Config::from_values(&settings::current_shared()).cooldown_ticks,
            blocked: ui_state::SETTINGS_OPEN.load(Ordering::Relaxed)
                || ui_state::SHOP_OPEN.load(Ordering::Relaxed)
                || pings::wheel_open(),
            aiming: self.abilities.interaction_busy() || self.movement.attack_move_armed(),
            may_open: keys.emote
                && keys.cursor.is_some_and(|p| {
                    !self.camera.command_blocked(p)
                        && self
                            .camera
                            .frame()
                            .is_some_and(|f| f.unproject(p).is_some())
                }),
        }
    }
    fn emote_input(&self, keys: &mut platform_input::Keys, battlefield: bool, running: bool) {
        // Idle pre_update needs only the already-polled flags. Context and
        // lifecycle are refreshed once in the normal UI step below.
        if !keys.emote
            && !keys.emote_capture
            && self
                .observations
                .lock()
                .is_ok_and(|o| !o.emotes.input_pending())
        {
            return;
        }
        let context = self.emote_context(*keys, battlefield, running);
        if let Ok(mut o) = self.observations.lock() {
            o.emotes.input(keys, context);
        }
    }
    fn pre_update_inner(&self, ctx: &mut StableClient<'_>) {
        if ctx.client_scene_kind() != Some(mod_api_stable::ClientSceneKindV1::InGame)
            || ui_state::SETTINGS_OPEN.load(Ordering::Relaxed)
            || !self.timing.client_early_input()
        {
            return;
        }
        // Use the last rendered camera and visible UI masks. These describe
        // what the user clicked, before the host advances camera/playback.
        let mut keys = platform_input::poll();
        self.emote_input(&mut keys, true, self.timing.client_running());
        self.ping_early(&mut keys);
        self.resolve_targeting(&mut keys, true);
        self.movement.update(keys, true, false, &self.logger);
        self.gameplay_input(keys, true, false);
        if let Ok(mut o) = self.observations.lock() {
            o.early_input = Some((self.timing.generation(), keys));
        }
    }
    /// The interface's shared state: recovered after a panic in the mod's own
    /// code (logged once), the mod language and the background colour (a
    /// change rebuilds the windows through their usual missing-node path).
    fn refresh_interface(&self, ctx: &mut StableClient<'_>) {
        // A new background colour or mod language (applied in Settings, or
        // the game's language changing) rebuilds the windows through their
        // usual missing-node path.
        // A panic while the interface state was locked would otherwise leave
        // every window of the mod frozen for the rest of the session.
        if self.observations.is_poisoned() {
            self.observations.clear_poison();
            static LOGGED: AtomicBool = AtomicBool::new(false);
            if !LOGGED.swap(true, Ordering::Relaxed) {
                self.logger.write(
                    "CLIENT interface state recovered after a panic in the mod's own code; see the PANIC lines (logged once)",
                );
            }
        }
        if let Ok(mut o) = self.observations.lock() {
            o.language.update(ctx, &self.logger);
        }
        if lang::sync().is_some() {
            self.logger
                .write(&format!("LANGUAGE mod text now {}", lang::code()));
        }
        ui_theme::sync();
        ui_theme::refresh_all(
            ctx,
            &[
                player_hud::PATH,
                session_ui::PATH,
                settings_ui::PATH,
                shop_ui::PATH,
                team_status::PATH,
                stats_ui::OWN,
                stats_ui::TARGET,
                emotes::PATH,
                pings::PATH,
            ],
        );
    }

    /// The series score (the match while it runs, each result screen's
    /// score) and the pointer clip (kept in the window while you play).
    fn observe_scene(
        &self,
        ctx: &mut StableClient<'_>,
        scene: Option<mod_api_stable::ClientSceneKindV1>,
        battlefield: bool,
    ) {
        // The series score for the Tab panel (1.7.7-dev7): the match while it
        // runs, the score from each game's result screen.
        crate::series::observe(
            ctx,
            self.timing.match_key().filter(|_| battlefield),
            scene == Some(mod_api_stable::ClientSceneKindV1::MatchResult),
            &self.logger,
        );
        pointer_clip::update(
            pointer_clip::wanted(
                settings::current_shared().number("pointer_clip") == 1.,
                battlefield && self.timing.client_running(),
                ui_state::SHOP_OPEN.load(Ordering::Relaxed),
                ui_state::SETTINGS_OPEN.load(Ordering::Relaxed),
            ),
            &self.logger,
        );
    }

    /// A session button or key (Start, Pause, Resume, Take control, Return
    /// to AI): applied while no simulation think is in flight.
    fn apply_session_action(
        &self,
        session_action: Option<native_timing::SessionAction>,
        keys: platform_input::Keys,
    ) {
        if let Some(action) = session_action {
            // Exclude an in-flight SDK think while changing input ownership.
            // Publication waits happen outside this gate.
            if let Ok(_gate) = self.session_gate.write() {
                self.movement.clear_commands();
                self.abilities.clear_commands();
                if matches!(
                    action,
                    native_timing::SessionAction::ReturnAi
                        | native_timing::SessionAction::TakeControl
                ) {
                    self.camera.suspend(keys);
                }
                // The shop's own resume follows its close click within the
                // click gap, so the two sound once.
                if matches!(
                    action,
                    native_timing::SessionAction::Pause | native_timing::SessionAction::Resume
                ) {
                    ui_sound::click();
                }
                self.timing.apply_action(action, &self.logger);
            }
        }
    }

    fn post_update_inner(&self, ctx: &mut StableClient<'_>, dt_micros: u64) {
        self.refresh_interface(ctx);
        self.install_once(ctx);
        let scene = ctx.client_scene_kind();
        let battlefield = scene == Some(mod_api_stable::ClientSceneKindV1::InGame);
        self.observe_scene(ctx, scene, battlefield);
        let pre_match = matches!(
            scene,
            Some(
                mod_api_stable::ClientSceneKindV1::Match
                    | mod_api_stable::ClientSceneKindV1::StadiumEntrance
                    | mod_api_stable::ClientSceneKindV1::Main
                    | mod_api_stable::ClientSceneKindV1::Lineup
            )
        );
        let save_exit = if ctx.scene_kind() == Some(mod_api_stable::SceneKindV1::Title) {
            self.management_seen.swap(false, Ordering::Relaxed)
        } else {
            if ctx.scene_kind() == Some(mod_api_stable::SceneKindV1::InGame) {
                self.management_seen.store(true, Ordering::Relaxed);
            }
            false
        };
        self.timing.set_binding_window(
            ctx.scene_kind() == Some(mod_api_stable::SceneKindV1::InGame)
                && (pre_match || battlefield),
        );
        self.movement.load_own_team(ctx, &self.logger);
        let early = self
            .observations
            .lock()
            .ok()
            .and_then(|mut o| o.early_input.take())
            .filter(|(g, _)| {
                *g == self.timing.generation() && battlefield && self.timing.client_running()
            });
        let mut keys = early.map_or_else(platform_input::poll, |(_, keys)| keys);
        if early.is_none() {
            self.movement.update(
                keys,
                battlefield,
                matches!(
                    scene,
                    Some(
                        mod_api_stable::ClientSceneKindV1::Match
                            | mod_api_stable::ClientSceneKindV1::StadiumEntrance
                            | mod_api_stable::ClientSceneKindV1::Main
                            | mod_api_stable::ClientSceneKindV1::Lineup
                    )
                ),
                &self.logger,
            );
        }
        acquisition::refresh(ctx, self.timing.generation());
        self.ensure_available_role(keys);
        self.choose_prepared_athlete(keys);
        let pull = (keys.home_insert && battlefield)
            .then(|| {
                let frame = self.camera.frame().filter(|f| f.valid())?;
                frame.unproject(keys.cursor?)
            })
            .flatten();
        practice::configure(
            self.settings.hidden_switch("practice_mode"),
            self.settings.text("practice_lineup"),
            pull,
            &self.logger,
        );
        self.timing.heartbeat(
            battlefield,
            self.movement.selected().is_some(),
            keys,
            &self.logger,
        );
        self.rearm_if_needed(ctx, keys, pre_match, save_exit);
        if let Ok(mut o) = self.observations.lock() {
            o.ai_handback.update(ctx, &self.timing, keys, &self.logger);
        }
        let session_action = self.timing.take_action();
        self.apply_session_action(session_action, keys);
        wheel::update(
            self.timing.client_controls(None),
            &self.camera,
            &self.timing,
            &self.logger,
        );
        let running = self.timing.client_running();
        let gameplay_active =
            running && session_action.is_none() && !ui_state::SETTINGS_OPEN.load(Ordering::Relaxed);
        let controls = self.timing.client_controls(None);
        native_tooltips::observe(self.timing.generation(), controls && battlefield);
        if early.is_none() || !gameplay_active {
            self.resolve_targeting(&mut keys, controls);
        }
        let identity = self.movement.hud_identity();
        let snapshot = self.hud.snapshot(identity);
        let artwork = snapshot
            .is_none()
            .then(|| self.hud.artwork(identity))
            .flatten();
        native_adapter::set_selection_draws(controls && battlefield);
        let skills = self.abilities.hud_skills();
        let chip = self.abilities.feedback_chip();
        let mut frame = Frame {
            keys,
            battlefield,
            controls,
            running,
            dt_micros,
            snapshot,
            artwork,
            skills,
            chip,
        };
        let mut hud_bounds = FRAME_RECTS.with(|r| std::mem::take(&mut *r.borrow_mut()));
        hud_bounds.clear();
        let hovered_skill = self.apply_windows(ctx, &mut frame, &mut hud_bounds);
        keys = frame.keys;
        let Frame { snapshot, .. } = frame;
        self.block_native_ui(ctx, &hud_bounds);
        FRAME_RECTS.with(|r| *r.borrow_mut() = hud_bounds);
        if early.is_none() || !gameplay_active {
            let paused = controls
                && battlefield
                && self.timing.phase() == Some(native_timing::Phase::Paused)
                && !ui_state::SETTINGS_OPEN.load(Ordering::Relaxed);
            self.gameplay_input(
                keys,
                gameplay_active && !ui_state::SETTINGS_OPEN.load(Ordering::Relaxed),
                paused,
            );
        }
        self.update_pointer(
            keys,
            battlefield,
            controls,
            gameplay_active,
            snapshot.as_deref(),
            hovered_skill,
        );
        self.log_frame_diagnostics(ctx, dt_micros, battlefield);
    }

    /// The debug overlays, while their settings are on and you play (or
    /// pause): the acquisition areas and the collision bodies.
    fn draw_debug_overlays(&self, ctx: &mut StableClient<'_>) {
        if self.settings.number("acquisition_debug") == 1.
            && matches!(
                self.timing.ui_phase(),
                Some(native_timing::Phase::Running | native_timing::Phase::Paused)
            )
        {
            self.movement.draw_acquisition_debug(
                ctx,
                &self.camera,
                self.timing.ui_phase() == Some(native_timing::Phase::Paused),
            );
        }
        if self.settings.number("collision_debug") == 1.
            && matches!(
                self.timing.ui_phase(),
                Some(native_timing::Phase::Running | native_timing::Phase::Paused)
            )
        {
            self.draw_collision_bodies(ctx);
        }
    }

    /// The corner readouts: the input delay, the live rating, the practice
    /// tool's tag and shots, and an exceptional release reason.
    fn draw_readouts(&self, ctx: &mut StableClient<'_>) {
        // The measured input delay, while its setting is on and you play:
        // a number in the top right corner (UI space is 1920 x 1080), just
        // under the game's 50 px header bar, in the mod's numeric font, with
        // a dark shadow instead of a box so it reads on any background.
        if crate::input_delay::shown()
            && matches!(
                self.timing.ui_phase(),
                Some(native_timing::Phase::Running | native_timing::Phase::Paused)
            )
        {
            let text = crate::input_delay::text();
            for (offset, color, z) in [(2., 0x000000c0, 1000), (0., 0xffffffff, 1001)] {
                ctx.draw_text(
                    "UI",
                    &text,
                    crate::pixel_font::Set::L.asset(),
                    (1702. + offset, 56. + offset, 200., 36.),
                    z,
                    crate::pixel_font::Set::L.size(),
                    color,
                    mod_api_stable::TextAlignXV1::Right,
                    mod_api_stable::TextAlignYV1::Center,
                );
            }
        }
        // The live rating, while its setting is on and you play: in the row
        // under the input delay's place, whether that is shown or not.
        if crate::live_rating::shown()
            && matches!(
                self.timing.ui_phase(),
                Some(native_timing::Phase::Running | native_timing::Phase::Paused)
            )
        {
            crate::live_rating::draw(ctx, self.movement.hud_identity());
        }
        // The practice tool changes the real match too: its tag, and the
        // readout of your last shots (English only, like the test tag).
        if practice::active()
            && matches!(
                self.timing.ui_phase(),
                Some(native_timing::Phase::Running | native_timing::Phase::Paused)
            )
        {
            let mut lines = vec!["PRACTICE: enemies hold, Home+Insert lines them up".to_owned()];
            if athlete_rules::in_effect() {
                lines.extend(practice::readout());
            } else {
                lines.push(
                    "Shot readout: needs Athlete stat rules On (installed at the title screen)"
                        .to_owned(),
                );
            }
            ctx.draw_rect(
                "UI",
                18.,
                190.,
                620.,
                8. + 24. * lines.len() as f32,
                1000,
                6.,
                0x1c3a8acc,
            );
            for (i, line) in lines.iter().enumerate() {
                ctx.draw_text(
                    "UI",
                    line,
                    "asset/base/font/set/regular",
                    (28., 194. + 24. * i as f32, 600., 24.),
                    1001,
                    16.,
                    0xffffffff,
                    mod_api_stable::TextAlignXV1::Left,
                    mod_api_stable::TextAlignYV1::Center,
                );
            }
        }
        // Normal status is conveyed by icons. Only exceptional release reasons
        // require text; routine Start/Pause/AI transitions stay silent.
        if self.timing.ui_phase() == Some(native_timing::Phase::Released) {
            let message = self.timing.describe();
            if !message.contains("F12")
                && !message.contains("Return to AI button")
                && !message.contains("Left battlefield")
            {
                ctx.draw_rect("UI", 18., 110., 700., 32., 1000, 6., 0x141414ff);
                ctx.draw_text(
                    "UI",
                    &message,
                    "asset/base/font/set/regular",
                    (28., 114., 680., 24.),
                    1001,
                    16.,
                    0xeeeeeeff,
                    mod_api_stable::TextAlignXV1::Left,
                    mod_api_stable::TextAlignYV1::Center,
                );
            }
        }
    }

    fn post_render_inner(&self, ctx: &mut StableClient<'_>) {
        // The hidden drawing probe (perf_draw_probe): nothing while off.
        crate::draw_probe::draw(ctx, &self.logger);
        // The mod's drawn windows (1.6.0-perf-dev3, draw_list.rs): built in
        // post_update, sent here at the z values their nodes had.
        if let Ok(o) = self.observations.lock() {
            crate::draw_list::submit(
                ctx,
                &[
                    &o.screen_effect.list,
                    &o.hud_ui.list,
                    &o.state_plate.list,
                    &o.score_bar.list,
                    &o.stats_ui.list,
                    &o.session_ui.list,
                    &o.team_ui.list,
                    &o.pings.list,
                ],
            );
        }
        if !matches!(
            ctx.client_scene_kind(),
            Some(
                mod_api_stable::ClientSceneKindV1::InGame
                    | mod_api_stable::ClientSceneKindV1::Match
                    | mod_api_stable::ClientSceneKindV1::StadiumEntrance
                    | mod_api_stable::ClientSceneKindV1::Main
                    | mod_api_stable::ClientSceneKindV1::Lineup
            )
        ) || !ctx.can_draw()
        {
            return;
        }
        if matches!(
            ctx.client_scene_kind(),
            Some(
                mod_api_stable::ClientSceneKindV1::StadiumEntrance
                    | mod_api_stable::ClientSceneKindV1::Lineup
                    | mod_api_stable::ClientSceneKindV1::Main
            )
        ) {
            crate::prewarm::warm_fonts(ctx, &self.logger);
        }
        self.abilities.draw(ctx, &self.camera);
        // A game version whose minimap family is off keeps its own minimap
        // look (0.7.0 Beta 2 for now).
        if native_adapter::minimap_installed() {
            minimap::draw_frame(ctx, &self.camera);
        }
        // motion: S7
        let target_panel = (ctx.ui_visible(stats_ui::TARGET) == Some(true))
            .then(|| ctx.ui_node_rect(&format!("{}.panel", stats_ui::TARGET)))
            .flatten();
        hud_motion_pass::s7_target_brackets(ctx, target_panel, stats_panel::target_id());
        if self.timing.client_running() {
            self.movement.draw_attack_range(ctx, &self.camera);
            self.movement.draw_targets(
                ctx,
                &self.camera,
                self.settings.number("selection_debug") == 1.,
            );
            if self.settings.number("selection_debug") == 1. {
                self.draw_selection_areas(ctx);
            }
            if self.settings.number("map_path") == 1. {
                self.movement.draw_minimap_path(ctx, &self.camera);
            }
            cursor::draw_clicks(ctx, &self.camera, &self.movement.click_feedback());
        }
        self.draw_ground_rings(ctx);
        self.draw_debug_overlays(ctx);
        self.draw_readouts(ctx);
    }
}

impl StableExtension for Client {
    fn pre_update(&self, ctx: &mut StableClient<'_>, _dt_micros: u64) {
        let _t = perf::time(perf::Section::Pre);
        self.pre_update_inner(ctx);
    }
    fn post_update(&self, ctx: &mut StableClient<'_>, dt_micros: u64) {
        let scene = ctx.client_scene_kind();
        perf::frame(
            scene == Some(mod_api_stable::ClientSceneKindV1::InGame),
            &scene,
            &self.logger,
        );
        let _t = perf::time(perf::Section::Post);
        logging::set(self.settings.number("log_level"));
        athlete_rules::configure(
            self.settings.number("athlete_stat_rules") == 1.,
            self.settings.number("stat_reaction_floor") as u32,
            self.settings.number("stat_reaction_ceiling") as u32,
            self.settings.number("stat_collision_margin") as u32,
        );
        perf::set_capture(self.settings.number("perf_capture") == 1.);
        crate::ui_root::configure(
            self.settings.hidden_switch("perf_hide_mod_ui"),
            &self.logger,
        );
        crate::draw_probe::configure(self.settings.hidden_switch("perf_draw_probe"), &self.logger);
        self.timing
            .configure_pacing_off(self.settings.hidden_switch("perf_pacing_off"), &self.logger);
        crate::input_delay::set_shown(self.settings.number("show_input_delay") == 1.);
        crate::live_rating::set_shown(self.settings.number("live_rating") == 1.);
        self.post_update_inner(ctx, dt_micros);
    }
    fn post_render(&self, ctx: &mut StableClient<'_>) {
        let _t = perf::time(perf::Section::Render);
        self.post_render_inner(ctx);
    }
}

/// The parts of one client frame that the UI step needs.
struct Frame {
    keys: platform_input::Keys,
    battlefield: bool,
    controls: bool,
    running: bool,
    dt_micros: u64,
    snapshot: Option<std::sync::Arc<player_hud::Snapshot>>,
    artwork: Option<player_hud::Artwork>,
    skills: abilities::HudSkills,
    chip: Option<crate::hud_draw::Chip>,
}

/// The "waiting for the title screen" line of the stat rules was logged.
static STAT_WAIT_LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The last cursor position the pointer step saw (screen pixels), kept as
/// two f32 bit patterns so the render step can read it without a lock.
static CURSOR_BITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);
// motion: A2
/// The recall bar under the HUD strip (written after the strip, every frame).
pub(crate) fn write_recall_progress(
    ctx: &mut StableClient<'_>,
    hud_ui: &mut player_hud::HudUi,
    recalling: bool,
    shown: bool,
) {
    hud_ui.recalling = recalling && shown;
    let a2 = hud_motion_pass::a2_recall_progress(&mut hud_ui.pass, recalling, shown);
    hud_ui.write_recall(ctx, a2);
}
thread_local! {
    /// The client thread's rectangle lists, reused every frame: the UI's
    /// own areas, then (blocked, command_blocked) for the camera.
    static FRAME_RECTS: std::cell::RefCell<Vec<camera::Rect>> = const { std::cell::RefCell::new(Vec::new()) };
    static BLOCKED: std::cell::RefCell<(Vec<camera::Rect>, Vec<camera::Rect>)> =
        const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
}
fn store_cursor(cursor: Option<(f32, f32)>) {
    let bits = cursor.map_or(u64::MAX, |(x, y)| {
        u64::from(x.to_bits()) << 32 | u64::from(y.to_bits())
    });
    CURSOR_BITS.store(bits, Ordering::Relaxed);
}
fn cursor_point() -> Option<(f32, f32)> {
    let bits = CURSOR_BITS.load(Ordering::Relaxed);
    (bits != u64::MAX).then(|| {
        (
            f32::from_bits((bits >> 32) as u32),
            f32::from_bits(bits as u32),
        )
    })
}

mod diagnostics;
mod session;
mod windows;
