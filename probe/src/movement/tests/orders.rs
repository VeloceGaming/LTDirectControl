//! Tests for `movement.rs`: orders.
use super::*;
#[test]
fn emote_capture_keeps_world_order_and_drains_cancel_click_and_stop() {
    let m = movement();
    let log = logger("emote-order-retained");
    start(&m, &log, 0);
    let camera = recall_camera();
    m.update_mouse(keys(0, 0), true, &camera, &log);
    let order = Order::Move((600_000, 200_000));
    m.state.lock().unwrap().target = Some(order);
    let held = Keys {
        right: true,
        left: true,
        stop: true,
        attack_move: true,
        recall: true,
        escape: true,
        emote_capture: true,
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    m.update_mouse(held, true, &camera, &log);
    assert_eq!(m.state.lock().unwrap().target, Some(order));
    assert!(!m.attack_move_armed());
    assert!(m.take_command_stamp().is_none());
    m.update_mouse(
        Keys {
            emote_capture: false,
            escape: false,
            ..held
        },
        true,
        &camera,
        &log,
    );
    assert_eq!(m.state.lock().unwrap().target, Some(order));
    assert!(m.take_command_stamp().is_none());
}
#[test]
fn a_press_released_before_the_poll_still_orders_at_its_point() {
    let (m, log, camera) = (movement(), logger("missed-press"), recall_camera());
    start(&m, &log, 0);
    m.update_mouse(keys(0, 0), true, &camera, &log);
    let pressed = Some(std::time::Instant::now());
    let presses = crate::platform_input::Presses {
        right: true,
        at: Some((1160., 537.)),
        pressed,
        ..Default::default()
    };
    let up = Keys {
        presses,
        cursor: Some((1300., 700.)),
        ..keys(0, 0)
    };
    m.update_mouse(up, true, &camera, &log);
    let goal = camera
        .frame()
        .and_then(|f| f.unproject_order((1160., 537.)));
    assert_eq!(m.state.lock().unwrap().target, goal.map(Order::Move));
    assert_eq!(m.take_command_stamp().unwrap().pressed, pressed);
    m.update_mouse(keys(0, 0), true, &camera, &log);
    assert!(m.take_command_stamp().is_none());
}
#[test]
fn ally_snapshot_survives_other_players_and_matches_and_has_its_own_freshness() {
    let m = movement();
    let log = logger("hover-owner");
    start(&m, &log, 0);
    let camera = recall_camera();
    let hover = Keys {
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    m.update_mouse(hover, true, &camera, &log);
    m.combat_input(
        5,
        (200_000, 200_000),
        Vec::new(),
        Some(120_000),
        Default::default(),
    );
    m.observe_hover_units((1, 33, 1), 5, 100, &[hover_ally()]);
    for player in 0..10 {
        if player != 5 {
            m.observe_hover_units((1, 33, 1), player, 100, &[]);
            assert_eq!(m.target_markers(&camera).0.unwrap().id, 91);
        }
    }
    m.observe_hover_units((2, 34, 1), 5, 100, &[]);
    assert_eq!(m.target_markers(&camera).0.unwrap().id, 91);
    m.state.lock().unwrap().units_updated = Some(Instant::now() - Duration::from_secs(1));
    assert_eq!(m.target_markers(&camera).0.unwrap().id, 91);

    // Fresh enemy data must not substitute for an expired hover snapshot.
    let enemy = Unit {
        id: 92,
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
    m.state.lock().unwrap().hover_updated = Some(Instant::now() - Duration::from_secs(1));
    assert!(m.target_markers(&camera).0.is_none());
    // An empty authoritative snapshot is also not an enemy-only fallback.
    m.observe_hover_units((1, 33, 1), 5, 100, &[]);
    assert!(m.target_markers(&camera).0.is_none());
    m.observe_hover_units((1, 33, 1), 5, 100, &[hover_ally()]);
    assert_eq!(m.target_markers(&camera).0.unwrap().id, 91);
}
#[test]
fn background_map_callbacks_preserve_live_geometry_route_and_destination() {
    let m = movement();
    let log = logger("route-lifetime");
    let original =
        crate::map_path::Grid::from_json(&serde_json::to_string(&vec![vec![0; 30]; 30]).unwrap())
            .unwrap();
    m.set_navigation(Some(original));
    start(&m, &log, 0);
    let goal = (800_000, 800_000);
    {
        let mut s = m.state.lock().unwrap();
        s.target = Some(Order::Move(goal));
        s.route = [(300_000, 200_000), goal].into();
    }
    let next =
        crate::map_path::Grid::from_json(&serde_json::to_string(&vec![vec![1; 30]; 30]).unwrap())
            .unwrap();
    m.set_navigation(Some(next));
    m.set_navigation(None);
    assert_eq!(
        m.input(5, (200_000, 200_000)),
        Some(InputV1::move_to(300_000, 200_000))
    );
    {
        let s = m.state.lock().unwrap();
        assert!(s
            .navigation
            .as_ref()
            .unwrap()
            .clear((200_000, 200_000), goal));
        assert_eq!(s.route.len(), 2);
        assert_eq!(s.target, Some(Order::Move(goal)));
    }
    m.reset_session(keys(0, 0), &log);
    let s = m.state.lock().unwrap();
    assert!(s.route.is_empty() && s.target.is_none());
    assert!(!s
        .navigation
        .as_ref()
        .unwrap()
        .clear((200_000, 200_000), goal));
}
#[test]
fn b_clears_old_orders_submits_once_and_never_restarts_on_hold() {
    let movement = movement();
    let log = logger("recall-one-shot");
    start(&movement, &log, 0);
    let camera = recall_camera();
    let pos = (200_000, 200_000);
    movement.update(keys(0, 0), true, false, &log);
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.state.lock().unwrap().target = Some(Order::AttackMove((300_000, 200_000)));
    let b = Keys {
        recall: true,
        ..keys(0, 0)
    };
    movement.update_mouse(b, true, &camera, &log);
    assert_eq!(movement.input(5, pos), Some(InputV1::return_home()));
    assert_eq!(movement.input(5, pos), Some(InputV1::move_to(pos.0, pos.1)));
    assert!(movement.state.lock().unwrap().target.is_none());
    movement.update_mouse(b, true, &camera, &log);
    assert_eq!(movement.input(5, pos), Some(InputV1::move_to(pos.0, pos.1)));
    movement.observe_action(1, &log);
    assert!(movement.notice().unwrap().starts_with("Recalling:"));
    movement.observe_action(0, &log);
    assert!(!movement.notice().unwrap().starts_with("Recalling:"));
}

#[test]
fn mouse_goal_persists_after_button_release_and_s_stops() {
    let movement = movement();
    let log = logger("mouse-goal");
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
    movement.update_mouse(keys(0, 0), false, &camera, &log);
    let click = Keys {
        right: true,
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    movement.update(click, true, false, &log);
    movement.update_mouse(click, true, &camera, &log);
    assert_eq!(
        movement.input(5, (200_000, 200_000)),
        Some(InputV1::move_to(300_000, 200_000))
    );
    movement.update(keys(0, 0), true, false, &log);
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    assert_eq!(
        movement.input(5, (203_000, 200_000)),
        Some(InputV1::move_to(300_000, 200_000))
    );
    assert_eq!(movement.input(6, (203_000, 200_000)), None);
    let stop = Keys {
        stop: true,
        ..keys(0, 0)
    };
    movement.update_mouse(stop, true, &camera, &log);
    assert_eq!(
        movement.input(5, (204_000, 200_000)),
        Some(InputV1::move_to(204_000, 200_000))
    );
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.update_mouse(click, false, &camera, &log);
    movement.update_mouse(click, true, &camera, &log);
    assert_eq!(
        movement.input(5, (204_000, 200_000)),
        Some(InputV1::move_to(204_000, 200_000))
    );
    movement.update_mouse(keys(0, 0), true, &camera, &log);
    movement.update_mouse(click, true, &camera, &log);
    assert_eq!(
        movement.input(5, (299_000, 200_000)),
        Some(InputV1::move_to(299_000, 200_000))
    );
}
