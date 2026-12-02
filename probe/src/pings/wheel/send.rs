//! Sending a ping: the call to the team, the walks and retreats it starts,
//! and the 'coming' pings.
use super::*;
/// The ping's pin (a mark alone snaps onto open ground), its stack of
/// rows (a repeat keeps the stack), and what it was, for the next ping.
fn record_ping(
    o: &mut ClientObservations,
    choice: Choice,
    pin: On,
    reference: Option<Ref>,
    enemy: Option<usize>,
    repeat: Option<Last>,
    now: Instant,
) {
    // A mark alone snaps onto open ground; an order's pin stays where
    // the order is about.
    let pin = match (choice.order, pin) {
        (Order::Mark, On::Point(p)) => On::Point(
            o.pings
                .grid
                .as_deref()
                .and_then(|g| g.nearest_open(p))
                .unwrap_or(p),
        ),
        _ => pin,
    };
    o.pings.mark = Some(Mark {
        on: pin,
        glyph: choice.glyph,
        since: now,
    });
    let same_stack = repeat.is_some()
        || o.pings
            .last
            .is_some_and(|l| l.reference.is_some() && l.reference == reference);
    match (reference, o.pings.stack.as_mut()) {
        (Some(_), Some(s)) if same_stack => s.since = now,
        (Some(r), _) => {
            let mut stack = Stack::new(choice.glyph, now);
            // A Take call's rows wait for the team for its whole window.
            if matches!(r, Ref::Call(..)) {
                stack.wait = o.pings.call_wait;
            }
            o.pings.stack = Some(stack);
        }
        // A ping nobody hears: the ping row only.
        (None, _) => o.pings.stack = Some(Stack::new(choice.glyph, now)),
    }
    o.pings.last = Some(Last {
        choice,
        reference,
        enemy,
    });
}

/// A ping's log label: its number, the gesture and what it pointed at.
#[derive(Clone, Copy)]
struct Tag<'a> {
    n: u64,
    gesture: &'a str,
    what: &'a str,
}

impl Client {
    /// A take at a pit where this game version has the team's own call: the
    /// call lasts its window (longer while the monster is due), Serpen's early
    /// rule is lifted for it, and the stack waits for the team.
    fn start_take_call(
        &self,
        o: &mut ClientObservations,
        n: u64,
        take: Option<u8>,
        rule: Option<intent::PlanCall>,
        to: intent::Mask,
    ) -> (Option<Ref>, Option<usize>) {
        // Prepare (1.7.11-dev2): a monster not up but due within
        // the gate; the call lasts until 20 s after its spawn
        // (places' tag: Morgard 0, Serpen 1; the call's k: Serpen
        // 0, Morgard 1).
        let early = take
            .and_then(|k| super::super::places::prepare_in(1 - k.min(1)))
            .map_or(0, |(ticks, tps)| {
                ticks as usize * super::super::SECOND / tps.max(1) as usize
            });
        let window = crate::native_adapter::team_call::WINDOW_TICKS as usize + early;
        o.pings.call_wait = Duration::from_millis((window * 1000 / super::super::SECOND) as u64);
        self.logger.write(&format!(
            "PING n={n} call={} for {} s{} (the team's own call)",
            rule.map_or("", intent::PlanCall::text),
            window / super::super::SECOND,
            if early > 0 {
                format!(", prepare: spawns in {} s", early / super::super::SECOND)
            } else {
                String::new()
            }
        ));
        // Serpen before its first spawn: the team strategy's
        // early rule may forbid it (refusal 2), so the ping
        // allows it for the window (1.7.3-dev7), nothing more.
        if take == Some(0) {
            let plan = plan_call::request_for(intent::PlanCall::SerpenEarly, window);
            self.logger.write(&format!(
                "PING n={n} plan=serpen_early for {} s request={plan}",
                window / super::super::SECOND
            ));
        }
        o.pings.driving = true;
        (Some(Ref::Call(n, to)), None)
    }

    /// Otherwise the mod walks them there (spec 15.2), and at a pit the
    /// team's rule applies for a while (a Defend ends a Take's call window).
    fn walk_or_plan(
        &self,
        o: &mut ClientObservations,
        n: u64,
        send: ping_orders::Send,
        to: intent::Mask,
        rule: Option<intent::PlanCall>,
        serial: Option<u64>,
    ) -> (Option<Ref>, Option<usize>) {
        // Otherwise the mod walks them there (spec 15.2); the
        // stack shows the walk's rows.
        let walk = self.start_walk(n, send, to);
        // At a pit also the team's rule for a while; a Defend
        // ends a Take's call window.
        if let Some(rule) = rule {
            let plan = plan_call::request(rule);
            crate::native_adapter::team_call::stop();
            self.logger.write(&format!(
                "PING n={n} plan={} for {} s request={plan}",
                rule.text(),
                plan_call::WINDOW / super::super::SECOND
            ));
            o.pings.driving = true;
        }
        if walk {
            (Some(Ref::Walk(n)), None)
        } else {
            (serial.map(Ref::Order), None)
        }
    }

    /// A drive order (Retreat, Hold a lane, ...): its request window, and a
    /// Retreat also walks them away (at a pit it takes the Take back).
    fn send_drive(
        &self,
        o: &mut ClientObservations,
        tag: Tag<'_>,
        drive: ping_orders::Drive,
        to: intent::Mask,
        at: (u64, u64),
        now: Instant,
    ) -> (Option<Ref>, Option<usize>) {
        let Tag { n, gesture, what } = tag;
        let all = |to: intent::Mask| -> Vec<usize> { (0..5).filter(|i| to[*i]).collect() };
        let serial = ping_orders::post_window(drive, to);
        self.logger.write(&format!(
            "PING n={n} {gesture} {what} drive={} to={:?} request={}",
            drive.text(),
            all(to),
            serial.map_or("none".to_owned(), |s| s.to_string())
        ));
        o.pings.driving = true;
        let mut moved = [false; 5];
        if drive == ping_orders::Drive::Retreat {
            // A Retreat at the pit takes its Take back (1.7.13-dev2).
            if let Some(pit) = places::pit_at(at) {
                crate::native_adapter::team_call::stop_at(1 - pit.tag.min(1));
            }
            moved = self.start_disengage(n, super::super::disengage::Kind::Retreat, to);
        }
        if let (ping_orders::Drive::Hold { lane }, Some(serial)) = (drive, serial) {
            let pos = self.movement.cosmetic_anchor().and_then(|a| a.position);
            o.pings.coming = Some(Coming {
                serial,
                lane,
                to,
                since: now,
                last: now,
                gap: pos.map(|p| places::lane_gap(p, lane)),
            });
        }
        if moved.contains(&true) {
            (Some(Ref::Retreat(moved)), None)
        } else {
            (serial.map(Ref::Order), None)
        }
    }

    /// A ping: its order to the worker (or a repeat's refresh), the pin and
    /// the stack.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fire(
        &self,
        o: &mut ClientObservations,
        choice: Choice,
        pin: On,
        at: (u64, u64),
        gesture: &str,
        what: &str,
        now: Instant,
    ) {
        o.pings.serial += 1;
        let n = o.pings.serial;
        let live = o.pings.mark.is_some_and(|m| m.alpha(now).is_some());
        let repeat = o
            .pings
            .last
            .filter(|l| live && l.choice == choice && choice.order != Order::Mark);
        let all = |to: intent::Mask| -> Vec<usize> { (0..5).filter(|i| to[*i]).collect() };
        // A newer order to a teammate hands his walk back (spec 15.2); a fog
        // note, a mark or a team plan does not.
        let ordered: Option<intent::Mask> = match choice.order {
            Order::Fight(_) => Some([true; 5]),
            Order::Send(ping_orders::Send::Objective(_), to) | Order::Drive(_, to) => Some(to),
            Order::Missing { regroup, .. } => Some(regroup),
            _ => None,
        };
        if let Some(to) = ordered.filter(|_| repeat.is_none()) {
            super::super::walk::end_for(to, super::super::walk::End::Replaced, &self.logger);
            super::super::disengage::end_for(to, &self.logger);
        }
        let (reference, enemy) = match choice.order {
            Order::Fight(entity) => {
                // The worker refreshes a live call on the same enemy.
                let sent = call::request(entity);
                self.logger.write(&format!(
                    "PING n={n} {gesture} {what} order=fight request={}{}",
                    sent.map_or("none".to_owned(), |(serial, _)| serial.to_string()),
                    if repeat.is_some() {
                        " (repeat refreshed)"
                    } else {
                        ""
                    }
                ));
                (sent.map(|(s, _)| Ref::Fight(s)), Some(entity))
            }
            _ if repeat.is_some() => {
                self.logger.write(&format!(
                    "PING n={n} {gesture} {what} repeat refreshed: nothing new asked"
                ));
                (repeat.and_then(|l| l.reference), None)
            }
            Order::Send(send, to) => {
                // A pit order (Take since 1.7.2-dev10, Defend since
                // 1.7.3-dev1) is the team strategy's (`plan_call`): no
                // objective planted, the walk brings them.
                let pit =
                    matches!(send, ping_orders::Send::Objective(o) if o.pit_battle().is_some());
                let serial = (!pit).then(|| ping_orders::post(send, to)).flatten();
                self.logger.write(&format!(
                    "PING n={n} {gesture} {what} {} to={:?} request={}",
                    send.text(),
                    all(to),
                    serial.map_or("none".to_owned(), |s| s.to_string())
                ));
                let rule = intent::finish(choice.order, crate::native_adapter::ping_reach());
                // A take at a pit (1.7.3-dev6): the team's own objective
                // call, where this game version has it (`team_call`); the
                // game's play then brings them, so no walk and no team
                // strategy. Superseded 2026-11-06: the strategy and the walk
                // for every take (1.7.2-dev10 to 1.7.3-dev5), which stay
                // below for a Defend and where the call is not built.
                let take = rule.and_then(intent::PlanCall::take_pit);
                if let Some(k) = rule.and_then(intent::PlanCall::pit) {
                    super::super::play_watch::start(n, k);
                }
                if take.is_some_and(|k| crate::native_adapter::team_call::ping(n, k)) {
                    self.start_take_call(o, n, take, rule, to)
                } else {
                    self.walk_or_plan(o, n, send, to, rule, serial)
                }
            }
            Order::Drive(drive, to) => {
                self.send_drive(o, Tag { n, gesture, what }, drive, to, at, now)
            }
            Order::Missing {
                enemy,
                fog,
                regroup,
            } => {
                let f = ping_orders::Fog {
                    at,
                    enemy,
                    visible: self.seen_mask(),
                };
                let serial = ping_orders::post_missing(f, fog, regroup);
                self.start_disengage(n, super::super::disengage::Kind::Careful, regroup);
                self.logger.write(&format!(
                    "PING n={n} {gesture} {what} {} to={:?} drive=regroup to={:?} request={}",
                    ping_orders::Send::Fog(f).text(),
                    all(fog),
                    all(regroup),
                    serial.map_or("none".to_owned(), |s| s.to_string())
                ));
                o.pings.driving = true;
                (serial.map(Ref::Order), None)
            }
            Order::Fog(enemy, to) => {
                let send = ping_orders::Send::Fog(ping_orders::Fog {
                    at,
                    enemy,
                    visible: self.seen_mask(),
                });
                let serial = ping_orders::post(send, to);
                self.logger.write(&format!(
                    "PING n={n} {gesture} {what} {} to={:?} request={}",
                    send.text(),
                    all(to),
                    serial.map_or("none".to_owned(), |s| s.to_string())
                ));
                (serial.map(Ref::Order), None)
            }
            Order::Plan(plan, to) => {
                let serial = plan_call::request(plan);
                self.logger.write(&format!(
                    "PING n={n} {gesture} {what} plan={} for {} s request={serial}",
                    plan.text(),
                    plan_call::WINDOW / super::super::SECOND
                ));
                o.pings.driving = true;
                (Some(Ref::Plan(serial, to)), None)
            }
            Order::Mark => {
                self.logger.write(&format!(
                    "PING n={n} {gesture} {what} order=mark (nothing sent)"
                ));
                (None, None)
            }
        };
        record_ping(o, choice, pin, reference, enemy, repeat, now);
    }
    /// A take at a pit (Take here, the click on a pit or its monster): the
    /// walk (spec section 15.2) for every teammate in `to` who is not
    /// fighting; the fighters' rows busy. False for any other send, or with
    /// nobody to walk.
    pub(super) fn start_walk(&self, n: u64, send: ping_orders::Send, to: intent::Mask) -> bool {
        let ping_orders::Send::Objective(o) = send else {
            return false;
        };
        let Some(defend) = o.pit_battle() else {
            return false;
        };
        let Some(key) = self.movement.cosmetic_anchor().map(|a| a.key) else {
            return false;
        };
        let mut walkers = Vec::new();
        let mut excluded = Vec::new();
        for i in (0..5u8).filter(|i| to[usize::from(*i)]) {
            let Some((_, player)) = call::teammate(i) else {
                continue;
            };
            let hp = super::super::walk::health(player);
            if ping_orders::fighting(i) {
                excluded.push((i, ping_orders::Status::Busy));
            } else if let Some((now, ttd)) =
                hp.filter(|(now, ttd)| super::super::walk::low(*now, *ttd))
            {
                // Low at the ping (spec section 15.6): declined at once.
                excluded.push((i, ping_orders::Status::Declined));
                self.logger.write(&format!(
                    "PING walk n={n} to={i} player={player} declined hp={now:.0} ttd={}",
                    super::super::walk::ttd_text(ttd)
                ));
            } else {
                walkers.push((i, player));
            }
        }
        if walkers.is_empty() && excluded.is_empty() {
            return false;
        }
        let target = places::walk_target(o.tag());
        super::super::walk::start(
            key,
            n,
            o.tag(),
            defend,
            target,
            &walkers,
            &excluded,
            &self.logger,
        );
        true
    }
    /// Retreat or Enemy missing (1.7.2-dev8, `disengage.rs`): the window's
    /// input change for every teammate in `to`; the ones it addresses.
    pub(super) fn start_disengage(
        &self,
        n: u64,
        kind: super::super::disengage::Kind,
        to: intent::Mask,
    ) -> intent::Mask {
        let mut addressed = [false; 5];
        let Some(key) = self.movement.cosmetic_anchor().map(|a| a.key) else {
            return addressed;
        };
        let players: Vec<(u8, usize)> = (0..5u8)
            .filter(|i| to[usize::from(*i)])
            .filter_map(|i| call::teammate(i).map(|(_, player)| (i, player)))
            .collect();
        if !players.is_empty() {
            super::super::disengage::start(key, n, kind, &players, &self.logger);
        }
        for (i, _) in &players {
            addressed[usize::from(*i)] = true;
        }
        addressed
    }
    /// On my way's hold while the player is on the way: every
    /// [`COMING_EVERY`] the player's distance to the lane's centre line
    /// must have shrunk; it ends on arrival within [`COMING_NEAR`] of the
    /// laner it was sent to (his unit), or at [`COMING_FOR`]. The end goes
    /// to the worker, which puts the laner's flags back.
    pub(super) fn ping_coming(&self, o: &mut ClientObservations, now: Instant) {
        let Some(c) = o.pings.coming else {
            return;
        };
        let pos = self.movement.cosmetic_anchor().and_then(|a| a.position);
        let team = self.ping_team();
        let near = pos.and_then(|p| {
            (0..5)
                .filter(|i| c.to[*i])
                .filter_map(|i| team.pos[i])
                .map(|l| (p.0 as f32 - l.0 as f32).hypot(p.1 as f32 - l.1 as f32) / 1000.)
                .min_by(f32::total_cmp)
        });
        let gap = pos.map(|p| places::lane_gap(p, c.lane));
        let why = if now.saturating_duration_since(c.since) >= COMING_FOR {
            Some("10 s".to_owned())
        } else if let Some(g) = near.filter(|g| *g <= COMING_NEAR) {
            Some(format!("arrived gap={g:.0}"))
        } else if now.saturating_duration_since(c.last) >= COMING_EVERY {
            match (c.gap, gap) {
                (Some(before), Some(after)) if after < before => {
                    o.pings.coming = Some(Coming {
                        last: now,
                        gap,
                        ..c
                    });
                    None
                }
                _ => Some(format!(
                    "not coming lane_gap={}",
                    gap.map_or("?".to_owned(), |g| format!("{g:.0}"))
                )),
            }
        } else {
            None
        };
        if let Some(why) = why {
            ping_orders::close(Some(c.serial));
            self.logger.write(&format!(
                "PING coming ended n={} lane={}: {why}",
                c.serial, c.lane
            ));
            o.pings.coming = None;
        }
    }
    /// The champion name of a unit, from the Tab panel's sample.
    pub(super) fn champion_name(&self, player: usize) -> Option<String> {
        self.team
            .snapshot(self.timing.match_key())
            .into_iter()
            .find(|p| p.id == player)
            .map(|p| p.champion)
            .filter(|c| !c.is_empty())
    }
}
