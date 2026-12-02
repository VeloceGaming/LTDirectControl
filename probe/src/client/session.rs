//! The client's session steps: installing on the title screen, the role
//! check, choosing the athlete before Start, and rearming for a new match.
use super::*;
impl Client {
    /// Install the native hooks once, at the title screen.
    pub(super) fn install_once(&self, ctx: &mut StableClient<'_>) {
        if self.native_enabled && !self.install_attempted.load(Ordering::Relaxed) {
            match ctx.scene_kind() {
                // The fingerprint is hashed in the background from load; at
                // the title, install on the first frame it is ready.
                Some(mod_api_stable::SceneKindV1::Title) if native_adapter::fingerprint_ready() => {
                    self.install_attempted.store(true, Ordering::Relaxed);
                    // Unit highlight "Ground ring" leaves the unit renderer
                    // to other mods: the outline hook is not installed.
                    let rings = self.settings.number("hover_outline") == 2.;
                    let skip = if rings {
                        crate::native_profile::family::OUTLINE
                    } else {
                        0
                    };
                    match native_adapter::install(skip) {
                        Ok((game, families)) => self.timing.installed(
                            true,
                            &format!(
                                "verified {game} SHA256; hook families {families:#x} installed at title{}",
                                if rings { "; outline hook skipped (Unit highlight: Ground ring)" } else { "" }
                            ),
                            &self.logger,
                        ),
                        Err(reason) => self.timing.installed(false, &reason, &self.logger),
                    }
                }
                Some(mod_api_stable::SceneKindV1::InGame) => {
                    self.install_attempted.store(true, Ordering::Relaxed);
                    self.timing.installed(
                        false,
                        "Restart game to install adapter at title before loading save",
                        &self.logger,
                    );
                }
                _ => {}
            }
        }
        // The athlete stat rules are patched in only while their setting is
        // On, and only at the title screen (no match runs there).
        if athlete_rules::enabled() && !athlete_rules::in_effect() {
            if ctx.scene_kind() == Some(mod_api_stable::SceneKindV1::Title) {
                if let Some(result) = native_adapter::install_stat_rules() {
                    self.logger.write(&match result {
                        Ok(sites) => format!("STATRULE installed sites={sites} at the title screen; rules apply only to the controlled athlete while Athlete stat rules is on"),
                        Err(e) => format!("STATRULE unavailable: {e}; athlete stat rules off, other hooks unaffected"),
                    });
                }
            } else if ctx.scene_kind() == Some(mod_api_stable::SceneKindV1::InGame)
                && native_adapter::stat_rules_pending()
                && !STAT_WAIT_LOGGED.swap(true, Ordering::Relaxed)
            {
                self.logger.write("STATRULE waiting: Athlete stat rules is On but not installed this session; it is installed at the title screen");
            }
        }
    }
    /// Recover only after the initial roster is complete; never silently auto-play a different role.
    pub(super) fn ensure_available_role(&self, keys: platform_input::Keys) {
        // Also wait for the contracts of newly seen athletes (`learn_lineup`):
        // your chosen role may be a new signing.
        if self.movement.selected().is_some()
            || !self.timing.roster_ready()
            || self.movement.lineup_pending()
        {
            return;
        }
        if !matches!(
            self.timing.ui_phase(),
            Some(native_timing::Phase::Loading | native_timing::Phase::Ai)
        ) {
            return;
        }
        let (Some(key), Some(player)) = (
            self.timing.match_key(),
            self.movement.own_players().into_iter().next(),
        ) else {
            return;
        };
        if let Ok(_gate) = self.session_gate.write() {
            if self
                .movement
                .choose_prepared(key, player.lane, keys, &self.logger)
            {
                self.timing.mark_role_fallback(key);
                self.abilities.reset_session(keys);
                self.camera.reset_for_swap(keys);
                self.hud.select_prepared(key, player.player);
                self.logger.write("SESSION preferred role unavailable; selected an available teammate; automatic play waits for confirmation");
            }
        }
    }
    /// Switch the controlled athlete to a teammate (Ctrl + 1-5 or a
    /// portrait): before Start, and during the match while playing, paused or
    /// with the AI in control. The session gate keeps a simulation step from
    /// running across the change; the previous champion is the game AI's
    /// again from its next decision.
    pub(super) fn choose_prepared_athlete(&self, keys: platform_input::Keys) {
        let prepared_choice = self.observations.lock().ok().and_then(|o| {
            o.session_ui.take_choice(
                self.timing.phase(),
                self.timing.match_key(),
                self.timing.generation(),
            )
        });
        let phase = self.timing.phase();
        // Not with the shop or settings window open: the shop shows, and
        // would queue against, the previous champion's inventory.
        let window = phase != Some(native_timing::Phase::Ready)
            && (ui_state::SHOP_OPEN.load(Ordering::Relaxed)
                || ui_state::SETTINGS_OPEN.load(Ordering::Relaxed));
        if session_ui::swappable(phase) && !window {
            if let (Some(key), Some(lane)) =
                (self.timing.match_key(), prepared_choice.or(keys.selection))
            {
                if let Ok(_gate) = self.session_gate.write() {
                    if self.movement.choose_prepared(key, lane, keys, &self.logger) {
                        ui_sound::click();
                        if phase == Some(native_timing::Phase::Ready) {
                            crate::settings::set_option("preferred_role", lane as f64);
                        }
                        self.abilities.reset_session(keys);
                        self.camera.reset_for_swap(keys);
                        if phase != Some(native_timing::Phase::Ready) {
                            // Mid-match: nothing queued or sampled for the
                            // previous champion carries over.
                            self.movement.clear_commands();
                            self.abilities.clear_commands();
                            shop::SHOP.clear_queue();
                            stats_panel::reset_session();
                            if let Ok(o) = self.observations.lock() {
                                o.session_ui.close_swap();
                            }
                        }
                        if let Some(player) = self.movement.selected() {
                            self.hud.select_prepared(key, player);
                        }
                        if let Ok(mut o) = self.observations.lock() {
                            o.targeting = Default::default();
                        }
                    }
                }
            }
        }
    }
    /// A new match or a save exit: reset every per-session consumer.
    pub(super) fn rearm_if_needed(
        &self,
        ctx: &mut StableClient<'_>,
        keys: platform_input::Keys,
        pre_match: bool,
        save_exit: bool,
    ) {
        if self.timing.needs_rearm(pre_match, save_exit) && (save_exit || !keys.release) {
            // Exclude concurrent scalar writes from an old SDK callback while
            // clearing consumers. No host calls or pacing waits under this gate.
            if let Ok(_gate) = self.session_gate.write() {
                self.logger.next_session();
                self.movement.reset_session(keys, &self.logger);
                if save_exit {
                    self.movement.forget_team();
                }
                self.abilities.reset_session(keys);
                self.hud.reset_session();
                self.team.reset_session();
                stats_panel::reset_session();
                shop::SHOP.reset_session();
                self.camera.reset_session(keys);
                native_adapter::reset_session();
                if let Ok(mut observations) = self.observations.lock() {
                    observations.targeting = Default::default();
                    observations.hud_ui = Default::default();
                    observations.state_plate = Default::default();
                    observations.team_ui = Default::default();
                    if save_exit {
                        observations.result_audit = Default::default();
                    }
                }
                self.timing.rearm(save_exit, keys, &self.logger);
            }
            self.movement.load_own_team(ctx, &self.logger);
        }
    }
}
