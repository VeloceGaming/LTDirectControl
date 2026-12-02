//! The per-player SDK AI callback: runs on simulation workers for every
//! player of every match. On the viewed match's worker it binds the session,
//! samples HUD/roster/shop data and returns the controlled athlete's input.
use super::*;
use mod_api_stable::{SimOriginV1, SkillSlotV1, StableEntity, StableSim};
use native_timing::MatchKey;

/// Scalars of one `think` call, passed to the per-feature steps below.
#[derive(Clone, Copy)]
struct Call {
    tick: usize,
    player_id: usize,
    athlete: usize,
    lane: Option<usize>,
    side: usize,
}

/// The mouse's order as an input, and the enemy it chases if any.
type Proposal = Option<(InputV1, Option<(u64, u64)>)>;

/// What one `think` call sampled for the controlled athlete, for
/// `send_input`.
struct Decision {
    selected: bool,
    proposal: Proposal,
    position: Option<(u64, u64)>,
    actor: Option<usize>,
    match_key: MatchKey,
    skill_units: Vec<combat::Unit>,
    live_worker: bool,
    attack_in_range: Option<bool>,
    attack_cooldown: Option<usize>,
}

pub(crate) struct Simulation {
    pub(crate) logger: Arc<Logger>,
    pub(crate) last_sample: Option<(usize, u32, u64, u64, u64)>,
    pub(crate) timing: Arc<native_timing::NativeTiming>,
    pub(crate) movement: Arc<movement::Movement>,
    pub(crate) abilities: Arc<abilities::Abilities>,
    pub(crate) hud: Arc<player_hud::PlayerHud>,
    pub(crate) team: Arc<team_status::TeamStatus>,
    pub(crate) last_manual: bool,
    pub(crate) last_manual_mode: Option<&'static str>,
    pub(crate) session_gate: Arc<RwLock<()>>,
    /// (match, slot, agree) already logged by `ABILITY COOLDOWN_READ`.
    pub(crate) cooldown_reads: std::sync::Mutex<std::collections::HashSet<(MatchKey, usize, bool)>>,
}

impl StablePlayerAi for Simulation {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self {
            logger: self.logger.clone(),
            last_sample: None,
            timing: self.timing.clone(),
            movement: self.movement.clone(),
            abilities: self.abilities.clone(),
            hud: self.hud.clone(),
            team: self.team.clone(),
            last_manual: false,
            last_manual_mode: None,
            session_gate: self.session_gate.clone(),
            cooldown_reads: Default::default(),
        })
    }

    fn id(&self) -> String {
        format!("{MOD_ID}:observer")
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        // Every live player can pace; player zero logs. Only the selected player
        // receive movement; every other callback preserves the native input.
        init.player_id < 10
    }

    fn priority(&self) -> i32 {
        1000
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let input = self.decide(ctx, base);
        // A take at a pit walks the teammates (1.7.1-dev22, pings/walk.rs):
        // only for a player the controlled athlete's step left alone.
        let input = input.or_else(|| crate::pings::walk::think(ctx, base, &self.logger));
        // Retreat and Enemy missing (1.7.2-dev8, pings/disengage.rs): the
        // same, for the teammates a window addresses.
        let input = input.or_else(|| crate::pings::disengage::think(ctx, base, &self.logger));
        // Practice tool: enemies of the match on screen hold still. Asked
        // after the normal step, which also paces every player's tick.
        crate::practice::hold(ctx, &self.movement).or(input)
    }
}

impl Simulation {
    /// The controlled athlete's input for this tick: a skill first, else the
    /// mouse's order (a refused recall stands still, a refused attack keeps
    /// approaching). Logged and traced; a rejected one ends control.
    fn send_input(
        &mut self,
        ctx: &mut StableAiContext<'_>,
        decision: Decision,
        call: Call,
        _base: Option<InputV1>,
    ) -> Option<InputV1> {
        let Decision {
            selected,
            proposal,
            position,
            actor,
            match_key,
            skill_units,
            live_worker,
            attack_in_range,
            attack_cooldown,
        } = decision;
        let Call {
            tick, player_id, ..
        } = call;
        let step = |s| crate::worker_watch::enter(s, player_id);
        use crate::worker_watch::Step;
        step(Step::Items);
        if live_worker {
            self.hud.capture_items(ctx, match_key, &self.logger);
        }
        step(Step::Abilities);
        let skill = actor
            .zip(position)
            .filter(|_| selected && self.timing.allows_input(match_key))
            .and_then(|(actor, position)| {
                self.abilities.take_input(
                    match_key,
                    actor,
                    position,
                    &skill_units,
                    |input| ctx.is_valid_input(input),
                    &self.logger,
                )
            });
        // Keep the attack order while waiting in range. Outside range (or if
        // the guarded range read is unavailable), preserve native approach.
        let candidate = skill.or_else(|| {
            proposal.map(|(request, chase)| {
                if request.kind == mod_api_stable::InputKindV1::Return.code()
                    && !ctx.is_valid_input(&request)
                {
                    self.movement.recall_rejected(&self.logger);
                    let p = position.unwrap_or_default();
                    InputV1::move_to(p.0, p.1)
                } else if request.kind == mod_api_stable::InputKindV1::Attack.code()
                    && !ctx.is_valid_input(&request)
                {
                    combat::rejected_attack(position.unwrap_or_default(), chase, attack_in_range)
                } else {
                    request
                }
            })
        });
        step(Step::Dispatch);
        let valid = candidate
            .as_ref()
            .is_some_and(|input| ctx.is_valid_input(input));
        let mode = candidate.map(|input| {
            if input.kind == mod_api_stable::InputKindV1::Attack.code() {
                "attack"
            } else if input.kind == mod_api_stable::InputKindV1::Return.code() {
                "recall"
            } else if input.kind >= mod_api_stable::InputKindV1::Skill.code() {
                "skill"
            } else if position == Some((input.x, input.y)) {
                "hold"
            } else {
                "move"
            }
        });
        if selected
            && (candidate.is_some()
                && (tick.is_multiple_of(60)
                    || valid != self.last_manual
                    || mode != self.last_manual_mode)
                || candidate.is_none() && self.last_manual)
        {
            self.logger.verbose(|| format!("MANUAL input tick={tick} player={player_id} mode={mode:?} pos={position:?} request={candidate:?} valid={valid} attack_in_range={attack_in_range:?} attack_cooldown={attack_cooldown:?} base={_base:?}"));
        }
        if valid && live_worker {
            let stamp = skill
                .and_then(|input| self.abilities.dispatched_stamp(input.kind))
                .or_else(|| {
                    skill
                        .is_none()
                        .then(|| self.movement.take_command_stamp())
                        .flatten()
                });
            if let (Some(stamp), Some(input)) = (stamp, candidate.as_ref()) {
                self.timing
                    .trace_dispatch(match_key, stamp, input, &self.logger);
            }
        }
        self.last_manual = valid;
        self.last_manual_mode = mode;
        if selected {
            native_adapter::arm_stop(
                match_key,
                actor.filter(|_| valid && matches!(mode, Some("hold" | "move" | "attack"))),
                valid && mode == Some("hold"),
                valid && self.movement.take_cancel_recall(player_id),
                // A movement input that still names its enemy is the attack
                // order waiting for its cooldown.
                valid
                    && skill.is_none()
                    && matches!(mode, Some("hold" | "move"))
                    && proposal.is_some_and(|(_, enemy)| enemy.is_some()),
            );
        }
        if candidate.is_some() && !valid {
            // Never silently Pass a rejected manual tick while the overlay
            // still claims control. Release the session and report the reason.
            self.timing
                .cancel("Manual command rejected; native AI restored", &self.logger);
        }
        // An idle living champion now returns Some(move_to(current_position)).
        // None keeps native input only outside control, with no living actor,
        // or after an explicitly logged failure releases the coordinator.
        candidate.filter(|_| valid)
    }

    /// The pings' roster, the units the controlled athlete can hover, select,
    /// attack and aim at (what the strip's vision choice shows), and the stat
    /// rules' stamp while it is controlled and alive.
    fn sample_units(
        &self,
        sim: &StableSim<'_>,
        origin: &SimOriginV1,
        key: MatchKey,
        call: Call,
        selected: bool,
        current_champion: &Option<StableEntity<'_, '_>>,
    ) -> Vec<combat::Unit> {
        let Call {
            tick,
            player_id,
            side,
            ..
        } = call;
        let step = |s| crate::worker_watch::enter(s, player_id);
        use crate::worker_watch::Step;
        // The roster for the pings' native mapping and the pits'
        // positions (1.7.1-dev13); research builds also the watch after
        // a fight call (pings/battle_help.rs).
        // 1.7.1-dev16: from any living actor of the viewed match, once a
        // tick, so the pings keep their team's sight while the
        // controlled champion is dead (his own think is off then).
        if let Some((_, hud_player)) = self.movement.hud_identity().filter(|(hud_key, _)| {
            origin.kind == 2 && *hud_key == key && self.timing.owns_worker(key)
        }) {
            crate::pings::observe(sim, tick, hud_player, &self.logger);
        }
        if selected {
            #[cfg(feature = "research")]
            crate::pings::battle_help::observe(sim, tick, player_id, &self.logger);
        }
        step(Step::Units);
        let collect_units = selected
            && self.timing.allows_input(key)
            && current_champion.as_ref().is_some_and(|c| c.is_alive());
        // Every unit the strip's vision choice shows is playable: hover,
        // selection, attacks and skill aiming (user, 2026-10-18).
        let skill_units = if collect_units {
            let _profile = perf::work(perf::Work::Units);
            visible_units(sim, side)
        } else {
            Vec::new()
        };
        // This callback also runs for other players and background matches.
        // Their empty local list must never erase the live player's allies.
        if let Some(c) = current_champion.as_ref().filter(|_| collect_units) {
            self.movement
                .observe_hover_units(key, player_id, c.id(), &skill_units);
        }
        if let Some(c) = current_champion.as_ref().filter(|c| c.is_alive()) {
            self.abilities.observe_units(key, c.id(), &skill_units);
        }
        // The stat rules apply to this athlete while it is controlled and
        // alive (stamped every tick; ended by release and hand-back).
        if selected && self.timing.allows_input(key) {
            if let Some(champion) = current_champion.as_ref() {
                crate::athlete_rules::stamp(crate::platform_input::thread_id(), champion.id());
                if crate::athlete_rules::in_effect() {
                    if let Some((a, q, w, r)) =
                        sim.get_player(player_id).and_then(|p| p.cooldowns())
                    {
                        crate::athlete_rules::observe_cooldowns([a, q, w, r], tick);
                    }
                    let cast = crate::athlete_rules::last_cast(tick);
                    let context = || {
                        format!(
                            "champion={} cast={} tick={tick}",
                            champion.name().unwrap_or_default(),
                            cast.map_or("none".to_owned(), |(slot, ago)| format!(
                                "{slot} {ago} ticks before"
                            ))
                        )
                    };
                    let shots = native_adapter::stat_rules_report(&self.logger, &context);
                    crate::practice::record(&shots, tick, cast);
                }
            }
        }
        skill_units
    }

    /// The attack range (the game's own and the acquisition radius), the
    /// attack cooldown, and the mouse's order as an input for this tick.
    fn combat_step(
        &self,
        sim: &StableSim<'_>,
        key: MatchKey,
        call: Call,
        selected: bool,
        current_champion: &Option<StableEntity<'_, '_>>,
        skill_units: &[combat::Unit],
    ) -> (Proposal, Option<u64>, Option<usize>) {
        let Call { player_id, .. } = call;
        let step = |s| crate::worker_watch::enter(s, player_id);
        use crate::worker_watch::Step;
        step(Step::AttackRange);
        let attack_ranges = current_champion
            .as_ref()
            .filter(|_| selected && self.timing.allows_input(key))
            .and_then(|champion| native_adapter::attack_ranges(sim, champion.id()));
        let attack_range = attack_ranges.map(|r| r.0);
        let acquisition_range = current_champion.as_ref().and_then(|champion| {
            let (current, maximum) = attack_ranges?;
            let name = champion.name()?;
            crate::acquisition::observe(&name, current, maximum);
            Some(crate::settings::GLOBAL.get().map_or_else(
                || {
                    crate::acquisition::radius(
                        &crate::settings::Values::default(),
                        &name,
                        current,
                        maximum,
                    )
                },
                |s| s.acquisition_radius(&name, current, maximum),
            ))
        });
        if selected && self.timing.allows_input(key) {
            let sample = current_champion
                .as_ref()
                .filter(|c| c.is_alive())
                .and_then(|c| Some((c.pos(), attack_range?, acquisition_range?)));
            self.movement
                .observe_acquisition_debug(key, player_id, sample);
        }
        // The game's own attack cooldown, from the official interface.
        let attack_cooldown = (selected && self.timing.allows_input(key))
            .then(|| sim.get_player(player_id)?.cooldowns())
            .flatten()
            .map(|cooldowns| cooldowns.0);
        step(Step::Combat);
        let candidate = if selected && self.timing.allows_input(key) {
            current_champion
                .as_ref()
                .filter(|champion| champion.is_alive())
                .and_then(|champion| {
                    let _profile = perf::work(perf::Work::Combat);
                    // Same live borrow, visibility and targetability as the
                    // skill snapshot. Reuse scalar data; no second SDK scan.
                    let units = combat::enemy_units(skill_units, champion.id());
                    self.movement.combat_input(
                        player_id,
                        champion.pos(),
                        units,
                        acquisition_range,
                        combat::AttackState {
                            actor: Some((key, champion.id())),
                            range: attack_range,
                            ready: attack_ready(attack_cooldown),
                        },
                    )
                })
        } else {
            None
        };
        (candidate, attack_range, attack_cooldown)
    }

    fn decide(&mut self, ctx: &mut StableAiContext<'_>, _base: Option<InputV1>) -> Option<InputV1> {
        let _profile = perf::work(perf::Work::Think);
        // The same session lock, held via its own handle so the steps below
        // may borrow `self` mutably.
        // Stall report markers (crate::worker_watch); Outside again on return.
        let _watch = crate::worker_watch::begin(ctx.player_id());
        let gate = self.session_gate.clone();
        let _session;
        let tick = ctx.tick();
        let player_id = ctx.player_id();
        let athlete = ctx.athlete_id();
        let lane = ctx.lane().map(|lane| lane.code() as usize);
        let side = ctx.team();
        let call = Call {
            tick,
            player_id,
            athlete,
            lane,
            side,
        };
        let step = |s| crate::worker_watch::enter(s, player_id);
        use crate::worker_watch::Step;
        step(Step::Bind);
        let decision = {
            let sim = ctx.sim()?;
            let Some(origin) = sim.sim_origin() else {
                if self.last_sample.is_none() {
                    self.logger.write("SIM origin unavailable");
                    self.last_sample = Some((tick, u32::MAX, 0, 0, 0));
                }
                return None;
            };
            let key = (sim.seed(), origin.match_id, origin.set_index);
            observe_diagnostics(&sim, &origin, key, tick);
            if crate::native_timing::left_match(key) {
                return None;
            }
            step(Step::SessionGate);
            _session = gate.read().ok()?;
            step(Step::Bind);
            self.bind_session(&sim, &origin, key, call);
            step(Step::Roster);
            let selected = origin.kind == 2
                && self.timing.owns_worker(key)
                && self.movement.hud_identity() == Some((key, player_id));
            self.sample_prepared_roster(&sim, &origin, key, call);
            step(Step::Team);
            self.sample_team(&sim, &origin, key, call);
            step(Step::Purchases);
            self.trace_purchases(&sim, &origin, key, call);
            step(Step::Shop);
            self.publish_shop(&sim, &origin, key, call);
            step(Step::Hud);
            self.sample_hud(&sim, &origin, key, call);
            step(Step::Controlled);
            let current_champion = selected
                .then(|| {
                    sim.get_player(player_id)
                        .and_then(|player| player.champion())
                })
                .flatten();
            if selected {
                self.observe_controlled(&sim, key, call, &current_champion);
            }
            let skill_units =
                self.sample_units(&sim, &origin, key, call, selected, &current_champion);
            let (candidate, attack_range, attack_cooldown) =
                self.combat_step(&sim, key, call, selected, &current_champion, &skill_units);
            let position = current_champion.as_ref().map(|champion| champion.pos());
            let attack_in_range = current_champion
                .as_ref()
                .zip(candidate.as_ref())
                .filter(|(_, (input, _))| input.kind == mod_api_stable::InputKindV1::Attack.code())
                .and_then(|(champion, (_, chase))| {
                    let range = attack_range?;
                    Some(combat::attack_in_range(champion.pos(), (*chase)?, range))
                });
            self.log_sample(&sim, &origin, call);
            let actor = current_champion
                .as_ref()
                .filter(|c| c.is_alive())
                .map(|c| c.id());
            Decision {
                selected,
                proposal: candidate,
                position,
                actor,
                match_key: key,
                skill_units,
                live_worker: origin.kind == 2 && self.timing.owns_worker(key),
                attack_in_range,
                attack_cooldown,
            }
        };
        self.send_input(ctx, decision, call, _base)
    }
}

/// Research and Verbose diagnostics of a simulation: the champion names for
/// the shape table and the latest numbers of the server pre-simulation (1)
/// and of the match on screen (2).
fn observe_diagnostics(sim: &StableSim<'_>, origin: &SimOriginV1, key: MatchKey, tick: usize) {
    // Champion names by actor for the shape table: the combat hook
    // on this thread sees the actors but not their names.
    #[cfg(feature = "research")]
    crate::shape_record::observe_roster(key, || {
        (0..sim.player_count())
            .filter_map(|i| {
                let c = sim.player_at(i)?.champion()?;
                Some((c.id(), c.name()?))
            })
            .collect()
    });
    // Diagnostic (Verbose only): the latest numbers of the server
    // pre-simulation (1) and of the match on screen (2).
    if matches!(origin.kind, 1 | 2)
        && tick.is_multiple_of(result_audit::RUN_SAMPLE_TICKS)
        && logging::verbose()
    {
        result_audit::observe_run(key, origin.kind, tick, || {
            (0..sim.player_count())
                .filter_map(|index| sim.player_at(index))
                .map(|p| result_audit::RunPlayer {
                    player: p.id(),
                    side: p.team(),
                    kda: (p.kills(), p.deaths(), p.assists()),
                    cs: p.cs(),
                    level: p.level(),
                    gold: p.gold(),
                })
                .collect()
        });
    }
}

/// An attack input is sent only when the game will act on it: on cooldown it
/// is ignored and the previous movement keeps running. One remaining tick
/// counts as ready, so an attack is never a tick late if the game counts the
/// cooldown down after this decision; if it does not, that one input is
/// ignored and changes nothing. An unreadable cooldown never withholds one.
/// Every living, targetable unit the strip's vision choice shows to `side`
/// (user, 2026-10-18: all of it is playable: hover, selection, attacks and
/// skill aiming).
fn visible_units(sim: &StableSim<'_>, side: usize) -> Vec<combat::Unit> {
    let vision = crate::camera::shown_vision();
    units_where(sim, side, |team, id| {
        vision.shows(side, team, |s| sim.is_visible(s, id))
    })
}
/// Every living, targetable unit the controlled athlete's TEAM sees: its
/// own and every other the game shows to that side, whatever the player's
/// vision choice (1.7.1-dev16: the pings' targets, also while he is dead).
pub(crate) fn team_units(sim: &StableSim<'_>, side: usize) -> Vec<combat::Unit> {
    units_where(sim, side, |team, id| {
        team == side || sim.is_visible(side, id)
    })
}
fn units_where(
    sim: &StableSim<'_>,
    side: usize,
    shows: impl Fn(usize, usize) -> bool,
) -> Vec<combat::Unit> {
    (0..sim.entity_count())
        .filter_map(|index| {
            let unit = sim.entity_at(index)?;
            (unit.is_alive() && unit.is_targetable() && shows(unit.team(), unit.id())).then(|| {
                let name = unit.name();
                combat::Unit {
                    id: unit.id(),
                    position: unit.pos(),
                    radius: unit.radius() as u64,
                    is_champion: unit.is_champion(),
                    is_minion: unit.is_minion(),
                    friendly: unit.team() == side,
                    in_cc: (0..unit.cc_count().min(64))
                        .any(|i| unit.cc_at(i).is_some_and(|cc| cc.kind < 10)),
                    is_tower: unit.is_tower() || name.as_deref() == Some("nexus"),
                    body: sprite_picking::entity_body(
                        name.as_deref(),
                        unit.is_champion(),
                        unit.is_minion(),
                        unit.is_tower(),
                        unit.radius() as u64,
                    ),
                }
            })
        })
        .collect()
}
fn attack_ready(cooldown: Option<usize>) -> bool {
    cooldown.is_none_or(|ticks| ticks <= 1)
}

mod sampling;
