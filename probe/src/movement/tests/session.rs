//! Tests for `movement.rs`: session.
use super::*;
#[test]
fn a_pause_keeps_the_clickable_units_and_other_stops_clear_them() {
    let m = movement();
    let log = logger("paused-units");
    start(&m, &log, 0);
    let camera = recall_camera();
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![],
        Some(120_000),
        Default::default(),
    );
    m.observe_hover_units((1, 33, 1), 5, 100, &[hover_ally()]);
    assert_eq!(m.state.lock().unwrap().hover_units.len(), 1);
    // Paused (the shop's pause included): the units stay for a plain click.
    m.update_mouse_with_cast(keys(0, 0), false, &camera, &log, false, true);
    assert_eq!(m.state.lock().unwrap().hover_units.len(), 1);
    // Inactive for another reason (AI, released): cleared as before.
    m.update_mouse_with_cast(keys(0, 0), false, &camera, &log, false, false);
    assert!(m.state.lock().unwrap().hover_units.is_empty());
}
#[test]
fn empty_ground_closes_an_open_shop_and_keeps_the_selection() {
    assert_eq!(plain_left_click(None, true), LeftClick::CloseShop);
    assert_eq!(plain_left_click(None, false), LeftClick::Select(None));
    // A unit is selected for the stats panel; the shop stays open.
    assert_eq!(
        plain_left_click(Some(29), true),
        LeftClick::Select(Some(29))
    );
    assert_eq!(
        plain_left_click(Some(29), false),
        LeftClick::Select(Some(29))
    );
}
#[test]
fn minimap_move_survives_focus_loss_and_stale_heartbeat_without_replaying_click() {
    let m = movement();
    let log = logger("minimap-focus");
    start(&m, &log, 0);
    let camera = recall_camera();
    let pos = (200_000, 200_000);
    let idle = keys(0, 0);
    m.update_mouse(idle, true, &camera, &log);
    m.input(5, pos);
    let click = Keys {
        right: true,
        cursor: Some((1741., 900.)),
        ..idle
    };
    m.update_mouse(click, true, &camera, &log);
    let expected = InputV1::move_to(480_000, 480_000);
    assert_eq!(m.input(5, pos), Some(expected));
    let background = Keys {
        focused: false,
        ..idle
    };
    m.update(background, true, false, &log);
    m.update_mouse(background, true, &camera, &log);
    m.state.lock().unwrap().updated = Some(Instant::now() - Duration::from_secs(2));
    assert_eq!(m.input(5, pos), Some(expected));
    m.update_mouse(
        Keys {
            cursor: Some((1581., 740.)),
            ..click
        },
        true,
        &camera,
        &log,
    );
    assert_eq!(m.input(5, pos), Some(expected)); // Held button on focus return is ignored.
    m.observe_position(None);
    assert!(m.state.lock().unwrap().target.is_none());
}
#[test]
fn a_kept_team_is_rechecked_and_rescanned_only_when_someone_left() {
    let mut checked = false;
    assert_eq!(kept_team(None, 4, || unreachable!()), KeptTeam::Scan);
    // Another team (another save or career): scan, without re-checking.
    assert_eq!(kept_team(Some(3), 4, || unreachable!()), KeptTeam::Scan);
    assert_eq!(
        kept_team(Some(4), 4, || {
            checked = true;
            true
        }),
        KeptTeam::Keep
    );
    assert!(checked);
    assert_eq!(kept_team(Some(4), 4, || false), KeptTeam::Left);
    // A save exit forgets the kept team.
    let m = Movement::new(true);
    m.known.lock().unwrap().team = Some((4, "A".into(), [1].into()));
    m.forget_team();
    assert!(m.known.lock().unwrap().team.is_none());
}
#[test]
fn prepared_switch_drops_chase_recall_actor_and_held_click_edges() {
    let m = movement();
    let log = logger("prepared-switch");
    start(&m, &log, 0);
    m.state.lock().unwrap().selection.athletes.insert(61);
    m.register_player(
        (1, 33, 1),
        PlayerIdentity {
            player: 8,
            athlete: 61,
            lane: 3,
            side: 1,
            champion: "harpy".into(),
        },
        &log,
    );
    {
        let mut s = m.state.lock().unwrap();
        s.target = Some(Order::Attack(99));
        s.marker = Some((1, 2));
        s.champion_position = Some((20, 30));
        s.pending_recall = Some(Instant::now());
        s.native_action = Some((1, Instant::now()));
        s.attack_move_armed = true;
    }
    let held = Keys {
        left: true,
        right: true,
        recall: true,
        attack_move: true,
        ..keys(0, 0)
    };
    assert!(!m.choose_prepared((2, 33, 2), 3, held, &log));
    assert_eq!(m.selected(), Some(5));
    assert!(m.choose_prepared((1, 33, 1), 3, held, &log));
    assert_eq!(m.selected(), Some(8));
    let s = m.state.lock().unwrap();
    assert!(s.target.is_none() && s.marker.is_none() && s.champion_position.is_none());
    assert!(s.pending_recall.is_none() && s.native_action.is_none() && !s.attack_move_armed);
    assert!(s.previous_left && s.previous_right && s.previous_recall && s.previous_attack_move);
}
#[test]
fn a_direct_click_commits_chases_and_clears_on_target_loss_instead_of_switching() {
    let movement = movement();
    let log = logger("a-direct-chase");
    start(&movement, &log, 0);
    let camera = crate::camera::CameraControl::default();
    camera.capture(crate::camera::CameraFrame {
        viewport: crate::camera::Rect {
            x: 0.,
            y: 50.,
            w: 1920.,
            h: 974.,
        },
        center: (200., 200.),
        extent: (1024., 1024.),
        zoom: 1.,
        minimap: crate::camera::Rect {
            x: 1581.,
            y: 740.,
            w: 320.,
            h: 320.,
        },
    });
    let pos = (200_000, 200_000);
    let mut units = vec![
        Unit {
            id: 2,
            position: (210_000, 200_000),
            radius: 10_000,
            is_champion: false,
            is_minion: false,
            friendly: false,
            in_cc: false,
            is_tower: false,
            body: None,
        },
        Unit {
            id: 9,
            position: (300_000, 200_000),
            radius: 10_000,
            is_champion: true,
            is_minion: false,
            friendly: false,
            in_cc: false,
            is_tower: false,
            body: None,
        },
    ];
    let click = Keys {
        cursor: Some((1160., 527.)),
        champion_only: true,
        ..keys(0, 0)
    };
    movement.update(click, true, false, &log);
    movement.update_mouse(click, true, &camera, &log);
    movement.combat_input(5, pos, units.clone(), Some(120_000), Default::default());
    movement.update_mouse(
        Keys {
            attack_move: true,
            ..click
        },
        true,
        &camera,
        &log,
    );
    assert_eq!(movement.target_markers(&camera).0.unwrap().id, 9);
    movement.update_mouse(
        Keys {
            left: true,
            ..click
        },
        true,
        &camera,
        &log,
    );
    units[1].position = (500_000, 200_000); // Leaves range and the clicked spot.
    let (request, chase) = movement
        .combat_input(5, pos, units.clone(), Some(120_000), Default::default())
        .unwrap();
    assert_eq!(request.target.target_id, 9);
    assert_eq!(chase, Some(units[1].position));
    movement.update_mouse(
        Keys {
            cursor: Some((100., 300.)),
            ..click
        },
        true,
        &camera,
        &log,
    );
    let (hover, attack) = movement.target_markers(&camera);
    assert!(hover.is_none());
    assert_eq!(attack.unwrap().id, 9);
    assert_eq!(
        movement
            .combat_input(
                5,
                pos,
                units[..1].to_vec(),
                Some(120_000),
                Default::default()
            )
            .unwrap()
            .0,
        InputV1::move_to(pos.0, pos.1)
    );
    assert!(movement.target_markers(&camera).1.is_none());
    // Reappearance must not resurrect a canceled attack.
    assert_eq!(
        movement
            .combat_input(5, pos, units, Some(120_000), Default::default())
            .unwrap()
            .0,
        InputV1::move_to(pos.0, pos.1)
    );
}
#[test]
fn session_reset_refreshes_owner_and_drops_previous_orders_and_held_inputs() {
    let movement = movement();
    let log = logger("movement-session-reset");
    movement.state.lock().unwrap().selection.choose(2);
    start(&movement, &log, 2);
    {
        let mut s = movement.state.lock().unwrap();
        s.target = Some(Order::Move((700_000, 800_000)));
        s.champion_position = Some((200_000, 200_000));
        s.attack_move_armed = true;
        s.pending_recall = Some(Instant::now());
        s.native_action = Some((1, Instant::now()));
        s.attack_range = Some((72_000, Instant::now()));
    }
    let held = Keys {
        left: true,
        right: true,
        attack_move: true,
        recall: true,
        selection: Some(2),
        ..Keys::default()
    };
    movement.reset_session(held, &log);
    assert!(movement.hud_identity().is_none());
    assert!(movement.selected().is_none());
    assert!(movement.camera_target().is_none());
    {
        let s = movement.state.lock().unwrap();
        assert_eq!(s.selection.lane, 2);
        assert!(s.selection.own_team.is_none() && s.selection.athletes.is_empty());
        assert!(s.target.is_none() && s.pending_recall.is_none() && s.native_action.is_none());
        assert!(s.attack_range.is_none() && s.units.is_empty() && !s.attack_move_armed);
        assert!(s.previous_right && s.previous_left && s.previous_recall && s.previous_attack_move);
    }
    // A different loaded save can resolve a different team/side and lane.
    let key = (99, 33, 1);
    {
        let mut s = movement.state.lock().unwrap();
        assert!(s.selection.choose(4));
        assert!(s.selection.resolve_owner(3, "new save".into(), [91].into()));
    }
    movement.begin_match(key, &log);
    movement.register_player(
        key,
        PlayerIdentity {
            player: 4,
            athlete: 91,
            lane: 4,
            side: 0,
            champion: "harpy".into(),
        },
        &log,
    );
    assert_eq!(movement.hud_identity(), Some((key, 4)));
    assert_eq!(
        movement
            .state
            .lock()
            .unwrap()
            .selection
            .selected()
            .unwrap()
            .side,
        0
    );
}
#[test]
fn paused_inputs_cannot_arm_or_submit_orders_when_held_through_resume() {
    let movement = movement();
    let log = logger("pause-held-orders");
    start(&movement, &log, 0);
    let camera = crate::camera::CameraControl::default();
    let held = Keys {
        attack_move: true,
        right: true,
        recall: true,
        ..keys(0, 0)
    };
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.clear_commands();
    movement.update_mouse(held, false, &camera, &log);
    movement.update_mouse(held, true, &camera, &log);
    assert!(!movement.attack_move_armed());
    let s = movement.state.lock().unwrap();
    assert!(s.target.is_none());
    assert!(s.pending_recall.is_none());
}
#[test]
fn own_red_lane_selection_is_confirmed_and_locks_before_commands() {
    let movement = movement();
    let log = logger("selection");
    movement.update(
        Keys {
            selection: Some(2),
            ..keys(0, 0)
        },
        false,
        true,
        &log,
    );
    assert!(movement.notice().unwrap().contains("Selected: your mid"));
    start(&movement, &log, 2);
    movement.update(
        Keys {
            selection: Some(4),
            ..keys(1, 0)
        },
        true,
        true,
        &log,
    );
    assert_eq!(movement.selected(), Some(7));
    assert!(movement
        .notice()
        .unwrap()
        .contains("Selection locked: your mid"));
    assert_eq!(movement.input(2, (10, 10)), None);
    assert_eq!(movement.input(7, (10, 10)), Some(InputV1::move_to(10, 10)));
}
#[test]
fn idle_focus_loss_and_expired_directions_hold_instead_of_passing_to_ai() {
    let movement = movement();
    let log = logger("release");
    start(&movement, &log, 0);
    for (pressed, battlefield) in [
        (keys(0, 0), true),
        (
            Keys {
                focused: false,
                ..keys(1, 0)
            },
            true,
        ),
        (keys(1, 0), false),
    ] {
        movement.update(pressed, battlefield, false, &log);
        assert_eq!(
            movement.input(5, (200_000, 200_000)),
            Some(InputV1::move_to(200_000, 200_000))
        );
        assert_eq!(movement.input(6, (200_000, 200_000)), None);
    }
    movement.update(keys(-1, -1), true, false, &log);
    assert_eq!(
        movement.input(5, (15_000, 913_000)),
        Some(InputV1::move_to(15_000, 913_000))
    );
    movement.state.lock().unwrap().updated = Some(Instant::now() - Duration::from_secs(1));
    assert_eq!(
        movement.input(5, (15_000, 913_000)),
        Some(InputV1::move_to(15_000, 913_000))
    );
}
#[test]
fn old_client_commands_are_cleared_when_match_starts() {
    let movement = movement();
    let log = logger("start");
    movement.update(keys(1, 0), true, false, &log);
    start(&movement, &log, 0);
    assert_eq!(movement.input(5, (1, 1)), Some(InputV1::move_to(1, 1)));
}
#[test]
fn recall_cancellation_is_selected_only_and_pending_recall_expires() {
    let movement = movement();
    let log = logger("recall-cancel");
    start(&movement, &log, 0);
    let camera = recall_camera();
    let pos = (200_000, 200_000);
    movement.update(keys(0, 0), true, false, &log);
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.update_mouse(
        Keys {
            recall: true,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    movement.state.lock().unwrap().pending_recall = Some(Instant::now() - Duration::from_secs(1));
    assert_eq!(movement.input(5, pos), Some(InputV1::move_to(pos.0, pos.1)));
    movement.update_mouse(
        Keys {
            stop: true,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert!(!movement.take_cancel_recall(6));
    assert!(movement.take_cancel_recall(5));
    assert!(!movement.take_cancel_recall(5));
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.update_mouse(
        Keys {
            right: true,
            cursor: Some((960., 537.)),
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert!(movement.take_cancel_recall(5)); // Even a move click at the current position cancels recall.
    movement.recall_rejected(&log);
    assert!(movement.notice().unwrap().contains("Recall not started"));
    assert_eq!(movement.input(5, pos), Some(InputV1::move_to(pos.0, pos.1)));
}
