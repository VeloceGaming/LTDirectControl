//! Keys to casts: reading the skill keys each frame, choosing the target, the
//! short wait for a busy champion, and what the game answered.
use super::*;
/// The aim's world point (world units x 1000) for a cursor at `at` (map
/// units). Past the map's border (1.7.8-dev5; the cast used to fail with
/// `aim-unavailable`) it is pulled back along the line from the champion
/// at `from` to the cursor until it is on the map, so a direction keeps
/// the cursor's direction and a ground skill lands on the edge in that
/// direction; without a position, the nearest point on the map.
pub(super) fn aim_point(at: (f32, f32), from: Option<(u64, u64)>) -> (u64, u64) {
    let edge = crate::map_edge::units();
    let inside = |p: (f32, f32)| (0.0..=edge).contains(&p.0) && (0.0..=edge).contains(&p.1);
    let point = match from {
        Some(f) if !inside(at) => {
            let f = (f.0 as f32 / 1000., f.1 as f32 / 1000.);
            // The largest share of the way from the champion that stays on
            // the map, axis by axis.
            let share = |a: f32, b: f32| {
                let d = b - a;
                if b < 0. && d != 0. {
                    (0. - a) / d
                } else if b > edge && d != 0. {
                    (edge - a) / d
                } else {
                    1.
                }
            };
            let t = share(f.0, at.0).min(share(f.1, at.1)).clamp(0., 1.);
            crate::camera::on_map((f.0 + (at.0 - f.0) * t, f.1 + (at.1 - f.1) * t))
        }
        _ => crate::camera::on_map(at),
    };
    (
        (point.0 * 1000.).round() as u64,
        (point.1 * 1000.).round() as u64,
    )
}
/// One line per skill press at the normal log level (the author, 2026-10-19:
/// buffering "feels not as easy" as League; this shows where presses wait):
/// the slot, the champion's native action at the press (2 walking, above 2
/// attacking or casting), the outcome, how long it waited, and whether it
/// was held while the champion was busy.
pub(super) fn cast_timing(request: &CastRequest, outcome: &str, reason: &str) -> String {
    format!(
        "CAST TIMING {} outcome={outcome}{}{}{} press_action={} wait_ms={} held_busy={} trace_id={}",
        NAMES[request.slot],
        if reason.is_empty() { "" } else { " reason=" },
        reason,
        request
            .target_from
            .map_or_else(String::new, |from| format!(" target={from}")),
        request
            .press_action
            .map_or_else(|| "?".to_owned(), |a| a.to_string()),
        request.at.elapsed().as_millis(),
        request.waiting,
        request.stamp.id
    )
}
pub(super) fn request_has_target(
    request: CastRequest,
    desc: Descriptor,
    actor: usize,
    units: &[Unit],
) -> bool {
    if desc.casting == 0 {
        let Some(target) = request.bound else {
            return false;
        };
        if target.target_id == actor {
            return matches!(desc.target, 0 | 1 | 4 | 10 | 11 | 12);
        }
        desc.target != 9
            && units
                .iter()
                .any(|u| u.id == target.target_id && eligible(desc.target, actor, u))
    } else {
        (request.self_cast && desc.casting == 1)
            || (!request.self_cast && (desc.casting == 3 || request.aim.is_some()))
    }
}

/// A quick-cast key released while aiming: the cast at the cursor.
fn release_cast(
    s: &mut State,
    keys: Keys,
    released: [bool; 3],
    action: &mut ClientAction,
    log: &Logger,
) {
    if let Some(slot) = s.release_slot.filter(|slot| released[*slot]) {
        s.release_slot = None;
        s.generation = s.generation.wrapping_add(1);
        let (bound, target_from) = s.press_binding(slot, keys.champion_only, false);
        s.pending = Some(CastRequest {
            stamp: crate::input_trace::Stamp::new(NAMES[slot]),
            slot,
            aim: s.aim,
            at: Instant::now(),
            normal_cast: true,
            generation: s.generation,
            champion_only: keys.champion_only,
            self_cast: false,
            waiting: false,
            press_action: s.native_action(),
            bound,
            target_from,
            holding: false,
        });
        action.new_cast = true;
        log.write(&format!(
            "ABILITY RELEASE {} cursor={:?}",
            NAMES[slot], keys.cursor
        ));
    }
}

/// A pending press taken for casting, with what was read with it.
struct Taken {
    request: CastRequest,
    desc: Option<Descriptor>,
    level: Option<usize>,
    cooldown: usize,
    native: Option<usize>,
    charge: Option<Charges>,
    locked: bool,
    live_aim: Option<Aim>,
}

/// The caster and the skill state a cast attempt is judged against.
#[derive(Clone, Copy)]
struct Situation<'a> {
    actor: usize,
    position: (u64, u64),
    units: &'a [Unit],
    busy: bool,
    learned: bool,
    charged: bool,
    locked: bool,
}

/// Why a cast attempt ended as it did, and for a target out of range
/// where to walk and how far it was (world units x 1000).
struct Attempt {
    reason: &'static str,
    approaching: Option<(u64, u64)>,
    distance: Option<u64>,
}

/// What a press becomes: its target (bound once, from the cursor or the
/// caster for a self-cast) and the input, sent only when the skill is
/// learned, the champion is free and the game's own check accepts it.
/// Otherwise `attempt` says why, and whether the champion walks into range.
fn try_cast(
    d: Descriptor,
    request: &mut CastRequest,
    at: &Situation<'_>,
    valid: &mut impl FnMut(&InputV1) -> bool,
    attempt: &mut Attempt,
) -> Option<InputV1> {
    let Situation {
        actor,
        position,
        units,
        busy,
        learned,
        charged,
        locked,
    } = *at;
    attempt.reason = "native-validation-rejected";
    let make = |target| InputV1::action(KINDS[request.slot], target);
    let target = if let Some(bound) = request.bound {
        bound
    } else {
        let target = if request.self_cast {
            match d.casting {
                0 => InputTargetV1::target(actor),
                1 => InputTargetV1::pos(position.0, position.1),
                _ => {
                    attempt.reason = "self-cast-unsupported";
                    return None;
                }
            }
        } else {
            match d.casting {
                0 if d.target == 4 => InputTargetV1::target(actor),
                0 => {
                    let aim = request.aim.or_else(|| {
                        attempt.reason = "aim-unavailable";
                        None
                    })?;
                    let mut hits = crate::combat::clicked_units(
                        aim.frame,
                        aim.cursor,
                        units,
                        request.champion_only,
                    );
                    // The caster last, as in `unit_at_cursor`.
                    hits.sort_by_key(|id| *id == actor);
                    // Try native-valid overlaps first; only semantically
                    // eligible hits may become a busy/approach intent.
                    let id = hits
                        .iter()
                        .copied()
                        .find(|id| valid(&make(InputTargetV1::target(*id))))
                        .or_else(|| {
                            hits.into_iter().find(|id| {
                                units
                                    .iter()
                                    .any(|u| u.id == *id && eligible(d.target, actor, u))
                            })
                        })
                        .or_else(|| {
                            attempt.reason = "cursor-missed-eligible-target";
                            None
                        })?;
                    InputTargetV1::target(id)
                }
                1 => {
                    let aim = request.aim.or_else(|| {
                        attempt.reason = "aim-unavailable";
                        None
                    })?;
                    InputTargetV1::pos(aim.world.0, aim.world.1)
                }
                2 => {
                    let aim = request.aim.or_else(|| {
                        attempt.reason = "aim-unavailable";
                        None
                    })?;
                    let x = aim.world.0 as i64 - position.0 as i64;
                    let y = aim.world.1 as i64 - position.1 as i64;
                    if x == 0 && y == 0 {
                        attempt.reason = "zero-direction";
                        return None;
                    }
                    InputTargetV1::dir(x, y)
                }
                _ => InputTargetV1::NONE,
            }
        };
        // Retain a unit identity or world point, never a cursor hit
        // search on each retry. Directions are rebuilt at cast start.
        if d.casting != 2 {
            request.bound = Some(target);
        }
        target
    };
    if target.kind == 1
        && target.target_id != actor
        && !units.iter().any(|u| u.id == target.target_id)
    {
        // usize::MAX is a press that found no target, not a lost one.
        attempt.reason = if target.target_id == usize::MAX {
            "no-target"
        } else {
            "bound-target-disappeared"
        };
        return None;
    }
    let input = make(target);
    if learned && !busy && valid(&input) {
        attempt.reason = "dispatched";
        return Some(input);
    }
    if locked {
        attempt.reason = "locked-by-game";
    } else if !learned {
        attempt.reason = "unlearned";
    } else if !charged {
        attempt.reason = "no-charge-or-cooldown";
    } else if busy {
        attempt.reason = "native-action-busy";
    }
    if learned && charged && d.casting == 0 && target.target_id != actor {
        let unit = units
            .iter()
            .find(|u| u.id == target.target_id && eligible(d.target, actor, u))
            .or_else(|| {
                attempt.reason = "bound-target-no-longer-eligible";
                None
            })?;
        let reach = d.range.saturating_add(unit.radius);
        let dx = position.0.abs_diff(unit.position.0) as u128;
        let dy = position.1.abs_diff(unit.position.1) as u128;
        attempt.distance = Some((dx * dx + dy * dy).isqrt() as u64);
        // Recently-attacked restrictions have no stable query. Never
        // start chasing such a target from an unvalidated request.
        if d.target != 9 && dx * dx + dy * dy > u128::from(reach).pow(2) {
            attempt.approaching = Some(unit.position);
            attempt.reason = "walking-into-range";
        }
    }
    None
}

/// The banner text for a cast outcome and the refused tile's chip.
fn refusal_text(
    slot: usize,
    sent: bool,
    level: Option<usize>,
    cooldown: usize,
    desc: Option<Descriptor>,
) -> (Option<String>, Option<crate::hud_draw::Chip>) {
    // The banner's text for this outcome. A refusal with no reason the
    // player can act on has none since 1.6.0-dev5 (it was a debugging
    // aid); its log lines, sound and red flash stay.
    // The status text and the refused skill tile's chip (1.7.9-dev9;
    // none while cooling down: the tile counts down).
    use crate::hud_draw::{Chip, ChipKind};
    let (key, need) = (NAMES[slot], [1, 3, 5][slot]);
    let (message, chip) = if sent {
        (Some(format!("{key} cast sent")), None)
    } else if level.is_some_and(|l| l < need) {
        let text = crate::lang::trf("{key}: Lv {level}", &[("key", &key), ("level", &need)]);
        (Some(text), Some(ChipKind::Level(need as u8)))
    } else if cooldown > 0 {
        (Some(format!("{key}: {:.1}s", cooldown as f32 / 60.)), None)
    } else if desc.is_none() {
        let text = crate::lang::trf(
            "{key} unavailable: current ability data not ready",
            &[("key", &key)],
        );
        (Some(text), Some(ChipKind::NotReady))
    } else if desc.is_some_and(|d| d.casting == 0 && d.target == 2) {
        let text = crate::lang::trf("{key} needs an ally under crowd control", &[("key", &key)]);
        (Some(text), Some(ChipKind::NeedsAlly))
    } else {
        (None, None)
    };
    let chip = chip.map(|kind| Chip { slot, kind });
    (message, chip)
}

impl Abilities {
    /// The skill keys pressed this frame: an unavailable press flashes its
    /// tile; a preview press enters aiming (release or left-click casts); any
    /// other press is the one pending cast (R > W > Q in one frame).
    fn press_skills(
        &self,
        s: &mut State,
        keys: Keys,
        edges: [bool; 3],
        action: &mut ClientAction,
        log: &Logger,
    ) {
        for (slot, edge) in edges.into_iter().enumerate() {
            if !edge {
                continue;
            }
            // A normal-cast press can enter aiming without reaching the worker.
            // Give unavailable presses the same visual cue; leave input alone.
            let unlearned = s.level.is_some_and(|l| l < [1, 3, 5][slot]);
            let no_effect = s
                .metadata
                .as_ref()
                .is_some_and(|m| m.at.elapsed() <= FRESH && m.skills[slot].is_none());
            let ready = s.fresh_charges(slot).map_or(s.cooldowns[slot] == 0, |c| {
                c.remaining(s.cooldowns[slot]) > 0
            });
            if unlearned || no_effect || !ready {
                s.denied_at[slot] = Some(Instant::now());
            }
            let preview = if keys.mapped {
                keys.previews[slot] || keys.cast_modes[slot] != 0
            } else {
                keys.shift || self.1
            };
            let self_cast = if keys.mapped {
                keys.self_casts[slot]
            } else {
                keys.alt
            };
            if preview && !self_cast {
                s.cancel_logged("new-aiming-command", log);
                s.preview = Some(slot);
                if (keys.mapped && keys.cast_modes[slot] == 2 && !keys.previews[slot])
                    || (!keys.mapped && self.1 && !keys.shift)
                {
                    s.release_slot = Some(slot);
                }
                action.disarm_attack_move = true;
                log.write(&format!(
                    "ABILITY AIMING {} selected; release keeps mode; left-click confirms",
                    NAMES[slot]
                ));
            } else {
                s.cancel_logged("newer-skill", log);
                action.disarm_attack_move = true;
                action.new_cast = true;
                let self_cast = if keys.mapped {
                    keys.self_casts[slot]
                } else {
                    keys.alt
                };
                let (bound, target_from) = s.press_binding(slot, keys.champion_only, self_cast);
                // One pending cast; simultaneous polled edges use R > W > Q.
                s.pending = Some(CastRequest {
                    stamp: crate::input_trace::Stamp::new(NAMES[slot]),
                    slot,
                    aim: s.aim,
                    at: Instant::now(),
                    normal_cast: false,
                    generation: s.generation,
                    champion_only: keys.champion_only,
                    self_cast,
                    waiting: false,
                    press_action: s.native_action(),
                    bound,
                    target_from,
                    holding: false,
                });
                log.write(&format!(
                    "ABILITY PRESS {} cursor={:?}",
                    NAMES[slot], keys.cursor
                ));
            }
        }
    }

    pub fn update(
        &self,
        keys: Keys,
        active: bool,
        camera: &crate::camera::CameraControl,
        log: &Logger,
    ) -> ClientAction {
        let Ok(mut s) = self.0.lock() else {
            return ClientAction::default();
        };
        let mut action = ClientAction::default();
        let armed = active && s.active && keys.focused && s.focused;
        let edges = std::array::from_fn::<_, 3, _>(|i| keys.abilities[i] && !s.previous[i]);
        let released = std::array::from_fn::<_, 3, _>(|i| !keys.abilities[i] && s.previous[i]);
        let right_down = keys.right || keys.attack_click;
        let right_click = right_down && !s.previous_right;
        let left_click = keys.left && !s.previous_left;
        let recall = keys.recall && !s.previous_recall;
        let attack_move = keys.attack_move && !s.previous_attack_move;
        s.previous_right = keys.right || keys.attack_click;
        s.previous_left = keys.left;
        s.previous_recall = keys.recall;
        s.previous_attack_move = keys.attack_move;
        s.previous = keys.abilities;
        s.active = active;
        s.focused = keys.focused;
        s.champion_only = keys.champion_only;
        s.updated = Some(Instant::now());
        if active && keys.focused && keys.emote_capture {
            return action;
        }
        let from = s.position;
        s.aim = keys
            .cursor
            .filter(|p| !camera.command_blocked(*p))
            .and_then(|cursor| {
                let frame = camera.frame()?;
                Some(Aim {
                    world: aim_point(frame.unproject_free(cursor)?, from),
                    frame,
                    cursor,
                })
            });
        if !armed
            || keys.stop
            || keys.escape
            || keys.release
            || s.position.is_none()
            || recall
            || attack_move
        {
            let reason = if !armed {
                "control-inactive-or-focus-changed"
            } else if keys.stop {
                "stop"
            } else if keys.escape {
                "escape"
            } else if keys.release {
                "return-to-ai"
            } else if s.position.is_none() {
                "actor-unavailable"
            } else if recall {
                "recall"
            } else {
                "attack-move"
            };
            s.cancel_logged(reason, log);
            s.denied_at = [None; 3];
            return action;
        }
        let ability_pressed = edges.into_iter().any(|edge| edge);
        // Physical polling cannot order two edges inside the same frame. A new
        // skill wins this tie; a later click still cancels the retained skill.
        // A later right-click cancels aiming and walking into range for a
        // skill, but not a skill already pressed that waits for the
        // champion's current action or for the game's answer: it fires when
        // the champion is free and the move carries on (the author,
        // 2026-10-19; 1.4.1 logs showed about 10 skills in two matches
        // cancelled by a right-click 6-50 ms after the key).
        if right_click && !ability_pressed {
            let approaching = s.wait_state.is_some_and(|(_, _, approaching)| approaching);
            if (s.pending.is_none() && s.dispatched.is_none()) || approaching {
                s.cancel_logged("later-right-click", log);
            }
            return action;
        }
        self.press_skills(&mut s, keys, edges, &mut action, log);
        release_cast(&mut s, keys, released, &mut action, log);
        if left_click && !ability_pressed && s.aim.is_some() {
            if let Some(slot) = s.preview {
                s.release_slot = None;
                s.generation = s.generation.wrapping_add(1);
                let self_cast = if keys.mapped {
                    keys.self_casts[slot]
                } else {
                    keys.alt
                };
                let (bound, target_from) = s.press_binding(slot, keys.champion_only, self_cast);
                s.pending = Some(CastRequest {
                    stamp: crate::input_trace::Stamp::new(NAMES[slot]),
                    slot,
                    aim: s.aim,
                    at: Instant::now(),
                    normal_cast: true,
                    generation: s.generation,
                    champion_only: keys.champion_only,
                    self_cast,
                    waiting: false,
                    press_action: s.native_action(),
                    bound,
                    target_from,
                    holding: false,
                });
                action.left_reserved = true;
                action.new_cast = true;
                log.write(&format!(
                    "ABILITY CONFIRM {} cursor={:?}",
                    NAMES[slot], keys.cursor
                ));
            }
        }
        action
    }
    /// The pending press, if it may still be cast (control active, the same
    /// match and champion, a fresh client frame, inside the buffer), with
    /// the skill's data and the champion's state read under the same lock.
    fn take_pending(&self, key: MatchKey, actor: usize, log: &Logger) -> Option<Taken> {
        let mut s = self.0.lock().ok()?;
        let request = s.pending.take()?;
        if !s.active
            || !s.focused
            || s.key != Some(key)
            || s.actor != Some(actor)
            || s.updated.is_none_or(|t| t.elapsed() > FRESH)
            || request.at.elapsed() > BUFFER
        {
            let reason = if !s.active || !s.focused {
                "control-inactive-or-focus-changed"
            } else if s.key != Some(key) || s.actor != Some(actor) {
                "identity-changed"
            } else if request.at.elapsed() > BUFFER {
                "buffer-expired"
            } else {
                "client-heartbeat-stale"
            };
            log.write(&cast_timing(&request, "dropped", reason));
            log.write(&format!(
                "ABILITY DROP {} trace_id={} reason={reason} age_ms={} waiting={} bound={:?}",
                NAMES[request.slot],
                request.stamp.id,
                request.at.elapsed().as_millis(),
                request.waiting,
                request.bound
            ));
            s.wait_state = None;
            return None;
        }
        let desc = s
            .metadata
            .as_ref()
            .filter(|m| m.actor == actor && m.key == key && m.at.elapsed() <= FRESH)
            .and_then(|m| m.skills[request.slot]);
        Some(Taken {
            request,
            desc,
            level: s.level,
            cooldown: s.cooldowns[request.slot],
            native: s.native_action(),
            charge: s.fresh_charges(request.slot),
            locked: s.fresh_locked(request.slot),
            live_aim: s.aim,
        })
    }
    pub fn take_input(
        &self,
        key: MatchKey,
        actor: usize,
        position: (u64, u64),
        units: &[Unit],
        mut valid: impl FnMut(&InputV1) -> bool,
        log: &Logger,
    ) -> Option<InputV1> {
        let Taken {
            mut request,
            desc,
            level,
            cooldown,
            native,
            charge,
            locked,
            live_aim,
        } = self.take_pending(key, actor, log)?;
        // A press that needs a crowd-controlled target and found none waits
        // up to `CONTROLLED_HOLD` for one near the live cursor (e.g. a stun
        // still in flight), sending nothing meanwhile; then it is denied.
        if let Some(d) = desc.filter(|d| d.casting == 0 && needs_control(d.target)) {
            if matches!(request.target_from, Some("none" | "uncontrolled")) {
                let found = live_aim
                    .map(|aim| unit_at_cursor(aim, units, actor, d.target, request.champion_only))
                    .filter(|(id, _)| *id != usize::MAX);
                if let Some((id, _)) = found {
                    request.bound = Some(InputTargetV1::target(id));
                    request.target_from = Some("held");
                    log.write(&format!(
                        "ABILITY HOLD {} trace_id={} found target={id} after_ms={}",
                        NAMES[request.slot],
                        request.stamp.id,
                        request.at.elapsed().as_millis()
                    ));
                } else if request.at.elapsed() < CONTROLLED_HOLD {
                    let mut s = self.0.lock().ok()?;
                    if s.generation == request.generation && s.pending.is_none() {
                        if !request.holding {
                            request.holding = true;
                            log.write(&format!(
                                "ABILITY HOLD {} trace_id={} waiting for a controlled target ({})",
                                NAMES[request.slot],
                                request.stamp.id,
                                request.target_from.unwrap_or("none")
                            ));
                        }
                        s.pending = Some(request);
                    }
                    return None;
                }
            }
        }
        let busy = native.is_some_and(|action| action > 2);
        let charged = charge.map_or(cooldown == 0, |c| c.remaining(cooldown) > 0);
        // Never send a skill that is not learned yet: the game's own input
        // check accepts one, and casting some stopped the match (seen in game
        // on 0.6.5 and 0.6.4: Crossbowman W, Dynamo R before they unlocked).
        let learned = !locked && level.is_none_or(|l| l >= [1, 3, 5][request.slot]);
        let mut attempt = Attempt {
            reason: "metadata-unavailable-or-stale",
            approaching: None,
            distance: None,
        };
        let situation = Situation {
            actor,
            position,
            units,
            busy,
            learned,
            charged,
            locked,
        };
        let result =
            desc.and_then(|d| try_cast(d, &mut request, &situation, &mut valid, &mut attempt));
        let Attempt {
            reason,
            approaching,
            distance,
        } = attempt;
        let retain = result.is_none()
            && desc.is_some()
            && learned
            && charged
            && (approaching.is_some()
                || ((busy || (native.is_some() && !request.waiting))
                    && request_has_target(request, desc.unwrap(), actor, units)));
        let (message, chip) = refusal_text(request.slot, result.is_some(), level, cooldown, desc);
        if let Ok(mut s) = self.0.lock() {
            // A newer command can arrive while native validation is running.
            // Do not deliver the stale request or dismiss a newer aiming mode.
            if s.generation != request.generation {
                log.write(
                    "ABILITY CANCEL stale request; newer client command arrived during validation",
                );
                return None;
            }
            if retain {
                let wait_state = (request.stamp.id, native, approaching.is_some());
                if s.wait_state != Some(wait_state) {
                    log.write(&format!("ABILITY WAIT {} trace_id={} reason={reason} native_action={:?} busy={busy} approaching={approaching:?} bound={:?} world={:?}", NAMES[request.slot], request.stamp.id, wait_state.1, request.bound, request.aim.map(|a| a.world)));
                    s.wait_state = Some(wait_state);
                }
                request.waiting = true;
                if approaching.is_some() && !busy {
                    request.at = Instant::now();
                }
                s.pending = Some(request);
            }
            if (result.is_some() || retain) && request.normal_cast {
                s.preview = None;
            }
            if !retain {
                s.wait_state = None;
                // No text clears the last one, as a new text replaced it.
                s.message = message.map(|m| (m, Instant::now()));
                s.chip = chip.map(|c| (c, Instant::now()));
                if result.is_none() {
                    s.denied_at[request.slot] = Some(Instant::now());
                    log.write(&cast_timing(&request, "denied", reason));
                }
            }
            if result.is_some() {
                s.dispatched = Some(request);
            }
        } else {
            return None;
        }
        if !retain && result.is_none() && learned {
            // Lock-free: the client frame plays the denied sound.
            crate::ui_sound::cast_denied();
        }
        if !retain {
            log.write(&format!(
                "ABILITY RESULT {} trace_id={} reason={reason} native_action={:?} cooldown={cooldown} charged={charged} learned={learned} waiting={} bound={:?} normal_cast={} self_cast={} champion_only={} descriptor={desc:?} input={result:?} aim_world={:?} actor_position={position:?} target_distance={distance:?}; dispatched requests await native acknowledgement",
                NAMES[request.slot], request.stamp.id, native, request.waiting, request.bound, request.normal_cast, request.self_cast, request.champion_only, request.aim.map(|a| a.world)
            ));
        }
        result.or_else(|| {
            retain.then(|| {
                let goal = if busy {
                    position
                } else {
                    approaching.unwrap_or(position)
                };
                InputV1::move_to(goal.0, goal.1)
            })
        })
    }

    /// Native point/direction variants initialize all three target words.
    /// Do not read inactive payload words of a target/None enum for tracing.
    pub fn trace_point_stamp(&self, slot: usize) -> Option<crate::input_trace::Stamp> {
        let s = self.0.lock().ok()?;
        let request = s
            .dispatched
            .filter(|r| r.slot == slot && r.generation == s.generation)?;
        let descriptor = s.metadata.as_ref()?.skills[slot]?;
        matches!(descriptor.casting, 1 | 2).then_some(request.stamp)
    }
    pub fn dispatched_stamp(&self, kind: u32) -> Option<crate::input_trace::Stamp> {
        let s = self.0.lock().ok()?;
        let request = s.dispatched?;
        (KINDS[request.slot].code() == kind).then_some(request.stamp)
    }
    /// Called immediately around the real native skill consumer. Validation
    /// accepts a command shape; spending cooldown confirms execution.
    pub fn acknowledge_native(
        &self,
        key: MatchKey,
        actor: usize,
        slot: usize,
        spent: bool,
        action: usize,
        log: &Logger,
    ) {
        let Ok(mut s) = self.0.lock() else { return };
        let Some(mut request) = s.dispatched else {
            return;
        };
        if s.key != Some(key)
            || s.actor != Some(actor)
            || request.slot != slot
            || request.generation != s.generation
        {
            return;
        }
        s.dispatched = None;
        if spent {
            log.write(&cast_timing(&request, "cast", ""));
            log.write(&format!(
                "ABILITY EXECUTED {} native cooldown spent; action={action} trace_id={} capture_age_us={}",
                NAMES[slot], request.stamp.id, request.stamp.at.elapsed().as_micros()
            ));
        } else if action > 2 && request.at.elapsed() <= BUFFER {
            request.waiting = true;
            s.pending = Some(request);
            log.write(&format!(
                "ABILITY RETRY {} trace_id={} native busy action={action}; original intent retained",
                NAMES[slot], request.stamp.id
            ));
        } else {
            crate::ui_sound::cast_denied();
            s.denied_at[slot] = Some(Instant::now());
            // No banner text since 1.6.0-dev5 (a debugging aid); clear the
            // last one, as the refusal's text replaced it before.
            s.message = None;
            s.chip = None;
            log.write(&cast_timing(
                &request,
                "refused",
                "native-consumer-did-not-spend-cooldown",
            ));
            log.write(&format!(
                "ABILITY REJECTED {} trace_id={} reason=native-consumer-did-not-spend-cooldown action={action} age_ms={} waiting={} bound={:?}",
                NAMES[slot], request.stamp.id, request.at.elapsed().as_millis(), request.waiting, request.bound
            ));
        }
    }
}
