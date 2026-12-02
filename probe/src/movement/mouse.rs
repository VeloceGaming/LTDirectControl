//! The mouse each frame: clicks become orders, held buttons follow the
//! cursor, and a click while aiming a skill confirms the cast.
use super::*;
/// A plain left-click at the cursor, running or paused: outside UI areas
/// and the minimap, it selects the unit there or, on empty ground, clears
/// the selection or closes an open shop.
pub(super) fn plain_click(s: &State, camera: &crate::camera::CameraControl, keys: Keys) {
    let (Some(frame), Some(p)) = (camera.frame(), keys.cursor) else {
        return;
    };
    if camera.command_blocked(p) || frame.minimap.contains(p) {
        return;
    }
    let units = if s.champion_position.is_some() {
        &s.hover_units
    } else {
        &s.dead_units
    };
    let id = crate::combat::clicked_units(frame, p, units, false)
        .first()
        .copied();
    let shop_open = crate::ui_state::SHOP_OPEN.load(std::sync::atomic::Ordering::Relaxed);
    match plain_left_click(id, shop_open) {
        LeftClick::Select(id) => crate::stats_panel::select(id),
        LeftClick::CloseShop => {
            crate::ui_state::SHOP_CLOSE.store(true, std::sync::atomic::Ordering::Relaxed)
        }
    }
}
pub(super) fn plain_left_click(unit: Option<usize>, shop_open: bool) -> LeftClick {
    match unit {
        None if shop_open => LeftClick::CloseShop,
        unit => LeftClick::Select(unit),
    }
}

impl Movement {
    #[cfg(test)]
    pub fn update_mouse(
        &self,
        keys: Keys,
        active: bool,
        camera: &crate::camera::CameraControl,
        log: &Logger,
    ) {
        self.update_mouse_with_cast(keys, active, camera, log, false, false);
    }
    pub fn update_mouse_with_cast(
        &self,
        keys: Keys,
        active: bool,
        camera: &crate::camera::CameraControl,
        log: &Logger,
        left_reserved: bool,
        paused: bool,
    ) {
        let Ok(mut s) = self.state.lock() else { return };
        s.hover_keys = active.then_some(keys);
        s.champion_only = keys.champion_only;
        let focus_returned = keys.focused && !s.mouse_focused;
        let right_down = keys.right || keys.attack_click;
        // A press the poll missed is a click too (`mouse_presses`).
        let presses = keys.presses;
        let click = (right_down && !s.previous_right || presses.right) && !focus_returned;
        let held = right_down && s.previous_right && !focus_returned;
        if !held {
            s.right_hold = None;
        }
        let stop = keys.stop && !s.previous_stop && !focus_returned;
        let left_click =
            (keys.left && !s.previous_left || presses.left) && !focus_returned && !left_reserved;
        let arm = keys.attack_move && !s.previous_attack_move && !focus_returned;
        let recall = keys.recall && !s.previous_recall && !focus_returned;
        s.mouse_focused = keys.focused;
        s.previous_right = keys.right || keys.attack_click;
        s.previous_stop = keys.stop;
        s.previous_left = keys.left;
        s.previous_attack_move = keys.attack_move;
        s.previous_recall = keys.recall;
        let keys = presses.applied(keys);
        if !active || !keys.focused || keys.emote_capture || stop || keys.escape || recall {
            s.right_hold = None;
        }
        if !active {
            s.clicks.clear();
            s.target = None;
            s.route.clear();
            s.marker = None;
            s.attack_move_armed = false;
            s.pending_recall = None;
            s.command_stamp = None;
            s.cancel_recall = false;
            s.manual_release = None;
            // During a pause the units stand still: keep the last list, so a
            // plain left-click can still tell a unit from empty ground (the
            // author, 2026-10-21: selecting and closing the shop work in every
            // pause, including the shop's own).
            if paused {
                if left_click && keys.focused && !keys.emote_capture {
                    plain_click(&s, camera, keys);
                }
            } else {
                s.hover_units.clear();
                s.hover_updated = None;
                s.hover_actor = None;
            }
            return;
        }
        if !keys.focused {
            s.attack_move_armed = false;
            s.pending_recall = None;
            return;
        }
        if keys.emote_capture {
            return;
        }
        if stop || keys.escape {
            s.target = None;
            s.route.clear();
            s.marker = None;
            s.attack_move_armed = false;
            s.pending_recall = None;
            if stop || keys.escape {
                s.cancel_recall = true;
            }
            if stop {
                s.manual_release = Some(Instant::now());
                s.command_stamp = Some(crate::input_trace::Stamp::new("S"));
                log.write("MANUAL STOP S; cancel selected champion movement");
            }
        } else {
            if recall && !click && !arm {
                s.target = None;
                s.route.clear();
                s.marker = None;
                s.attack_move_armed = false;
                s.cancel_recall = false;
                s.manual_release = None;
                s.pending_recall = Some(Instant::now());
                s.command_stamp = Some(crate::input_trace::Stamp::new("B"));
                log.write(
                    "RECALL PRESS B; previous order cleared; one native return request queued",
                );
                return;
            }
            if arm {
                s.attack_move_armed = true;
                s.pending_recall = None;
                s.cancel_recall = true;
                log.write("MANUAL ATTACK_MOVE armed; left-click to choose destination");
            }
            // Like League: a plain left-click selects the unit under the
            // cursor for the stats frame; empty ground clears it. UI areas,
            // the minimap and an armed attack-move keep the click. With the
            // shop open, empty ground closes the shop instead and the
            // selection stays (the author, 2026-10-21).
            if left_click && !s.attack_move_armed {
                plain_click(&s, camera, keys);
            }
            let attack_click = s.attack_move_armed && left_click;
            let attack_move = attack_click || (click && keys.attack_click);
            // Holding right-click repeats a ground order to the cursor; it
            // never turns into an attack on a unit the cursor passes over.
            let repeat = !click
                && !attack_move
                && s.right_hold
                    .is_some_and(|(_, at)| at.elapsed() >= HOLD_REPEAT);
            if repeat {
                let (held_attack_move, _) = s.right_hold.expect("checked above");
                s.right_hold = Some((held_attack_move, Instant::now()));
                let frame = camera.frame();
                let minimap_target =
                    frame.and_then(|f| keys.cursor.and_then(|p| f.unproject_minimap(p)));
                let target = minimap_target.or_else(|| {
                    keys.cursor
                        .filter(|p| !camera.command_blocked(*p))
                        .and_then(|p| frame.and_then(|f| f.unproject_order(p)))
                });
                // An enemy under the cursor of a held move is attacked, as a
                // click on it would be; attack-move picks its own targets.
                let hit = (!held_attack_move && minimap_target.is_none() && target.is_some())
                    .then(|| {
                        s.units_updated
                            .filter(|t| t.elapsed() <= Duration::from_millis(250))
                            .and_then(|_| {
                                crate::combat::clicked_unit(
                                    frame?,
                                    keys.cursor?,
                                    &s.units,
                                    keys.champion_only,
                                )
                            })
                    })
                    .flatten();
                if let Some(id) = hit {
                    s.repeat_attack(id);
                } else if let Some(target) = target {
                    s.repeat_order(target, held_attack_move, minimap_target.is_some());
                }
                return;
            }
            if !click && !attack_move {
                return;
            }
            if click {
                s.attack_move_armed = false;
                s.pending_recall = None;
            }
            let frame = camera.frame();
            let minimap_target =
                frame.and_then(|f| keys.cursor.and_then(|p| f.unproject_minimap(p)));
            let target = minimap_target.or_else(|| {
                keys.cursor
                    .filter(|p| !camera.command_blocked(*p))
                    .and_then(|p| frame.and_then(|f| f.unproject_order(p)))
            });
            if let Some(target) = target {
                let hit = minimap_target
                    .is_none()
                    .then(|| {
                        s.units_updated
                            .filter(|t| t.elapsed() <= Duration::from_millis(250))
                            .and_then(|_| {
                                crate::combat::clicked_unit(
                                    frame?,
                                    keys.cursor?,
                                    &s.units,
                                    keys.champion_only,
                                )
                            })
                    })
                    .flatten();
                let order = if let Some(id) = hit.filter(|_| !keys.attack_click) {
                    Order::Attack(id)
                } else if attack_click {
                    Order::AttackClick(target)
                } else if attack_move {
                    Order::AttackMove(target)
                } else {
                    Order::Move(target)
                };
                // A unit click already has sprite feedback. Use the same body
                // picker at click time, including allies, rather than the next
                // frame's hover (which may have moved away by then).
                let clicked_body = hit.is_some()
                    || (minimap_target.is_none()
                        && s.hover_updated
                            .is_some_and(|t| t.elapsed() <= Duration::from_millis(250))
                        && frame.zip(keys.cursor).is_some_and(|(f, cursor)| {
                            crate::combat::clicked_units(
                                f,
                                cursor,
                                &s.hover_units,
                                keys.champion_only,
                            )
                            .into_iter()
                            .any(|id| Some(id) != s.hover_actor)
                        }));
                // A direct attack is laid over the walk in progress; whether
                // the walk continues beside it is decided each tick.
                let carried = match (order, s.target) {
                    (
                        Order::Attack(_),
                        Some(Order::Move(_) | Order::AttackMove(_) | Order::AttackClick(_)),
                    ) => s.target,
                    (Order::Attack(_), Some(Order::Attack(_))) => s.carry,
                    _ => None,
                }
                .map(|walk| (walk, std::mem::take(&mut s.route)));
                s.carry = None;
                s.target = Some(order);
                s.attack_click = match order {
                    Order::Attack(id) => Some((id, Instant::now())),
                    _ => None,
                };
                let label = if attack_move {
                    "A-click"
                } else {
                    "right-click"
                };
                s.command_stamp = Some(crate::input_trace::Stamp::press(label, &presses));
                s.route.clear();
                if matches!(order, Order::Move(_)) {
                    if let (Some(grid), Some(start)) = (&s.navigation, s.champion_position) {
                        if let Some(route) = grid.route(start, target) {
                            if let Some(end) = route.last().copied() {
                                s.target = Some(Order::Move(end));
                            }
                            s.route = route.into();
                        } else {
                            s.target = None;
                            s.route.clear();
                            log.write("MANUAL MOVE no traversable map route; command ignored");
                        }
                    }
                }
                if let Some((walk, route)) = carried {
                    s.carry = Some(walk);
                    s.route = route;
                }
                s.cancel_recall = true;
                s.attack_move_armed = false;
                s.right_hold = match order {
                    Order::Move(_) if click => Some((false, Instant::now())),
                    Order::AttackMove(_) if click => Some((true, Instant::now())),
                    _ => None,
                };
                s.manual_release = matches!(s.target, Some(Order::Move(_))).then(Instant::now);
                s.marker = s.target.map(|order| match order {
                    Order::Move(p) => p,
                    _ => target,
                });
                s.clicks.clear();
                if let Some(position) = s.marker.filter(|_| !clicked_body) {
                    s.clicks.push_back(ClickFeedback {
                        position,
                        attack: !matches!(order, Order::Move(_)),
                        minimap: minimap_target.is_some(),
                        at: Instant::now(),
                    });
                }
                log.write(&format!(
                    "MANUAL CLICK player={:?} order={order:?} champion_only={} cursor={:?} target={target:?} camera={frame:?}",
                    s.selection.selected().map(|p| p.player),
                    keys.champion_only,
                    keys.cursor
                ));
            } else {
                log.write(&format!(
                    "MANUAL CLICK ignored cursor={:?}; UI/minimap/off-map or camera unavailable",
                    keys.cursor
                ));
            }
        }
    }
}
