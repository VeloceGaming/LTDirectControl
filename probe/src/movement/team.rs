//! Your team: who is on it, keeping it across a match, and choosing the
//! athlete you control before Start.
use super::*;
pub(super) fn kept_team(
    kept: Option<usize>,
    team: usize,
    athletes_still_on_team: impl FnOnce() -> bool,
) -> KeptTeam {
    if kept != Some(team) {
        KeptTeam::Scan
    } else if athletes_still_on_team() {
        KeptTeam::Keep
    } else {
        KeptTeam::Left
    }
}

impl Movement {
    /// A save exit: the next save may be another career, so the next
    /// management frame scans every athlete again.
    pub fn forget_team(&self) {
        if let Ok(mut known) = self.known.lock() {
            *known = KnownTeam::default();
        }
    }
    pub fn load_own_team(&self, ctx: &StableClient<'_>, logger: &Logger) {
        if !self.enabled || ctx.scene_kind() != Some(mod_api_stable::SceneKindV1::InGame) {
            return;
        }
        if self
            .state
            .lock()
            .is_ok_and(|state| state.selection.own_team.is_some())
        {
            self.learn_lineup(ctx, logger);
            return;
        }
        let Some(team) = ctx.player_team_id() else {
            return;
        };
        let Some(name) = ctx.team_name(team).filter(|name| !name.is_empty()) else {
            return;
        };
        // Diagnostic, once per session: does the team record list its
        // roster (a cheaper path for a later build)? Not used for logic.
        if !TEAM_KEYS_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let keys = ctx
                .record_get_json(RecordKindV1::Team, team, "")
                .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
                .map(|value| match value.as_object() {
                    Some(map) => map.keys().cloned().collect::<Vec<_>>().join(","),
                    None => format!("not an object ({} bytes)", value.to_string().len()),
                })
                .unwrap_or_else(|| "unavailable".into());
            logger.write(&format!(
                "MANUAL team record keys team={team}: {}",
                keys.chars().take(300).collect::<String>()
            ));
        }
        let contract = |athlete: usize| -> Option<usize> {
            contract_team(&ctx.record_get_json(RecordKindV1::Athlete, athlete, "contract")?)
        };
        // The game is called with no lock held: take the state out, put it back.
        let Some(mut known) = self.known.lock().ok().map(|mut k| std::mem::take(&mut *k)) else {
            return;
        };
        let kept = known.team.as_ref().map(|(t, _, _)| *t);
        let outcome = kept_team(kept, team, || {
            known
                .team
                .as_ref()
                .is_some_and(|(_, _, athletes)| athletes.iter().all(|a| contract(*a) == Some(team)))
        });
        let athletes = match outcome {
            KeptTeam::Keep => known.team.as_ref().map(|(_, _, a)| a.clone()),
            KeptTeam::Scan | KeptTeam::Left => {
                if outcome == KeptTeam::Left {
                    logger.write(&format!(
                        "MANUAL own_team={team}: a kept athlete left, or their contract could not be read; scanning the save again"
                    ));
                }
                known.team = None;
                // At most SCAN_CHUNK contracts this frame; None until done.
                // An empty result (the management data not ready) scans again.
                let ids = ctx.athlete_ids();
                known
                    .scan
                    .step(team, &ids, contract)
                    .filter(|found| !found.is_empty())
            }
        };
        if let Some(athletes) = &athletes {
            known.team = Some((team, name.clone(), athletes.clone()));
        }
        let restarted = outcome == KeptTeam::Keep;
        if let Ok(mut slot) = self.known.lock() {
            *slot = known;
        }
        let Some(athletes) = athletes else {
            return;
        };
        if let Ok(mut state) = self.state.lock() {
            if state.selection.resolve_owner(team, name, athletes) {
                logger.write(&format!(
                    "MANUAL own_team={team} name={:?} athletes={:?}{}",
                    state.selection.team_name,
                    state.selection.athletes,
                    if restarted {
                        " (kept from the last match; their contracts re-checked)"
                    } else {
                        ""
                    }
                ));
            }
        }
    }
    pub fn begin_match(&self, key: MatchKey, logger: &Logger) {
        if !self.enabled {
            return;
        }
        if let Ok(mut state) = self.state.lock() {
            if state.selection.match_key.is_none() && crate::settings::GLOBAL.get().is_some() {
                state.selection.lane = crate::settings::option("preferred_role") as usize;
            }
            if state.selection.begin(key) {
                if let Some(grid) = state.pending_navigation.take() {
                    state.navigation = Some(grid);
                }
                state.target = None;
                state.route.clear();
                state.marker = None;
                state.champion_position = None;
                state.updated = None;
                state.units.clear();
                state.units_updated = None;
                state.hover_units.clear();
                state.dead_units.clear();
                state.hover_updated = None;
                state.hover_actor = None;
                state.attack_move_armed = false;
                state.pending_recall = None;
                state.cancel_recall = false;
                state.native_action = None;
                state.attack_range = None;
                state.acquisition_debug = None;
                state.notice = "Selection locked for this match".into();
                logger.write(&format!(
                    "MANUAL locked own_lane={} key={key:?}",
                    state.selection.lane
                ));
            }
        }
    }
    pub fn register_player(&self, key: MatchKey, player: PlayerIdentity, logger: &Logger) {
        if !self.enabled {
            return;
        }
        if let Ok(mut state) = self.state.lock() {
            let before = state.selection.selected().map(|player| player.player);
            state.selection.register(key, player);
            if let Some(selected) = state
                .selection
                .selected()
                .filter(|player| Some(player.player) != before)
            {
                logger.write(&format!(
                    "MANUAL bound player={} athlete={} side={} lane={} champion={:?}",
                    selected.player,
                    selected.athlete,
                    selected.side,
                    selected.lane,
                    selected.champion
                ));
            }
        }
    }
    pub fn selected(&self) -> Option<usize> {
        if !self.enabled {
            return None;
        }
        self.state
            .lock()
            .ok()?
            .selection
            .selected()
            .map(|player| player.player)
    }
    pub fn own_players(&self) -> Vec<PlayerIdentity> {
        self.state
            .lock()
            .map_or(Vec::new(), |s| s.selection.own_players())
    }
    pub fn choose_prepared(&self, key: MatchKey, lane: usize, keys: Keys, logger: &Logger) -> bool {
        let Ok(mut s) = self.state.lock() else {
            return false;
        };
        if !s.selection.choose_prepared(key, lane) {
            return false;
        }
        // The first "MANUAL bound" names the default lane; this is the
        // champion the player went on to choose.
        if let Some(selected) = s.selection.selected() {
            logger.write(&format!(
                "MANUAL rebound player={} athlete={} side={} lane={} champion={:?}",
                selected.player, selected.athlete, selected.side, selected.lane, selected.champion
            ));
        }
        s.target = None;
        s.route.clear();
        s.marker = None;
        s.champion_position = None;
        s.units.clear();
        s.units_updated = None;
        s.hover_units.clear();
        s.dead_units.clear();
        s.hover_updated = None;
        s.hover_actor = None;
        s.attack_move_armed = false;
        s.pending_recall = None;
        s.cancel_recall = false;
        s.native_action = None;
        s.attack_range = None;
        crate::skill_preview::set_attack_range(None);
        s.acquisition_debug = None;
        s.hover_keys = None;
        s.frame_markers = (None, None);
        s.attack_click = None;
        s.frame_click = None;
        s.notice.clear();
        s.previous_left = keys.left;
        s.previous_right = keys.right || keys.attack_click;
        s.previous_recall = keys.recall;
        s.previous_attack_move = keys.attack_move;
        logger.write(&format!(
            "MANUAL PREPARED_SELECTION key={key:?} lane={lane} player={:?}",
            s.selection.selected().map(|p| p.player)
        ));
        true
    }
    pub fn describe(&self) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let state = self.state.lock().ok()?;
        let lane = LANES[state.selection.lane];
        let owner = if state.selection.team_name.is_empty() {
            "your team"
        } else {
            &state.selection.team_name
        };
        Some(if state.selection.match_key.is_none() {
            format!("{owner}: {lane} selected | Ctrl+1..5 before match")
        } else if let Some(player) = state.selection.selected() {
            let side = if player.side == 0 { "BLUE" } else { "RED" };
            format!(
                "Your {lane}: {} ({side}) | Right-click move/attack | A attack-move | Q/W/R | Shift aim | B recall | S stop",
                player.champion,
            )
        } else {
            format!("Your {lane}: waiting for own-team identity")
        })
    }
    pub fn hud_identity(&self) -> Option<(MatchKey, usize)> {
        let state = self.state.lock().ok()?;
        Some((
            state.selection.match_key?,
            state.selection.selected()?.player,
        ))
    }
}
