//! What a ping is about: the place, the unit or the pit under the cursor, the
//! teammates and enemies around it, and reading the ping keys and clicks each
//! frame.
use super::*;
impl Client {
    pub(super) fn ping_context(&self, o: &ClientObservations, battlefield: bool) -> Context {
        let identity = self.movement.cosmetic_anchor().map(|a| Identity {
            generation: self.timing.generation(),
            key: a.key,
            player: a.player,
        });
        Context {
            identity,
            controlling: battlefield && self.timing.client_controls(None),
            running: self.timing.client_running(),
            blocked: crate::ui_state::SETTINGS_OPEN.load(Ordering::Relaxed)
                || crate::ui_state::SHOP_OPEN.load(Ordering::Relaxed),
            emote_open: o.emotes.wheel_open(),
            aiming: self.abilities.interaction_busy() || self.movement.attack_move_armed(),
        }
    }
    /// Where a press at `p` anchors: the minimap, or the field (not over
    /// the HUD).
    pub(super) fn ping_anchor(&self, p: (f32, f32)) -> Option<Anchor> {
        let frame = self.camera.frame()?;
        if let Some(world) = subject::minimap_point(frame, p) {
            return Some(Anchor::Minimap(world));
        }
        // Off the map's edge is still the field: the point is clamped.
        if self.camera.command_blocked(p) {
            return None;
        }
        subject::field_point(frame, p).map(Anchor::Field)
    }
    /// The controlled athlete's team as the orders see it: each teammate's
    /// brain index (from the native mapping) with his champion's position.
    pub(super) fn ping_team(&self) -> Team {
        let mut team = Team {
            me: call::controlled_brain().map(|b| b.1),
            reach: crate::native_adapter::ping_reach(),
            ..Team::default()
        };
        let side = call::controlled_brain().map(|b| b.0);
        for u in super::super::team_units() {
            if !(u.is_champion && u.friendly) {
                continue;
            }
            if let Some((s, i)) = call::brain_of(u.id) {
                if Some(s) == side && usize::from(i) < 5 {
                    team.pos[usize::from(i)] = Some(u.position);
                }
            }
        }
        team
    }
    /// The enemy champions the team sees: (entity, position, player index).
    pub(super) fn seen_enemies(&self) -> Vec<(usize, (u64, u64), Option<u8>)> {
        super::super::team_units()
            .into_iter()
            .filter(|u| u.is_champion && !u.friendly)
            .map(|u| (u.id, u.position, call::brain_of(u.id).map(|b| b.1)))
            .collect()
    }
    /// The enemies the team sees now, by player index (the fog ping's
    /// choice among the others).
    pub(super) fn seen_mask(&self) -> [bool; 5] {
        let mut mask = [false; 5];
        for (_, _, index) in self.seen_enemies() {
            if let Some(slot) = index.and_then(|i| mask.get_mut(usize::from(i))) {
                *slot = true;
            }
        }
        mask
    }
    /// The plain ground at `at`, with the nearest enemy the team sees
    /// within `intent::NEAR_ENEMY`.
    pub(super) fn ground(&self, at: (u64, u64)) -> Place {
        let gap =
            |p: (u64, u64)| (p.0 as f32 - at.0 as f32).hypot(p.1 as f32 - at.1 as f32) / 1000.;
        let enemy = self
            .seen_enemies()
            .into_iter()
            .map(|(entity, pos, index)| (gap(pos), Enemy { entity, index }))
            .filter(|(g, _)| *g <= intent::NEAR_ENEMY)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, e)| e);
        Place::Ground { at, enemy }
    }
    /// The armed click's ground: a pit when the point is within its radius
    /// and the pit is a place (seen alive, or by the game's clock: spec
    /// section 15.3), else the plain ground.
    pub(super) fn ground_or_pit(&self, at: (u64, u64)) -> Place {
        places::pit_at(at).map_or_else(|| self.ground(at), Place::Pit)
    }
    /// The enemy champion the team sees nearest the controlled athlete,
    /// within `intent::NEAR_ENEMY` (Assist me).
    pub(super) fn near_me(&self, team: &Team) -> Option<Enemy> {
        match self.ground(team.me_at()?) {
            Place::Ground { enemy, .. } => enemy,
            _ => None,
        }
    }
    /// The place at a world point: a live pit, the own base, a lane, or
    /// the ground.
    pub(super) fn ping_place(&self, at: (u64, u64)) -> Place {
        if let Some(pit) = places::pit_at(at) {
            return Place::Pit(pit);
        }
        let side = call::controlled_brain().map(|b| b.0);
        if side.is_some_and(|s| places::in_base(at, s)) {
            return Place::Base(at);
        }
        match places::lane_at(at) {
            Some(lane) => match self.ground(at) {
                Place::Ground { enemy, .. } => Place::Lane { lane, at, enemy },
                _ => Place::Lane {
                    lane,
                    at,
                    enemy: None,
                },
            },
            None => self.ground(at),
        }
    }
    /// What an armed click at screen point `p` lands on (None: not on the
    /// field or the minimap). Ignores champion-only: the ping names any
    /// unit, but only one the team sees.
    pub(super) fn ping_clicked(&self, p: (f32, f32)) -> Option<(Clicked, (u64, u64))> {
        let frame = self.camera.frame().filter(|f| f.valid())?;
        // The team's units (1.7.1-dev16: also while the controlled champion
        // is dead), and those the player's vision shows the team does not
        // (a click on one is a fog ping).
        let team = super::super::team_units();
        let mut units = self.movement.hover_units();
        units.retain(|u| !team.iter().any(|t| t.id == u.id));
        units.extend(team);
        let fog = |at: (u64, u64)| Clicked::Fog(at, places::lane_at(at));
        if let Some(world) = subject::minimap_point(frame, p) {
            // On the minimap: an enemy champion's icon under the cursor.
            let icon = units.iter().find(|u| {
                let s = frame.project_minimap(u.position);
                u.is_champion
                    && !u.friendly
                    && (s.0 - p.0).hypot(s.1 - p.1) <= subject::MINIMAP_ICON
            });
            return Some(match icon {
                Some(u) if super::super::team_sees(u.id) => (
                    Clicked::Enemy(Enemy {
                        entity: u.id,
                        index: call::brain_of(u.id).map(|b| b.1),
                    }),
                    u.position,
                ),
                Some(u) => (fog(u.position), u.position),
                None => (Clicked::Ground(self.ground_or_pit(world)), world),
            });
        }
        if self.camera.command_blocked(p) {
            return None;
        }
        let world = subject::field_point(frame, p)?;
        let under = crate::combat::picked(frame, p, &units, false, None)
            .first()
            .and_then(|id| units.iter().find(|u| u.id == *id).copied());
        let Some(u) = under else {
            return Some((Clicked::Ground(self.ground_or_pit(world)), world));
        };
        if !u.friendly && !super::super::team_sees(u.id) {
            return Some((fog(u.position), u.position));
        }
        let on = if u.friendly && u.is_champion {
            Clicked::Ally(u.id)
        } else if u.is_champion {
            Clicked::Enemy(Enemy {
                entity: u.id,
                index: call::brain_of(u.id).map(|b| b.1),
            })
        } else if u.is_tower {
            Clicked::Tower(u.id, places::nearest_lane(u.position))
        } else if let Some(pit) = places::pit_of(u.id) {
            Clicked::Monster(u.id, pit)
        } else {
            Clicked::Ground(self.ground(world))
        };
        Some((on, u.position))
    }
    /// The early-input path (`pre_update`): only while the ping is in use.
    pub(crate) fn ping_early(&self, keys: &mut Keys) {
        if !ping_key(*keys)
            && self
                .observations
                .lock()
                .is_ok_and(|o| !o.pings.input_pending())
        {
            return;
        }
        if let Ok(mut o) = self.observations.lock() {
            self.ping_input(&mut o, keys, true);
        }
    }
    /// Every driven window and the team strategy window end (once).
    pub(super) fn end_windows(&self, o: &mut ClientObservations) {
        super::super::walk::end_all(super::super::walk::End::Released, &self.logger);
        super::super::disengage::end_all(&self.logger);
        crate::native_adapter::team_call::stop();
        if std::mem::take(&mut o.pings.driving) {
            ping_orders::close(None);
            plan_call::end();
            o.pings.coming = None;
            self.logger.write("PING windows ended: control released");
        }
    }
    /// The key's input and the window for one frame (`apply_windows`,
    /// after the emote wheel). Returns the stack's box, which is not
    /// battlefield.
    pub(crate) fn ping_frame(
        &self,
        ctx: &mut StableClient<'_>,
        o: &mut ClientObservations,
        keys: &mut Keys,
        battlefield: bool,
    ) -> Option<Rect> {
        self.ping_input(o, keys, battlefield);
        let controls = battlefield && self.timing.client_controls(None);
        let now = crate::clock::now();
        if !controls {
            o.pings.mark = None;
            o.pings.stack = None;
            o.pings.coming = None;
        }
        // The windows end with control handed back to the AI (not with a
        // pause, a window over the field or a heartbeat gap, which also
        // clear `controls`): put back at each teammate's next think, the
        // team strategy at the next tick. Each also has its own cap.
        let handed_back = self.timing.client_session(None) && !self.timing.client_controls(None);
        if handed_back {
            self.end_windows(o);
        }
        self.ping_coming(o, now);
        if o.pings.mark.is_some_and(|m| m.alpha(now).is_none()) {
            o.pings.mark = None;
        }
        if o.pings.closing.as_ref().is_some_and(|c| {
            now.duration_since(c.at) >= wheel_draw::closing_span(c.fired.is_some())
        }) {
            o.pings.closing = None;
        }
        // The stack: this frame's answers; ended once its rows faded.
        let reference = o.pings.last.and_then(|l| l.reference);
        if let (Some(s), Some(r)) = (o.pings.stack.as_mut(), reference) {
            s.update(r.answers(), now);
        }
        if o.pings.stack.as_ref().is_some_and(|s| s.ended(now)) {
            o.pings.stack = None;
        }
        // The portraits the stack shows: the fight call's enemy, then each
        // teammate with a row.
        let faces = o.pings.stack.as_ref().map(|s| {
            let shown = s.shown(now);
            let target = o
                .pings
                .last
                .and_then(|l| l.enemy)
                .and_then(call::player_of)
                .and_then(|p| self.champion_name(p));
            let rows: [Option<String>; 5] = std::array::from_fn(|i| {
                let mate = shown[i].then(|| call::teammate(i as u8)).flatten();
                let name = mate.and_then(|(_, player)| self.champion_name(player));
                #[cfg(feature = "research")]
                if shown[i] && name.is_none() {
                    let node = stack::NODES[2 + i];
                    let due = o
                        .pings
                        .face_missing
                        .get(node)
                        .is_none_or(|at| crate::clock::since(at) >= Duration::from_secs(1));
                    if due {
                        o.pings.face_missing.insert(node, now);
                        self.logger.write(&format!(
                            "PING face node={node} name=none player={}",
                            mate.map_or("none".to_owned(), |(_, p)| p.to_string())
                        ));
                    }
                }
                name
            });
            (target, rows)
        });
        let show = controls && keys.focused;
        let frame = self.camera.frame().filter(|f| f.valid());
        // The pinged champion's position while the player sees him.
        let mark_at = o.pings.mark.and_then(|m| match m.on {
            On::Unit(id) => super::super::team_units()
                .into_iter()
                .find(|u| u.id == id)
                .map(|u| u.position),
            On::Point(p) => Some(p),
        });
        // Each recipient's champion, while his answer shows over it.
        let heads = o
            .pings
            .stack
            .as_ref()
            .map(|s| s.heads(now))
            .unwrap_or_default();
        let heads_at: [Option<(u64, u64)>; 5] = if heads.iter().any(Option::is_some) {
            let units = super::super::team_units();
            std::array::from_fn(|i| {
                let (entity, _) = heads[i].and_then(|_| call::teammate(i as u8))?;
                units.iter().find(|u| u.id == entity).map(|u| u.position)
            })
        } else {
            [None; 5]
        };
        let cursor = keys.cursor;
        o.pings.render(
            ctx,
            Frame {
                camera: frame,
                show,
                mark_at,
                heads: (heads, heads_at),
                cursor,
                faces,
                now,
            },
            &self.logger,
        );
        o.pings.bounds.map(|(x, y, w, h)| Rect { x, y, w, h })
    }
}
