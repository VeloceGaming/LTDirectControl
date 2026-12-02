//! Tests for `movement.rs`: feedback.
use super::*;
#[test]
fn rapid_accepted_clicks_replace_marker_without_replacing_it_on_a_hud_miss() {
    let m = movement();
    let log = logger("latest-click-marker");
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
    for point in [(1160., 537.), (1200., 577.), (1240., 617.)] {
        let hover = Keys {
            cursor: Some(point),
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
        let feedback = m.click_feedback();
        assert_eq!(feedback.len(), 1);
        assert_eq!(
            feedback[0].position,
            camera.frame().unwrap().unproject(point).unwrap()
        );
    }
    let last = m.click_feedback()[0].position;
    let blocked = Keys {
        cursor: Some((100., 100.)),
        ..keys(0, 0)
    };
    camera.set_command_blocked(&[crate::camera::Rect {
        x: 80.,
        y: 80.,
        w: 40.,
        h: 40.,
    }]);
    m.update_mouse(blocked, true, &camera, &log);
    m.update_mouse(
        Keys {
            right: true,
            ..blocked
        },
        true,
        &camera,
        &log,
    );
    assert_eq!(m.click_feedback()[0].position, last);
    assert_eq!(m.state.lock().unwrap().target, Some(Order::Move(last)));
}
#[test]
fn pointer_feedback_shares_enemy_picker_and_click_markers_expire_without_clearing_orders() {
    let m = movement();
    let log = logger("cursor-picker");
    start(&m, &log, 0);
    let camera = recall_camera();
    let hover = Keys {
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    m.update_mouse(hover, true, &camera, &log);
    let minion = Unit {
        id: 29,
        friendly: false,
        is_champion: false,
        is_minion: true,
        ..hover_ally()
    };
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![minion],
        Some(120_000),
        Default::default(),
    );
    m.refresh_hover(&camera, true, None);
    assert_eq!(m.cursor_enemy().unwrap().id, 29);
    m.update_mouse(
        Keys {
            champion_only: true,
            ..hover
        },
        true,
        &camera,
        &log,
    );
    m.refresh_hover(&camera, true, None);
    assert!(m.cursor_enemy().is_none());
    let champion = Unit {
        is_champion: true,
        is_minion: false,
        ..minion
    };
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![champion],
        Some(120_000),
        Default::default(),
    );
    m.refresh_hover(&camera, true, None);
    assert_eq!(m.cursor_enemy().unwrap().id, 29);
    m.update_mouse(
        Keys {
            right: true,
            champion_only: true,
            ..hover
        },
        true,
        &camera,
        &log,
    );
    assert!(m.click_feedback().is_empty());
    assert_eq!(m.state.lock().unwrap().target, Some(Order::Attack(29)));
    assert_eq!(m.state.lock().unwrap().attack_click.map(|v| v.0), Some(29));
    camera.set_command_blocked(&[crate::camera::Rect {
        x: 1140.,
        y: 520.,
        w: 40.,
        h: 40.,
    }]);
    m.refresh_hover(&camera, true, None);
    assert!(m.cursor_enemy().is_none());
}
#[test]
fn unit_clicks_suppress_ground_animation_but_keep_attack_and_outline_pulse() {
    for (champion, tower, friendly) in [
        (true, false, false),
        (false, false, false),
        (false, true, false),
        (true, false, true),
    ] {
        let m = movement();
        let log = logger("unit-click-feedback");
        start(&m, &log, 0);
        let camera = recall_camera();
        let hover = Keys {
            cursor: Some((1160., 537.)),
            ..keys(0, 0)
        };
        m.update_mouse(hover, true, &camera, &log);
        let unit = Unit {
            id: 29,
            is_champion: champion,
            is_tower: tower,
            is_minion: !champion && !tower,
            friendly,
            ..hover_ally()
        };
        m.combat_input(
            5,
            (200_000, 200_000),
            if friendly { vec![] } else { vec![unit] },
            Some(120_000),
            Default::default(),
        );
        m.observe_hover_units((1, 33, 1), 5, 100, &[unit]);
        // A previous ground animation is also cleared by a target click.
        m.state.lock().unwrap().clicks.push_back(ClickFeedback {
            position: (200_000, 200_000),
            attack: false,
            minimap: false,
            at: Instant::now(),
        });
        m.update_mouse(
            Keys {
                right: true,
                ..hover
            },
            true,
            &camera,
            &log,
        );
        assert!(m.click_feedback().is_empty());
        let state = m.state.lock().unwrap();
        if friendly {
            assert!(matches!(state.target, Some(Order::Move(_))));
        } else {
            assert_eq!(state.target, Some(Order::Attack(29)));
            assert_eq!(state.attack_click.map(|v| v.0), Some(29));
        }
        drop(state);
        m.update_mouse(hover, true, &camera, &log);
        m.update_mouse(
            Keys {
                attack_click: true,
                ..hover
            },
            true,
            &camera,
            &log,
        );
        assert!(m.click_feedback().is_empty());
        assert!(matches!(
            m.state.lock().unwrap().target,
            Some(Order::AttackMove(_))
        ));
    }
}
#[test]
fn ground_and_minimap_animation_still_expires_without_changing_orders() {
    let m = movement();
    let log = logger("ground-click-expiry");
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
    for (point, minimap) in [((1160., 537.), false), ((1700., 850.), true)] {
        m.update_mouse(keys(0, 0), true, &camera, &log);
        m.update_mouse(
            Keys {
                right: true,
                cursor: Some(point),
                ..keys(0, 0)
            },
            true,
            &camera,
            &log,
        );
        assert_eq!(m.click_feedback().len(), 1);
        assert_eq!(m.click_feedback()[0].minimap, minimap);
        let order = m.state.lock().unwrap().target;
        m.state.lock().unwrap().clicks[0].at = Instant::now() - Duration::from_millis(251);
        assert!(m.click_feedback().is_empty());
        assert_eq!(m.state.lock().unwrap().target, order);
    }
}
#[test]
fn direct_steering_requires_current_actor_clear_map_and_in_bounds_goal() {
    let m = movement();
    let log = logger("direct-steering");
    start(&m, &log, 0);
    m.observe_position(Some((200_000, 200_000)));
    m.observe_hover_units((1, 33, 1), 5, 100, &[]);
    let from = (200_000, 200_000);
    let goal = (250_000, 220_000);
    assert!(!m.direct_segment((1, 33, 1), 100, from, goal, &log));
    let mut grid = vec![vec![0; 30]; 30];
    m.state.lock().unwrap().navigation =
        crate::map_path::Grid::from_json(&serde_json::to_string(&grid).unwrap());
    assert!(m.direct_segment((1, 33, 1), 100, from, goal, &log));
    assert!(!m.direct_segment((2, 34, 1), 100, from, goal, &log));
    assert!(!m.direct_segment((1, 33, 1), 101, from, goal, &log));
    assert!(!m.direct_segment((1, 33, 1), 100, from, (960_000, 220_000), &log));
    // Replace only geometry in this isolated test; normal live callbacks retain it.
    grid[6][7] = 1;
    m.state.lock().unwrap().navigation =
        crate::map_path::Grid::from_json(&serde_json::to_string(&grid).unwrap());
    assert!(!m.direct_segment((1, 33, 1), 100, from, goal, &log));
    m.observe_position(None);
    assert!(!m.direct_segment((1, 33, 1), 100, from, goal, &log));
}
#[test]
fn ground_rings_are_chosen_or_stand_in_for_a_missing_outline() {
    assert!(ground_rings(2., true) && ground_rings(2., false));
    assert!(!ground_rings(1., true) && ground_rings(1., false));
    assert!(!ground_rings(0., true) && !ground_rings(0., false));
}
#[test]
fn frame_hover_has_one_hostile_winner_and_survives_worker_updates_until_refresh() {
    let m = movement();
    let log = logger("shared-hover-55-2");
    start(&m, &log, 0);
    let camera = recall_camera();
    let keys = Keys {
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    m.update_mouse(keys, true, &camera, &log);
    m.observe_position(Some((200_000, 200_000)));
    let ally = hover_ally();
    let enemy = Unit {
        id: 29,
        friendly: false,
        is_champion: false,
        is_minion: true,
        ..ally
    };
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![enemy],
        Some(120_000),
        Default::default(),
    );
    m.observe_hover_units((1, 33, 1), 5, 100, &[ally, enemy]);
    assert_eq!(m.refresh_hover(&camera, true, None).0.unwrap().id, enemy.id);
    assert_eq!(m.cursor_enemy().unwrap().id, enemy.id);
    // An intervening native snapshot cannot change this frame's outline,
    // ground marker or hostile cursor independently.
    m.observe_hover_units((1, 33, 1), 5, 100, &[ally]);
    assert_eq!(
        m.state.lock().unwrap().frame_markers.0.unwrap().id,
        enemy.id
    );
    assert_eq!(m.cursor_enemy().unwrap().id, enemy.id);
    assert_eq!(m.refresh_hover(&camera, true, None).0.unwrap().id, ally.id);
    assert!(m.cursor_enemy().is_none());
    m.observe_hover_units((1, 33, 1), 5, 100, &[]);
    assert!(m.refresh_hover(&camera, true, None).0.is_none());
    assert!(m.cursor_enemy().is_none()); // Never substitutes enemy-only data.
    m.observe_hover_units((1, 33, 1), 5, 100, &[ally, enemy]);
    assert_eq!(
        m.refresh_hover(&camera, true, Some(Some(ally)))
            .0
            .unwrap()
            .id,
        ally.id
    );
    assert!(m.cursor_enemy().is_none()); // Ally-target skill eligibility.
    assert!(m.refresh_hover(&camera, true, Some(None)).0.is_none());
    assert!(m
        .refresh_hover(&camera, true, Some(Some(Unit { id: 100, ..ally })))
        .0
        .is_none());
    assert!(m.refresh_hover(&camera, false, None).0.is_none());
    assert!(m.state.lock().unwrap().frame_markers.0.is_none());
    camera.set_command_blocked(&[crate::camera::Rect {
        x: 1140.,
        y: 520.,
        w: 40.,
        h: 40.,
    }]);
    assert!(m.refresh_hover(&camera, true, Some(Some(ally))).0.is_none());
}
#[test]
fn attack_feedback_persists_off_hover_but_clears_on_visibility_loss_and_stop() {
    let m = movement();
    let log = logger("attack-outline-57");
    start(&m, &log, 0);
    let camera = recall_camera();
    let pointed = Unit {
        id: 29,
        friendly: false,
        ..hover_ally()
    };
    let target = Unit {
        id: 30,
        position: (500_000, 500_000),
        ..pointed
    };
    let hover = Keys {
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    m.update_mouse(hover, true, &camera, &log);
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![pointed, target],
        Some(120_000),
        Default::default(),
    );
    m.observe_hover_units((1, 33, 1), 5, 100, &[pointed, target]);
    m.state.lock().unwrap().target = Some(Order::Attack(target.id));
    let (h, a) = m.refresh_hover(&camera, true, None);
    assert_eq!(h.unwrap().id, pointed.id);
    assert_eq!(a.unwrap().id, target.id);
    assert_eq!(m.cursor_enemy().unwrap().id, pointed.id);
    m.update_mouse(
        Keys {
            cursor: None,
            ..hover
        },
        true,
        &camera,
        &log,
    );
    let (h, a) = m.refresh_hover(&camera, true, None);
    assert!(h.is_none() && m.cursor_enemy().is_none());
    assert_eq!(a.unwrap().id, target.id);
    camera.set_command_blocked(&[crate::camera::Rect {
        x: 1140.,
        y: 520.,
        w: 40.,
        h: 40.,
    }]);
    m.update_mouse(hover, true, &camera, &log);
    let (h, a) = m.refresh_hover(&camera, true, None);
    assert!(h.is_none() && m.cursor_enemy().is_none());
    assert_eq!(a.unwrap().id, target.id);
    camera.set_command_blocked(&[]);
    // The new visibility snapshot must beat the still-fresh enemy list.
    m.observe_hover_units((1, 33, 1), 5, 100, &[pointed]);
    assert!(m.refresh_hover(&camera, true, None).1.is_none());
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![pointed],
        Some(120_000),
        Default::default(),
    );
    assert!(m.state.lock().unwrap().target.is_none());
    m.observe_hover_units((1, 33, 1), 5, 100, &[pointed, target]);
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![pointed, target],
        Some(120_000),
        Default::default(),
    );
    m.state.lock().unwrap().target = Some(Order::Attack(pointed.id));
    assert_eq!(
        m.refresh_hover(&camera, true, None).1.unwrap().id,
        pointed.id
    );
    m.update_mouse(
        Keys {
            stop: true,
            ..hover
        },
        true,
        &camera,
        &log,
    );
    assert!(m.refresh_hover(&camera, true, None).1.is_none());
}
#[test]
fn accepted_attack_click_pulses_once_and_repeated_click_restarts_it() {
    let m = movement();
    let log = logger("attack-click-pulse-58");
    start(&m, &log, 0);
    let camera = recall_camera();
    let hover = Keys {
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    let enemy = Unit {
        id: 29,
        friendly: false,
        ..hover_ally()
    };
    m.update_mouse(hover, true, &camera, &log);
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![enemy],
        Some(120_000),
        Default::default(),
    );
    m.observe_hover_units((1, 33, 1), 5, 100, &[enemy]);
    let click = Keys {
        right: true,
        ..hover
    };
    m.update_mouse(click, true, &camera, &log);
    m.refresh_hover(&camera, true, None);
    let first = m.attack_click_feedback().unwrap();
    assert_eq!(first.0, enemy.id);
    // Held right click and worker attack resolution never restart it.
    m.update_mouse(click, true, &camera, &log);
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![enemy],
        Some(120_000),
        Default::default(),
    );
    m.refresh_hover(&camera, true, None);
    assert_eq!(m.attack_click_feedback(), Some(first));
    // A fresh explicit click on the same target must get a fresh timestamp.
    let earlier = Instant::now() - Duration::from_millis(30);
    m.state.lock().unwrap().attack_click = Some((enemy.id, earlier));
    m.update_mouse(hover, true, &camera, &log);
    m.update_mouse(click, true, &camera, &log);
    m.refresh_hover(&camera, true, None);
    assert!(m.attack_click_feedback().unwrap().1 > earlier);
    // Blocked UI clicks don't trigger or replace accepted feedback.
    let accepted = m.attack_click_feedback();
    camera.set_command_blocked(&[crate::camera::Rect {
        x: 1140.,
        y: 520.,
        w: 40.,
        h: 40.,
    }]);
    m.update_mouse(hover, true, &camera, &log);
    m.update_mouse(click, true, &camera, &log);
    m.refresh_hover(&camera, true, None);
    assert_eq!(m.attack_click_feedback(), accepted);
    // Expiration clears only the pulse; the attack and its outline remain.
    m.state.lock().unwrap().attack_click = Some((enemy.id, Instant::now() - ATTACK_CLICK_DURATION));
    assert_eq!(m.refresh_hover(&camera, true, None).1.unwrap().id, enemy.id);
    assert!(m.attack_click_feedback().is_none());
}
#[test]
fn attack_click_pulse_clears_on_fog_stop_inactive_death_and_session_reset() {
    let m = movement();
    let log = logger("attack-click-clear-58");
    start(&m, &log, 0);
    let camera = recall_camera();
    let enemy = Unit {
        id: 29,
        friendly: false,
        ..hover_ally()
    };
    let hover = Keys {
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    for reason in 0..5 {
        m.update_mouse(hover, true, &camera, &log);
        m.combat_input(
            5,
            (200_000, 200_000),
            vec![enemy],
            Some(120_000),
            Default::default(),
        );
        m.observe_hover_units((1, 33, 1), 5, 100, &[enemy]);
        m.update_mouse(
            Keys {
                right: true,
                ..hover
            },
            true,
            &camera,
            &log,
        );
        m.refresh_hover(&camera, true, None);
        assert!(m.attack_click_feedback().is_some());
        match reason {
            0 => m.observe_hover_units((1, 33, 1), 5, 100, &[]),
            1 => m.update_mouse(
                Keys {
                    stop: true,
                    ..hover
                },
                true,
                &camera,
                &log,
            ),
            2 => {
                m.refresh_hover(&camera, false, None);
            }
            3 => m.observe_position(None),
            _ => m.reset_session(hover, &log),
        }
        m.refresh_hover(&camera, true, None);
        assert!(m.attack_click_feedback().is_none());
    }
}
#[test]
fn attack_move_auto_acquisition_does_not_create_attack_click_pulses() {
    let m = movement();
    let log = logger("attack-click-acquisition-58");
    start(&m, &log, 0);
    let camera = recall_camera();
    let enemy = Unit {
        id: 29,
        friendly: false,
        position: (230_000, 200_000),
        ..hover_ally()
    };
    m.update_mouse(keys(0, 0), true, &camera, &log);
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![enemy],
        Some(120_000),
        Default::default(),
    );
    m.observe_hover_units((1, 33, 1), 5, 100, &[enemy]);
    m.update_mouse(
        Keys {
            attack_click: true,
            cursor: Some((1160., 537.)),
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    assert_eq!(m.refresh_hover(&camera, true, None).1.unwrap().id, enemy.id);
    assert!(m.attack_click_feedback().is_none());
}
#[test]
fn attack_move_feedback_follows_acquisition_and_expires_with_state() {
    let m = movement();
    let log = logger("attack-move-outline-57");
    start(&m, &log, 0);
    let camera = recall_camera();
    m.update_mouse(keys(0, 0), true, &camera, &log);
    let first = Unit {
        id: 29,
        friendly: false,
        position: (230_000, 200_000),
        ..hover_ally()
    };
    let second = Unit {
        id: 30,
        position: (300_000, 200_000),
        ..first
    };
    m.combat_input(
        5,
        (200_000, 200_000),
        vec![first, second],
        Some(120_000),
        Default::default(),
    );
    m.observe_hover_units((1, 33, 1), 5, 100, &[first, second]);
    m.state.lock().unwrap().target = Some(Order::AttackMove((400_000, 200_000)));
    assert_eq!(m.refresh_hover(&camera, true, None).1.unwrap().id, first.id);
    m.combat_input(
        5,
        (300_000, 200_000),
        vec![second],
        Some(120_000),
        Default::default(),
    );
    m.observe_hover_units((1, 33, 1), 5, 100, &[second]);
    assert_eq!(
        m.refresh_hover(&camera, true, None).1.unwrap().id,
        second.id
    );
    // No enemies acquired: ground attack-move has no target outline.
    m.combat_input(
        5,
        (500_000, 200_000),
        vec![second],
        Some(120_000),
        Default::default(),
    );
    assert!(m.refresh_hover(&camera, true, None).1.is_none());
    m.combat_input(
        5,
        (300_000, 200_000),
        vec![second],
        Some(120_000),
        Default::default(),
    );
    m.state.lock().unwrap().units_updated = Some(Instant::now() - Duration::from_secs(1));
    assert!(m.refresh_hover(&camera, true, None).1.is_none());
    m.combat_input(
        5,
        (300_000, 200_000),
        vec![second],
        Some(120_000),
        Default::default(),
    );
    assert!(m.refresh_hover(&camera, false, None).1.is_none());
    assert!(m.state.lock().unwrap().frame_markers.1.is_none());
    m.state.lock().unwrap().target = Some(Order::Move((600_000, 200_000)));
    assert!(m.refresh_hover(&camera, true, None).1.is_none());
    m.observe_position(None);
    assert!(m.refresh_hover(&camera, true, None).1.is_none());
}
#[test]
fn passive_hover_skips_self_and_still_finds_overlapping_allies() {
    let m = movement();
    let log = logger("self-hover");
    start(&m, &log, 0);
    let camera = recall_camera();
    m.update_mouse(
        Keys {
            cursor: Some((1160., 537.)),
            ..keys(0, 0)
        },
        true,
        &camera,
        &log,
    );
    m.observe_position(Some((300_000, 200_000)));
    let own = Unit {
        id: 100,
        ..hover_ally()
    };
    m.observe_hover_units((1, 33, 1), 5, own.id, &[own]);
    assert!(m.target_markers(&camera).0.is_none());
    // The all-unit data still contains self for ability targeting. Only
    // passive feedback filters it, using ID rather than shared positions.
    {
        let s = m.state.lock().unwrap();
        assert_eq!(s.hover_units.len(), 1);
        assert_eq!(s.hover_units[0].id, own.id);
    }
    m.observe_hover_units((1, 33, 1), 5, own.id, &[own, hover_ally()]);
    assert_eq!(m.target_markers(&camera).0.unwrap().id, 91);
    m.observe_position(None);
    assert!(m.state.lock().unwrap().hover_actor.is_none());
    assert!(m.target_markers(&camera).0.is_none());
}
#[test]
fn hover_snapshot_clears_on_death_inactive_control_and_session_change() {
    let m = movement();
    let log = logger("hover-lifecycle");
    start(&m, &log, 0);
    let camera = recall_camera();
    let hover = Keys {
        cursor: Some((1160., 537.)),
        ..keys(0, 0)
    };
    m.update_mouse(hover, true, &camera, &log);
    m.observe_position(Some((200_000, 200_000)));
    m.observe_hover_units((1, 33, 1), 5, 100, &[hover_ally()]);
    assert_eq!(m.target_markers(&camera).0.unwrap().id, 91);
    m.observe_position(None);
    m.observe_hover_units((1, 33, 1), 5, 100, &[hover_ally()]);
    assert!(m.state.lock().unwrap().hover_updated.is_none());
    assert!(m.target_markers(&camera).0.is_none());

    m.observe_position(Some((200_000, 200_000)));
    m.observe_hover_units((1, 33, 1), 5, 100, &[hover_ally()]);
    m.update_mouse(hover, false, &camera, &log);
    assert!(m.state.lock().unwrap().hover_updated.is_none());
    assert!(m.target_markers(&camera).0.is_none());

    m.observe_hover_units((1, 33, 1), 5, 100, &[hover_ally()]);
    m.begin_match((2, 34, 1), &log);
    // An unrelated begin callback cannot replace the bound session.
    assert!(m.state.lock().unwrap().hover_updated.is_some());
    // Actual session changes go through the existing reset/rearm path.
    m.reset_session(hover, &log);
    m.begin_match((2, 34, 1), &log);
    assert!(m.state.lock().unwrap().hover_updated.is_none());
    m.observe_hover_units((1, 33, 1), 5, 100, &[hover_ally()]);
    assert!(m.state.lock().unwrap().hover_units.is_empty());
    m.reset_session(hover, &log);
    assert!(m.state.lock().unwrap().hover_updated.is_none());
}
#[test]
fn acquisition_debug_uses_selected_live_sample_and_rejects_background_updates() {
    let m = movement();
    let log = logger("acquisition-debug");
    start(&m, &log, 0);
    let sample = Some(((200_000, 300_000), 60_000, 98_000));
    m.observe_acquisition_debug((1, 33, 1), 5, sample);
    let first = m.acquisition_debug_snapshot(false).unwrap();
    assert_eq!(
        (first.position, first.aa, first.radius),
        ((200_000, 300_000), 60_000, 98_000)
    );
    m.observe_acquisition_debug((1, 33, 2), 5, None);
    m.observe_acquisition_debug((1, 33, 1), 6, Some(((0, 0), 10, 10)));
    assert_eq!(m.acquisition_debug_snapshot(false), Some(first));
    m.state
        .lock()
        .unwrap()
        .acquisition_debug
        .as_mut()
        .unwrap()
        .at = Instant::now() - Duration::from_secs(2);
    assert!(m.acquisition_debug_snapshot(false).is_none());
    assert!(m.acquisition_debug_snapshot(true).is_some());
    m.observe_acquisition_debug((1, 33, 1), 5, None);
    assert!(m.acquisition_debug_snapshot(true).is_none());
    m.observe_acquisition_debug((1, 33, 1), 5, sample);
    m.reset_session(Keys::default(), &log);
    assert!(m.acquisition_debug_snapshot(true).is_none());
}
#[test]
fn hover_matches_a_and_champion_only_picking_and_hides_on_mask_stale_death_pause() {
    let movement = movement();
    let log = logger("hover-picking");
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
    let click = Keys {
        cursor: Some((1160., 537.)),
        champion_only: true,
        ..keys(0, 0)
    };
    movement.update(click, true, false, &log);
    movement.update_mouse(click, true, &camera, &log);
    movement.combat_input(
        5,
        (200_000, 200_000),
        units.clone(),
        Some(120_000),
        Default::default(),
    );
    assert_eq!(movement.target_markers(&camera).0.unwrap().id, 9);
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
    assert_eq!(
        movement
            .combat_input(
                5,
                (200_000, 200_000),
                units.clone(),
                Some(120_000),
                Default::default()
            )
            .unwrap()
            .0
            .target
            .target_id,
        9
    );
    assert_eq!(movement.target_markers(&camera).1.unwrap().id, 9);
    camera.set_command_blocked(&[crate::camera::Rect {
        x: 1100.,
        y: 500.,
        w: 100.,
        h: 100.,
    }]);
    assert!(movement.target_markers(&camera).0.is_none());
    camera.set_command_blocked(&[]);
    movement.state.lock().unwrap().units_updated = Some(Instant::now() - Duration::from_secs(1));
    assert!(
        movement.target_markers(&camera).0.is_none()
            && movement.target_markers(&camera).1.is_none()
    );
    movement.combat_input(
        5,
        (200_000, 200_000),
        units.clone(),
        Some(120_000),
        Default::default(),
    );
    movement.update_mouse(click, false, &camera, &log);
    assert!(movement.target_markers(&camera).0.is_none());
    movement.update_mouse(click, true, &camera, &log);
    movement.observe_position(None);
    assert!(
        movement.target_markers(&camera).0.is_none()
            && movement.target_markers(&camera).1.is_none()
    );
}
