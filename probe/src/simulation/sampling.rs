//! Reading the viewed match each tick: the session binding, rosters, the HUD,
//! Tab and shop samples, and the controlled athlete's state.
use super::*;
impl Simulation {
    /// Bind this worker to the session and register the player at tick 1.
    pub(super) fn bind_session(
        &self,
        sim: &StableSim<'_>,
        origin: &SimOriginV1,
        key: MatchKey,
        call: Call,
    ) {
        let Call {
            tick,
            player_id,
            athlete,
            lane,
            side,
        } = call;
        if origin.kind == 2 {
            // Bind before touching selection; late result/re-simulation
            // callbacks cannot register players for another session.
            self.timing.observe(key, tick, &self.logger);
            if tick == 1 && self.timing.owns_worker(key) {
                self.movement.begin_match(key, &self.logger);
                if let Some(lane) = lane {
                    let champion = sim
                        .get_player(player_id)
                        .and_then(|player| player.champion())
                        .and_then(|champion| champion.name())
                        .unwrap_or_default();
                    self.movement.register_player(
                        key,
                        own_selection::PlayerIdentity {
                            player: player_id,
                            athlete,
                            lane,
                            side,
                            champion,
                        },
                        &self.logger,
                    );
                }
            }
            // Identify this worker only. The SDK callback NEVER waits.
        }
    }
    /// Tick 1 of the viewed match: every player's HUD data before Start.
    pub(super) fn sample_prepared_roster(
        &self,
        sim: &StableSim<'_>,
        origin: &SimOriginV1,
        key: MatchKey,
        call: Call,
    ) {
        let Call { tick, .. } = call;
        // A swap to a teammate shows that teammate's HUD at once, also while
        // paused: each own player refreshes its snapshot once a second from
        // its own think (a dead player does not think and keeps its last).
        if origin.kind == 2
            && tick > 1
            && tick.is_multiple_of(60)
            && self.timing.owns_worker(key)
            && self
                .movement
                .own_players()
                .iter()
                .any(|p| p.player == call.player_id)
        {
            if let Some(p) = sim.get_player(call.player_id) {
                let c = p.champion();
                self.hud.observe_prepared(player_hud::Snapshot {
                    key,
                    player: p.id(),
                    champion: c.as_ref().and_then(|c| c.name()).unwrap_or_default(),
                    level: p.level(),
                    hp: c.as_ref().map(|c| c.hp()),
                    alive: p.is_alive(),
                    respawn: p.respawn_time(),
                    gold: p.gold(),
                    kda: (p.kills(), p.deaths(), p.assists()),
                    cs: p.cs(),
                    cooldowns: p.cooldowns().map_or([0; 3], |(_, q, w, r)| [q, w, r]),
                    items: p.item_keys(),
                    build: self.hud.build(sim, p.id()),
                });
            }
        }
        // Startup tick 1 precedes presentation readiness. Capture roster
        // HUD data here rather than hiding it behind accepts_sample(),
        // whose battlefield gate only opens after startup is held.
        if origin.kind == 2 && tick == 1 && self.timing.owns_worker(key) {
            for index in 0..sim.player_count() {
                if let Some(p) = sim.player_at(index) {
                    let c = p.champion();
                    self.hud.observe_prepared(player_hud::Snapshot {
                        key,
                        player: p.id(),
                        champion: c.as_ref().and_then(|c| c.name()).unwrap_or_default(),
                        level: p.level(),
                        hp: c.as_ref().map(|c| c.hp()),
                        alive: p.is_alive(),
                        respawn: p.respawn_time(),
                        gold: p.gold(),
                        kda: (p.kills(), p.deaths(), p.assists()),
                        cs: p.cs(),
                        cooldowns: p.cooldowns().map_or([0; 3], |(_, q, w, r)| [q, w, r]),
                        items: p.item_keys(),
                        build: self.hud.build(sim, p.id()),
                    });
                }
            }
            // 0.70 diagnostic: which actor id is which champion, for the
            // PREVIEW TREE inventory lines of this match.
            let actors = (0..sim.player_count())
                .filter_map(|i| {
                    let c = sim.player_at(i)?.champion()?;
                    Some(format!("{}={}", c.id(), c.name().unwrap_or_default()))
                })
                .collect::<Vec<_>>();
            // Once per match: every player's think runs this tick.
            static LAST: std::sync::Mutex<Option<MatchKey>> = std::sync::Mutex::new(None);
            if LAST
                .lock()
                .is_ok_and(|mut last| last.replace(key) != Some(key))
            {
                self.logger.write(&format!(
                    "PREVIEW ROSTER key={key:?} actors=[{}]",
                    actors.join(", ")
                ));
                // What the champion's definition file alone gives, the
                // fallback when the live effect tree is not understood.
                for actor in &actors {
                    let Some((_, name)) = actor.split_once('=') else {
                        continue;
                    };
                    let declared = [0, 1, 2].map(|slot| {
                        let g = crate::skill_preview::geometry(Some(name), slot);
                        if g == crate::skill_preview::Geometry::default() {
                            "absent".into()
                        } else {
                            g.summary()
                        }
                    });
                    if declared.iter().any(|d| d != "absent") {
                        self.logger.write(&format!(
                            "PREVIEW DECLARED champion={name} Q={} W={} R={}",
                            declared[0], declared[1], declared[2]
                        ));
                    }
                }
            }
        }
    }
    /// Tab scoreboard data for all ten players.
    pub(super) fn sample_team(
        &self,
        sim: &StableSim<'_>,
        origin: &SimOriginV1,
        key: MatchKey,
        call: Call,
    ) {
        let Call { tick, .. } = call;
        // Any living actor can read all ten players, including dead ones.
        // Copy only SDK scalars on this session's original live worker.
        if origin.kind == 2 && self.timing.accepts_sample(key) && self.team.needs_sample(key, tick)
        {
            let players = (0..sim.player_count())
                .filter_map(|index| {
                    let p = sim.player_at(index)?;
                    Some(team_status::Player {
                        id: p.id(),
                        side: p.team(),
                        lane: p.lane()?.code() as usize,
                        champion: p.champion().and_then(|c| c.name()).unwrap_or_default(),
                        alive: Some(p.is_alive()),
                        respawn: p.respawn_time(),
                        level: p.level(),
                        gold: p.gold(),
                        kda: (p.kills(), p.deaths(), p.assists()),
                        cs: p.cs(),
                        items: p.item_keys(),
                        build: self.hud.build(sim, p.id()),
                    })
                })
                .collect();
            self.team.observe(key, players, &self.logger);
        }
    }
    /// Diagnostic purchase records for all ten players.
    pub(super) fn trace_purchases(
        &self,
        sim: &StableSim<'_>,
        origin: &SimOriginV1,
        key: MatchKey,
        call: Call,
    ) {
        let Call { tick, .. } = call;
        // Read-only shop investigation: every purchase step of all ten
        // players, plus a once-per-match check of the native buyer code.
        if origin.kind == 2
            && self.timing.accepts_sample(key)
            && shop_trace::SHOP_TRACE.due(key, tick)
        {
            if shop_trace::SHOP_TRACE.take_anchor_check() {
                for line in native_adapter::buyer_anchor_report() {
                    self.logger.write(&line);
                }
            }
            let players = (0..sim.player_count())
                .filter_map(|index| {
                    let p = sim.player_at(index)?;
                    Some((p.id(), p.team(), p.gold()))
                })
                .collect::<Vec<_>>();
            shop_trace::SHOP_TRACE.observe(
                tick,
                &players,
                |id| {
                    sim.get_player(id)
                        .map(|p| p.item_keys())
                        .unwrap_or_default()
                },
                |id| shop_trace::Detail {
                    champion: sim
                        .get_player(id)
                        .and_then(|p| p.champion())
                        .and_then(|c| c.name())
                        .unwrap_or_default(),
                    build: self.hud.build(sim, id),
                    native_owned: native_adapter::player_owned_len(sim, id),
                },
                |line| self.logger.write(line),
            );
        }
    }
    /// Manual shopping: publish the controlled champion's shop state.
    pub(super) fn publish_shop(
        &self,
        sim: &StableSim<'_>,
        origin: &SimOriginV1,
        key: MatchKey,
        call: Call,
    ) {
        let Call { tick, .. } = call;
        // Manual shopping: once per tick, from whichever actor runs first,
        // publish the controlled champion's shop data and next purchase
        // step. Once the champion's native object is known with Manual
        // shopping on, missing item data fails closed (buys nothing).
        // Owning the worker suffices: starting items are bought in the
        // first ticks, before the battlefield view (accepts_sample) opens.
        if origin.kind == 2
            && (self.timing.accepts_sample(key) || self.timing.owns_worker(key))
            && shop::SHOP.due(key, tick)
        {
            let controlled = self
                .movement
                .hud_identity()
                .filter(|(hud_key, _)| *hud_key == key)
                .map(|(_, player)| player);
            let keys = self.hud.catalog_keys();
            let cat = shop::SHOP.catalogue_for(key, || {
                let meta = self.hud.item_metadata(key)?;
                shop::catalogue(&keys, meta.as_ref())
            });
            let live = controlled.and_then(|id| {
                let player = sim.get_player(id)?;
                let index = |k: &String| keys.iter().position(|x| x == k);
                Some(shop::Live {
                    owned: player
                        .item_keys()
                        .iter()
                        .map(index)
                        .collect::<Option<Vec<_>>>()?,
                    build: native_adapter::player_build(sim, id)?,
                    gold: player.gold(),
                    capacity: native_adapter::item_slot_capacity().unwrap_or(0),
                })
            });
            let mode = if settings::option("manual_shop") != 1. {
                shop::Mode::Native("Manual shopping off")
            } else if !native_adapter::shop_ready() {
                shop::Mode::Native("buyer hooks unavailable")
            } else if !matches!(
                self.timing.worker_phase(key),
                Some(
                    native_timing::Phase::Loading
                        | native_timing::Phase::Ready
                        | native_timing::Phase::Running
                        | native_timing::Phase::Paused
                )
            ) {
                // From champion lock (including loading and the
                // Start-control wait, when the game buys starting items)
                // until control returns to the AI (F12).
                shop::Mode::Native("AI control")
            } else if matches!(
                self.timing.worker_phase(key),
                Some(native_timing::Phase::Loading | native_timing::Phase::Ready)
            ) {
                // Starting items are bought at tick 1, while the lane may
                // still change: hold every champion of this match (by its
                // native object, so other simulations are untouched)
                // until Start; the others then buy on the next tick.
                shop::Mode::Prestart {
                    controlled: controlled.and_then(|id| native_adapter::native_player(sim, id)),
                    hold: (0..sim.player_count())
                        .filter_map(|i| native_adapter::native_player(sim, sim.player_at(i)?.id()))
                        .collect(),
                }
            } else {
                match controlled.and_then(|id| native_adapter::native_player(sim, id)) {
                    Some(pointer) => shop::Mode::Manual(pointer),
                    None => shop::Mode::Native("controlled champion object unknown"),
                }
            };
            // The game asks about a champion only in its base: watching the
            // controlled one tells the HUD it is home in both modes.
            shop::SHOP.watch(controlled.and_then(|id| native_adapter::native_player(sim, id)));
            shop::SHOP.set_vanilla_order(settings::option("shop_vanilla_order") == 1.);
            shop::SHOP.publish(mode, cat, live, |line| self.logger.write(line));
        }
    }
    /// HUD strip data for the controlled player.
    pub(super) fn sample_hud(
        &self,
        sim: &StableSim<'_>,
        origin: &SimOriginV1,
        key: MatchKey,
        call: Call,
    ) {
        let Call { tick, .. } = call;
        // Other living actors still run think while the selected champion
        // is dead. Read the selected player from this same worker's sim.
        if let Some((hud_key, hud_player)) = self.movement.hud_identity().filter(|(hud_key, _)| {
            origin.kind == 2 && *hud_key == key && self.timing.accepts_sample(key)
        }) {
            if self.hud.needs_sample(hud_key, hud_player, tick) {
                if let Some(player) = sim.get_player(hud_player) {
                    // Live rating (display only): read while its setting is on.
                    crate::live_rating::sample(
                        key,
                        hud_player,
                        |path| player.statistics_json(path),
                        &self.logger,
                    );
                    // The experience strip's total (1.7.7-dev5).
                    crate::hud_exp::observe(key, hud_player, |path| player.statistics_json(path));
                    let champion = player.champion();
                    let cooldowns = player.cooldowns().map_or([0; 3], |(_, q, w, r)| [q, w, r]);
                    if !player.is_alive() {
                        self.movement.observe_position(None);
                        self.abilities.observe_actor(key, None, None, cooldowns);
                        // Its own think is off while dead: a left-click
                        // still selects a unit for the stats frame.
                        if self.timing.allows_input(key) {
                            let units = visible_units(sim, player.team());
                            self.movement.observe_dead_units(key, hud_player, &units);
                        }
                    }
                    crate::worker_watch::enter(
                        crate::worker_watch::Step::StatsPanel,
                        call.player_id,
                    );
                    crate::stats_panel::sample(sim, champion.as_ref(), player.team(), &self.logger);
                    crate::worker_watch::enter(crate::worker_watch::Step::Hud, call.player_id);
                    // Gold and purchase sounds (1.7.10): only while the
                    // player controls this athlete in a running match. A
                    // pause keeps the last sample (a purchase made while
                    // the shop pauses the match still sounds).
                    let phase = self.timing.worker_phase(key);
                    if phase != Some(native_timing::Phase::Paused) {
                        crate::gold_watch::observe(
                            crate::gold_watch::Sample {
                                key,
                                player: hud_player,
                                tick,
                                gold: player.gold(),
                                kills: player.kills(),
                                assists: player.assists(),
                                cs: player.cs(),
                                items: player.item_keys(),
                            },
                            phase == Some(native_timing::Phase::Running)
                                && self.timing.allows_input(key),
                            &self.logger,
                        );
                    }
                    self.hud.observe_tick(
                        player_hud::Snapshot {
                            key,
                            player: hud_player,
                            champion: champion.as_ref().and_then(|c| c.name()).unwrap_or_default(),
                            level: player.level(),
                            hp: champion.as_ref().map(|c| c.hp()),
                            alive: player.is_alive(),
                            respawn: player.respawn_time(),
                            gold: player.gold(),
                            kda: (player.kills(), player.deaths(), player.assists()),
                            cs: player.cs(),
                            cooldowns,
                            items: player.item_keys(),
                            build: self.hud.build(sim, hud_player),
                        },
                        tick,
                        &self.logger,
                    );
                }
            }
        }
    }
    /// Position, abilities, level and champion of the controlled athlete.
    pub(super) fn observe_controlled(
        &self,
        sim: &StableSim<'_>,
        key: MatchKey,
        call: Call,
        current_champion: &Option<StableEntity<'_, '_>>,
    ) {
        let Call { player_id, .. } = call;
        self.movement.observe_position(
            current_champion
                .as_ref()
                .filter(|c| c.is_alive())
                .map(|c| c.pos()),
        );
        let living = current_champion.as_ref().filter(|c| c.is_alive());
        let cooldowns = sim
            .get_player(player_id)
            .and_then(|p| p.cooldowns())
            .map_or([0; 3], |(_, q, w, r)| [q, w, r]);
        self.abilities.observe_actor(
            key,
            living.map(|c| c.id()),
            living.map(|c| c.pos()),
            cooldowns,
        );
        if let Some(c) = living {
            // Locked skills and charges from the game's own cooldown read (ABI 10).
            let slots = [SkillSlotV1::Skill, SkillSlotV1::Skill2, SkillSlotV1::Ult];
            self.abilities.observe_locked(
                key,
                c.id(),
                slots.map(|slot| c.cooldown(slot).is_some_and(|cd| !cd.unlocked)),
            );
            // Charges from the game's own cooldown read (ABI 10).
            let reads = slots.map(|slot| c.cooldown(slot));
            let charges = reads.map(|read| read.and_then(crate::abilities::Charges::from_cooldown));
            // While the game's read is new to the mod: once per match and
            // skill on cooldown, and at a first disagreement, the game's count
            // next to the mod's former arithmetic on the cooldown counter.
            for (slot, read) in reads.iter().enumerate() {
                let Some(read) = read.filter(|r| r.unlocked && r.cooltime > 0) else {
                    continue;
                };
                let counter = cooldowns[slot];
                let mine = crate::abilities::Charges::from_cooldown(read)
                    .map_or(0, |c| c.remaining(counter));
                // The counts, not the counters: the older cooldown counter
                // is a tick behind the newer read in the same callback (seen
                // in play, 1.5.0-dev33: 1 while the read says 0).
                let agree = mine == read.charges;
                if (counter > 0 || !agree)
                    && self
                        .cooldown_reads
                        .lock()
                        .is_ok_and(|mut seen| seen.insert((key, slot, agree)))
                {
                    self.logger.write(&format!(
                        "ABILITY COOLDOWN_READ actor={} slot={} agree={} counter={counter} remaining={} cooltime={} max_charges={} game_charges={} mod_charges={mine} next_charge_ticks={}",
                        c.id(),
                        ["Q", "W", "R"][slot],
                        if agree { "yes" } else { "no" },
                        read.remaining,
                        read.cooltime,
                        read.max_charges,
                        read.charges,
                        read.next_charge_ticks
                    ));
                }
            }
            if self.abilities.observe_charges(key, c.id(), charges) {
                self.logger.write(&format!(
                    "ABILITY CHARGES actor={} Q/W/R={charges:?}; from the game's cooldown read",
                    c.id()
                ));
            }
        }
        if let (Some(c), Some(p)) = (living, sim.get_player(player_id)) {
            self.abilities.observe_level(key, c.id(), p.level());
            self.abilities.observe_champion(key, c.id(), c.name());
        }
    }
    /// Periodic SIM/ROSTER diagnostic lines (player 0 only).
    pub(super) fn log_sample(&mut self, sim: &StableSim<'_>, origin: &SimOriginV1, call: Call) {
        let Call {
            tick,
            player_id,
            athlete,
            ..
        } = call;
        // Record each second of foreground startup, then every ten seconds.
        let startup_sample = origin.kind == 2 && tick <= 1200 && tick.is_multiple_of(60);
        let sample = (
            tick,
            origin.kind,
            origin.match_id,
            origin.replay_id,
            origin.set_index,
        );
        if player_id == 0
            && (tick <= 2 || startup_sample || tick.is_multiple_of(600))
            && self.last_sample != Some(sample)
        {
            self.last_sample = Some(sample);
            self.logger.write_sample(
        &format!(
            "SIM tick={tick} seed={} kind={} match={} replay={} set={} athlete={} players={} thread={:?}",
            sim.seed(),
            origin.kind,
            origin.match_id,
            origin.replay_id,
            origin.set_index,
            athlete,
            sim.player_count(), std::thread::current().id()
        ),
        origin.kind <= 1,
    );
            // Foreground MatchView only; do not fill the log with background rosters.
            if origin.kind == 2 && tick <= 2 {
                native_adapter::capture_trace(
                    &format!("SDK foreground AI tick {tick}"),
                    &self.logger,
                );
                for index in 0..sim.player_count() {
                    let Some(player) = sim.player_at(index) else {
                        continue;
                    };
                    let champ = player
                        .champion()
                        .map(|entity| (entity.name(), entity.pos(), entity.hp()));
                    self.logger.write(&format!(
                        "ROSTER player={} team={} lane={:?} champion={champ:?} cooldowns={:?}",
                        player.id(),
                        player.team(),
                        player.lane(),
                        player.cooldowns()
                    ));
                }
            }
        }
    }
}
