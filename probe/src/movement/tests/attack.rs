//! Tests for `movement.rs`: attack.
use super::*;
#[test]
fn attack_move_uses_acquisition_range_for_both_orders_and_target_highlight() {
    let m = movement();
    let log = logger("attack-move-live-range");
    start(&m, &log, 0);
    let camera = recall_camera();
    m.update_mouse(keys(0, 0), true, &camera, &log);
    let pos = (200_000, 200_000);
    let goal = (600_000, 200_000);
    let enemy = Unit {
        id: 29,
        position: (260_000, 200_000),
        radius: 10_000,
        is_champion: true,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: None,
    };
    m.state.lock().unwrap().target = Some(Order::AttackMove(goal));
    for range in [
        Some(59_999),
        None,
        Some(60_000),
        Some(120_000),
        Some(40_000),
    ] {
        let (input, chase) = m
            .combat_input(5, pos, vec![enemy], range, Default::default())
            .unwrap();
        if range.is_some_and(|r| r >= 60_000) {
            assert_eq!(input.target.target_id, enemy.id);
            assert_eq!(chase, Some(enemy.position));
            assert_eq!(m.target_markers(&camera).1.unwrap().id, enemy.id);
            // An acquired target outside actual AA range is approached;
            // acquisition reach must not make the cooldown stop fire early.
            let in_aa = crate::combat::attack_in_range(pos, enemy.position, 40_000);
            assert!(!in_aa);
            assert_eq!(
                crate::combat::rejected_attack(pos, chase, Some(in_aa)),
                InputV1::move_to(enemy.position.0, enemy.position.1)
            );
        } else {
            assert_eq!(input, InputV1::move_to(goal.0, goal.1));
            assert!(chase.is_none());
            assert!(m.target_markers(&camera).1.is_none());
        }
        assert!(matches!(m.state.lock().unwrap().target, Some(Order::AttackMove(p)) if p == goal));
    }
}
#[test]
fn attack_move_click_keeps_ground_order_and_held_click_does_not_repeat() {
    let m = movement();
    let log = logger("shift-rmb-order");
    start(&m, &log, 0);
    let camera = recall_camera();
    m.update_mouse(keys(0, 0), true, &camera, &log);
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![],
        Some(120_000),
        Default::default(),
    );
    let click = Keys {
        attack_click: true,
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    m.update_mouse(click, true, &camera, &log);
    assert!(matches!(
        m.state.lock().unwrap().target,
        Some(Order::AttackMove(_))
    ));
    assert_eq!(m.click_feedback().len(), 1);
    let stamp = m.take_command_stamp().unwrap().id;
    m.update_mouse(click, true, &camera, &log);
    assert!(m.take_command_stamp().is_none());
    assert!(stamp > 0);
}
#[test]
fn holding_right_click_follows_the_cursor_and_attacks_an_enemy_under_it() {
    let m = movement();
    let log = logger("hold-rmb");
    start(&m, &log, 0);
    let camera = recall_camera();
    m.update_mouse(keys(0, 0), true, &camera, &log);
    let enemy = Unit {
        id: 29,
        friendly: false,
        ..hover_ally()
    };
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![enemy],
        Some(120_000),
        Default::default(),
    );
    let at = |p: (f32, f32), right: bool| Keys {
        right,
        cursor: Some(p),
        ..keys(0, 0)
    };
    let target = || m.state.lock().unwrap().target;
    let age_hold = || {
        let mut s = m.state.lock().unwrap();
        s.right_hold = s.right_hold.map(|(a, t)| (a, t - HOLD_REPEAT));
    };
    // A press on the ground moves; holding within 0.1 s changes nothing.
    m.update_mouse(at((1240., 617.), true), true, &camera, &log);
    let first = target();
    assert!(matches!(first, Some(Order::Move(_))));
    let _ = m.take_command_stamp();
    m.update_mouse(at((1300., 700.), true), true, &camera, &log);
    assert_eq!(target(), first);
    // After 0.1 s the move follows the cursor, and so does the click
    // marker; no new input-delay sample.
    let marker = m.click_feedback()[0].position;
    age_hold();
    m.update_mouse(at((1300., 700.), true), true, &camera, &log);
    assert!(matches!(target(), Some(Order::Move(_))) && target() != first);
    assert!(m.take_command_stamp().is_none());
    let feedback = m.click_feedback();
    assert_eq!(feedback.len(), 1);
    assert_ne!(feedback[0].position, marker);
    // Reaching the enemy while held attacks it; leaving it walks again
    // (option b).
    age_hold();
    m.update_mouse(at((1160., 537.), true), true, &camera, &log);
    assert_eq!(target(), Some(Order::Attack(29)));
    assert!(m.click_feedback().is_empty());
    age_hold();
    m.update_mouse(at((1300., 700.), true), true, &camera, &log);
    assert!(matches!(target(), Some(Order::Move(_))));
    // Releasing ends the hold; a press on the enemy attacks, and holding
    // and dragging off it keeps the attack.
    m.update_mouse(at((1160., 537.), false), true, &camera, &log);
    assert!(m.state.lock().unwrap().right_hold.is_none());
    m.update_mouse(at((1160., 537.), true), true, &camera, &log);
    assert_eq!(target(), Some(Order::Attack(29)));
    assert!(m.state.lock().unwrap().right_hold.is_none());
    m.update_mouse(at((1300., 700.), true), true, &camera, &log);
    assert_eq!(target(), Some(Order::Attack(29)));
    // Stop ends a hold too.
    m.update_mouse(at((1240., 617.), false), true, &camera, &log);
    m.update_mouse(at((1240., 617.), true), true, &camera, &log);
    assert!(m.state.lock().unwrap().right_hold.is_some());
    m.update_mouse(
        Keys {
            stop: true,
            ..at((1240., 617.), true)
        },
        true,
        &camera,
        &log,
    );
    assert!(m.state.lock().unwrap().right_hold.is_none());
}
#[test]
fn only_newer_manual_ground_move_or_stop_releases_an_attack() {
    let m = movement();
    let log = logger("manual-release");
    start(&m, &log, 0);
    let camera = recall_camera();
    m.update_mouse(keys(0, 0), true, &camera, &log);
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![],
        Some(120_000),
        Default::default(),
    );
    let before = Instant::now();
    std::thread::sleep(Duration::from_millis(2));
    assert!(!m.manual_release_after(before));
    let hover = Keys {
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    m.update_mouse(hover, true, &camera, &log);
    m.update_mouse(
        Keys {
            right: true,
            ..hover
        },
        true,
        &camera,
        &log,
    );
    assert!(m.manual_release_after(before));
    // An attack that starts after the click is not released by it.
    std::thread::sleep(Duration::from_millis(2));
    assert!(!m.manual_release_after(Instant::now()));
    // A later attack order supersedes the earlier move.
    m.state.lock().unwrap().target = Some(Order::Attack(9));
    assert!(!m.manual_release_after(before));
    m.state.lock().unwrap().target = None;
    let later = Instant::now();
    std::thread::sleep(Duration::from_millis(2));
    m.update_mouse(keys(0, 0), true, &camera, &log);
    m.update_mouse(
        Keys {
            stop: true,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert!(m.manual_release_after(later));
    // Automatic hold/chase inputs never create manual intent.
    let idle = Instant::now();
    std::thread::sleep(Duration::from_millis(2));
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![],
        Some(120_000),
        Default::default(),
    );
    assert!(!m.manual_release_after(idle));
}
#[test]
fn attack_range_aiming_persists_through_camera_and_cancels_with_gameplay_commands() {
    let movement = movement();
    let log = logger("attack-range-mode");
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
    movement.observe_position(Some((200_000, 200_000)));
    movement.observe_attack_range((1, 33, 1), Some(72_000), &log);
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    let arm = Keys {
        attack_move: true,
        ..keys(0, 0)
    };
    movement.update_mouse(arm, true, &camera, &log);
    assert_eq!(movement.range_preview(), Some(((200_000, 200_000), 72_000)));
    movement.update_mouse(
        Keys {
            camera_toggle: true,
            space: true,
            team_info: true,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert!(movement.range_preview().is_some());
    movement.update_mouse(
        Keys {
            left: true,
            cursor: Some((1160., 537.)),
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert!(movement.range_preview().is_none());
    for cancel in [
        Keys {
            right: true,
            ..keys(0, 0)
        },
        Keys {
            stop: true,
            ..keys(0, 0)
        },
        Keys {
            escape: true,
            ..keys(0, 0)
        },
        Keys {
            recall: true,
            ..keys(0, 0)
        },
    ] {
        movement.update_mouse(keys(0, 0), true, &camera, &log);
        movement.update_mouse(arm, true, &camera, &log);
        assert!(movement.range_preview().is_some());
        movement.update_mouse(cancel, true, &camera, &log);
        assert!(movement.range_preview().is_none());
    }
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.update_mouse(arm, true, &camera, &log);
    movement.apply_ability_action(crate::abilities::ClientAction {
        disarm_attack_move: true,
        ..Default::default()
    });
    assert!(movement.range_preview().is_none());
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.update_mouse(arm, true, &camera, &log);
    movement
        .state
        .lock()
        .unwrap()
        .attack_range
        .as_mut()
        .unwrap()
        .1 = Instant::now() - Duration::from_secs(1);
    assert!(movement.range_preview().is_none());
    movement.observe_attack_range((1, 33, 2), Some(100_000), &log);
    assert!(movement.range_preview().is_none()); // Wrong match cannot refresh stale data.
    movement.observe_attack_range((1, 33, 1), Some(100_000), &log);
    assert_eq!(movement.range_preview().unwrap().1, 100_000);
    movement.observe_position(None);
    assert!(movement.range_preview().is_none());
}
#[test]
fn champion_only_direct_filters_minions_but_default_attack_move_ignores_mode() {
    let movement = movement();
    let log = logger("champion-only-orders");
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
    let units = vec![
        Unit {
            id: 2,
            position: (300_000, 200_000),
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
    let pos = (200_000, 200_000);
    movement.update(keys(0, 0), true, false, &log);
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.combat_input(5, pos, units.clone(), Some(120_000), Default::default());
    let mut click = Keys {
        right: true,
        champion_only: true,
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    movement.update_mouse(click, true, &camera, &log);
    assert_eq!(
        movement
            .combat_input(5, pos, units.clone(), Some(120_000), Default::default())
            .unwrap()
            .0
            .target
            .target_id,
        9
    );
    click.right = false;
    movement.update_mouse(click, true, &camera, &log);
    click.right = true;
    click.champion_only = false;
    movement.update_mouse(click, true, &camera, &log);
    assert_eq!(
        movement
            .combat_input(5, pos, units.clone(), Some(120_000), Default::default())
            .unwrap()
            .0
            .target
            .target_id,
        2 // No champion-first rule: the more central body (the minion) wins.
    );
    // With no champion at the cursor, the new direct click moves to ground.
    movement.combat_input(
        5,
        pos,
        units[..1].to_vec(),
        Some(120_000),
        Default::default(),
    );
    click.right = false;
    click.champion_only = true;
    movement.update_mouse(click, true, &camera, &log);
    click.right = true;
    movement.update_mouse(click, true, &camera, &log);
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
        InputV1::move_to(300_000, 200_000)
    );
    click.right = false;
    click.attack_move = true;
    movement.update_mouse(click, true, &camera, &log);
    click.attack_move = false;
    click.left = true;
    movement.update_mouse(click, true, &camera, &log);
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
        InputV1::action(
            mod_api_stable::InputKindV1::Attack,
            mod_api_stable::InputTargetV1::target(2)
        )
    );
}
#[test]
fn aiming_disarms_attack_move_and_confirmation_click_is_not_reused() {
    let movement = movement();
    let log = logger("normalcast-order-routing");
    start(&movement, &log, 0);
    let camera = recall_camera();
    let pos = (200_000, 200_000);
    movement.update(keys(0, 0), true, false, &log);
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.update_mouse(
        Keys {
            attack_move: true,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert!(movement.attack_move_armed());
    movement.apply_ability_action(crate::abilities::ClientAction {
        disarm_attack_move: true,
        ..Default::default()
    });
    assert!(!movement.attack_move_armed());
    let left = Keys {
        left: true,
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    movement.update_mouse_with_cast(left, true, &camera, &log, true, false);
    // An A press while the same left button remains held must not act like a new click.
    movement.update_mouse(
        Keys {
            attack_move: true,
            ..left
        },
        true,
        &camera,
        &log,
    );
    assert!(movement.attack_move_armed());
    assert_eq!(movement.input(5, pos), Some(InputV1::move_to(pos.0, pos.1)));
}
/// A 1920-wide battlefield camera whose scoreboard rectangle blocks the
/// pointer but not commands.
fn scoreboard_camera() -> (crate::camera::CameraControl, crate::camera::Rect) {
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
    let scoreboard = crate::camera::Rect {
        x: 506.,
        y: 390.,
        w: 907.,
        h: 300.,
    };
    camera.set_blocked(&[scoreboard]);
    camera.set_command_blocked(&[]);
    (camera, scoreboard)
}
/// Two enemy champions: id 2 next to the athlete, id 9 further away.
fn two_enemies() -> Vec<Unit> {
    vec![
        Unit {
            id: 2,
            position: (210_000, 200_000),
            radius: 10_000,
            is_champion: true,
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
    ]
}
#[test]
fn live_orders_target_clicked_unit_and_attack_move_through_scoreboard() {
    let movement = movement();
    let log = logger("combat-orders");
    start(&movement, &log, 0);
    let (camera, scoreboard) = scoreboard_camera();
    let units = two_enemies();
    let pos = (200_000, 200_000);
    movement.update(keys(0, 0), true, false, &log);
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.combat_input(5, pos, units.clone(), Some(120_000), Default::default());
    let cursor = Some((1160., 527.)); // Enemy sprite, ten UI pixels above its ground point.
    movement.update_mouse(
        Keys {
            right: true,
            cursor,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    let attack = movement
        .combat_input(5, pos, units.clone(), Some(120_000), Default::default())
        .unwrap()
        .0;
    assert_eq!(
        attack,
        InputV1::action(
            mod_api_stable::InputKindV1::Attack,
            mod_api_stable::InputTargetV1::target(9)
        )
    );
    // Explicit attacks do not retarget when their target dies/disappears.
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
    movement.combat_input(5, pos, units.clone(), Some(120_000), Default::default());
    let cursor = Some((1220., 527.)); // Ground beside enemy: keep acquisition/retarget behavior.
    movement.update_mouse(
        Keys {
            attack_move: true,
            cursor,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert!(movement.attack_move_armed());
    movement.update_mouse(
        Keys {
            left: true,
            cursor,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert!(!movement.attack_move_armed());
    assert_eq!(
        movement
            .combat_input(5, pos, units.clone(), Some(120_000), Default::default())
            .unwrap()
            .0
            .target
            .target_id,
        2 // Default attack-move prefers the enemy nearest the champion.
    );
    // Retarget after the preferred unit dies, then S clears the entire order.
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
            .0
            .target
            .target_id,
        2
    );
    movement.update_mouse(
        Keys {
            stop: true,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert_eq!(
        movement
            .combat_input(5, pos, units.clone(), Some(120_000), Default::default())
            .unwrap()
            .0,
        InputV1::move_to(pos.0, pos.1)
    );
    // Genuine HUD still blocks commands; only the scoreboard is excluded.
    camera.set_command_blocked(&[scoreboard]);
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.update_mouse(
        Keys {
            right: true,
            cursor,
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert_eq!(
        movement
            .combat_input(5, pos, units, Some(120_000), Default::default())
            .unwrap()
            .0,
        InputV1::move_to(pos.0, pos.1)
    );
}
#[test]
fn an_attack_is_sent_only_when_ready_and_a_locking_champion_stands_meanwhile() {
    let goal = (700_000, 200_000);
    for learned in [None, Some(true)] {
        let m = movement();
        let log = logger("attack-wait-stands");
        start(&m, &log, 0);
        if let Some(locks) = learned {
            m.observe_attack_kind(ME.0, ME.1, locks, &log);
        }
        m.state.lock().unwrap().target = Some(Order::AttackMove(goal));
        let wait = m.combat_input(5, HERE, vec![foe(240_000)], Some(60_000), attack(false));
        assert_eq!(wait.unwrap().0, InputV1::move_to(HERE.0, HERE.1));
        let fire = m.combat_input(5, HERE, vec![foe(240_000)], Some(60_000), attack(true));
        assert_eq!(fire.unwrap().0, attack_input());
    }
}
#[test]
fn a_champion_free_to_move_keeps_walking_between_attack_move_shots() {
    let m = movement();
    let log = logger("attack-wait-walks");
    start(&m, &log, 0);
    let goal = (700_000, 200_000);
    m.observe_attack_kind(ME.0, ME.1, false, &log);
    m.state.lock().unwrap().target = Some(Order::AttackMove(goal));
    let wait = m.combat_input(5, HERE, vec![foe(240_000)], Some(60_000), attack(false));
    assert_eq!(wait.unwrap().0, InputV1::move_to(goal.0, goal.1));
    let fire = m.combat_input(5, HERE, vec![foe(240_000)], Some(60_000), attack(true));
    assert_eq!(fire.unwrap().0, attack_input());
    // Acquired by the wider attack-move radius but outside basic attack
    // reach: approached, by the attack input once it is ready and by a
    // plain move while it is not.
    let far = m.combat_input(5, HERE, vec![foe(290_000)], Some(98_000), attack(true));
    assert_eq!(far.unwrap().0, attack_input());
    let far = m.combat_input(5, HERE, vec![foe(290_000)], Some(98_000), attack(false));
    assert_eq!(far.unwrap().0, InputV1::move_to(290_000, 200_000));
    // Learned for this champion only: after a swap nothing is assumed.
    let other = crate::combat::AttackState {
        actor: Some((ME.0, 101)),
        ..attack(false)
    };
    let swapped = m.combat_input(5, HERE, vec![foe(240_000)], Some(60_000), other);
    assert_eq!(swapped.unwrap().0, InputV1::move_to(HERE.0, HERE.1));
    assert!(m.state.lock().unwrap().attack_kind.is_none());
}
#[test]
fn a_direct_attack_runs_beside_the_walk_only_for_a_champion_free_to_move() {
    let goal = (700_000, 200_000);
    let waypoint = (400_000, 300_000);
    let laid_over = |locks: Option<bool>| {
        let m = movement();
        let log = logger("attack-carry");
        start(&m, &log, 0);
        if let Some(locks) = locks {
            m.observe_attack_kind(ME.0, ME.1, locks, &log);
        }
        let mut s = m.state.lock().unwrap();
        s.target = Some(Order::Attack(29));
        s.carry = Some(Order::Move(goal));
        s.route = [waypoint].into();
        drop(s);
        m
    };
    // Free to move: shoots the target in reach and follows his route.
    let m = laid_over(Some(false));
    let wait = m.combat_input(5, HERE, vec![foe(240_000)], Some(60_000), attack(false));
    assert_eq!(wait.unwrap().0, InputV1::move_to(waypoint.0, waypoint.1));
    let fire = m.combat_input(5, HERE, vec![foe(240_000)], Some(60_000), attack(true));
    assert_eq!(fire.unwrap().0, attack_input());
    assert_eq!(m.state.lock().unwrap().carry, Some(Order::Move(goal)));
    // The target dies: the walk is his order again, route included.
    let on = m.combat_input(5, HERE, vec![], Some(60_000), attack(true));
    assert_eq!(on.unwrap().0, InputV1::move_to(waypoint.0, waypoint.1));
    assert_eq!(m.state.lock().unwrap().target, Some(Order::Move(goal)));
    // The target leaves reach: he approaches it and the walk is dropped.
    let m = laid_over(Some(false));
    let chase = m.combat_input(5, HERE, vec![foe(290_000)], Some(60_000), attack(false));
    assert_eq!(chase.unwrap().0, InputV1::move_to(290_000, 200_000));
    assert!(m.state.lock().unwrap().carry.is_none());
    assert!(m.state.lock().unwrap().route.is_empty());
    // Locking: the attack order interrupts the walk; he stands and waits,
    // and has nothing left to do once the target is gone.
    let m = laid_over(Some(true));
    let wait = m.combat_input(5, HERE, vec![foe(240_000)], Some(60_000), attack(false));
    assert_eq!(wait.unwrap().0, InputV1::move_to(HERE.0, HERE.1));
    assert!(m.state.lock().unwrap().carry.is_none());
    let idle = m.combat_input(5, HERE, vec![], Some(60_000), attack(true));
    assert_eq!(idle.unwrap().0, InputV1::move_to(HERE.0, HERE.1));
    assert!(m.state.lock().unwrap().target.is_none());
    // Not learned yet: he stands for now but the walk is kept, so a
    // first attack that leaves him free picks it up.
    let m = laid_over(None);
    let wait = m.combat_input(5, HERE, vec![foe(240_000)], Some(60_000), attack(false));
    assert_eq!(wait.unwrap().0, InputV1::move_to(HERE.0, HERE.1));
    assert_eq!(m.state.lock().unwrap().carry, Some(Order::Move(goal)));
}
#[test]
fn a_right_click_on_an_enemy_keeps_the_walk_it_replaces() {
    let m = movement();
    let log = logger("attack-click-carry");
    start(&m, &log, 0);
    let camera = recall_camera();
    let hover = Keys {
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    m.update_mouse(hover, true, &camera, &log);
    let unit = Unit {
        id: 29,
        is_champion: true,
        friendly: false,
        ..hover_ally()
    };
    m.combat_input(5, HERE, vec![unit], Some(120_000), Default::default());
    m.observe_hover_units((1, 33, 1), 5, 100, &[unit]);
    let goal = (700_000, 200_000);
    {
        let mut s = m.state.lock().unwrap();
        s.target = Some(Order::Move(goal));
        s.route = [(400_000, 300_000)].into();
    }
    let click = Keys {
        right: true,
        ..hover
    };
    m.update_mouse(click, true, &camera, &log);
    let s = m.state.lock().unwrap();
    assert_eq!(s.target, Some(Order::Attack(29)));
    assert_eq!(s.carry, Some(Order::Move(goal)));
    assert_eq!(s.route.len(), 1);
}
