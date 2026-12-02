//! Tests for `abilities.rs`: casting.
use super::*;
#[test]
fn each_press_outcome_is_one_timing_line_and_only_problems_are_normal() {
    let request = CastRequest {
        slot: 1,
        aim: None,
        at: Instant::now() - Duration::from_millis(120),
        stamp: crate::input_trace::Stamp::new("W"),
        normal_cast: false,
        generation: 0,
        champion_only: false,
        self_cast: false,
        bound: None,
        target_from: None,
        holding: false,
        waiting: true,
        press_action: Some(3),
    };
    let line = cast_timing(&request, "cast", "");
    assert!(line.starts_with("CAST TIMING W outcome=cast press_action=3 wait_ms=12"));
    assert!(line.contains("held_busy=true"));
    let nearby = cast_timing(
        &CastRequest {
            target_from: Some("nearby"),
            ..request
        },
        "cast",
        "",
    );
    assert!(nearby.starts_with("CAST TIMING W outcome=cast target=nearby press_action=3"));
    let refused = cast_timing(
        &CastRequest {
            press_action: None,
            ..request
        },
        "refused",
        "native-consumer-did-not-spend-cooldown",
    );
    assert!(refused
        .contains("outcome=refused reason=native-consumer-did-not-spend-cooldown press_action=?"));
    // Split by outcome (the author, 2026-10-21): a successful press is
    // Verbose, one that went wrong stays at Normal.
    assert_eq!(
        crate::logging::level_of(&line),
        crate::logging::Level::Verbose
    );
    assert_eq!(
        crate::logging::level_of(&refused),
        crate::logging::Level::Normal
    );
}
#[test]
fn emote_capture_does_not_cast_or_replay_held_skill() {
    let (a, c, log) = setup(2, 5);
    let captured = Keys {
        emote_capture: true,
        ..keys(true, false)
    };
    a.update(captured, true, &c, &log);
    assert!(!a.interaction_busy());
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_some());
}
#[test]
fn simultaneous_click_skill_keeps_one_cast_and_a_later_click_keeps_it() {
    let (a, c, log) = setup(2, 5);
    let press = Keys {
        right: true,
        ..keys(true, false)
    };
    a.update(press, true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_some());
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    budget(&a, 3);
    a.update(press, true, &c, &log);
    assert_eq!(
        take(&a, &[], |_| false, &log).unwrap().kind,
        InputKindV1::Move.code()
    );
    a.update(keys(false, false), true, &c, &log);
    a.update(
        Keys {
            right: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    // A right-click after the key no longer cancels the pressed skill
    // (1.4.2): it still casts.
    assert!(take(&a, &[], |_| true, &log).is_some());
}
#[test]
fn a_right_click_still_cancels_aiming_a_normal_cast() {
    let (a, c, log) = setup(1, 6);
    a.update(keys(true, true), true, &c, &log);
    assert!(a.status().is_some()); // Aiming Q.
    a.update(keys(false, false), true, &c, &log);
    a.update(
        Keys {
            right: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(a.status().is_none());
    assert!(take(&a, &[], |_| true, &log).is_none());
}
#[test]
fn newer_skill_replaces_buffer_and_direction_uses_frozen_world_aim() {
    let (a, c, log) = setup(2, 5);
    budget(&a, 3);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_some());
    a.update(
        Keys {
            abilities: [false, true, false],
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(take(&a, &[], |_| false, &log).is_some());
    a.update(
        Keys {
            cursor: Some((700., 700.)),
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    budget(&a, 0);
    let cast = a
        .take_input(
            (1, 33, 1),
            7,
            (220_000, 210_000),
            &[enemy(99, (301_000, 200_000))],
            |_| true,
            &log,
        )
        .unwrap();
    assert_eq!(cast.kind, InputKindV1::Skill2.code());
    assert_eq!(cast.target, InputTargetV1::dir(80_000, -10_000));
}
#[test]
fn mapped_normal_and_release_casts_do_not_require_shift() {
    let (a, c, log) = setup(0, 1);
    budget(&a, 3);
    let press = Keys {
        mapped: true,
        cast_modes: [1, 0, 0],
        abilities: [true, false, false],
        ..keys(false, false)
    };
    a.update(press, true, &c, &log);
    assert_eq!(a.0.lock().unwrap().preview, Some(0));
    assert!(a.0.lock().unwrap().pending.is_none());
    a.update(
        Keys {
            mapped: true,
            left: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(a.0.lock().unwrap().pending.is_some());
    a.clear_commands();
    a.update(
        Keys {
            mapped: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    a.update(
        Keys {
            cast_modes: [2, 0, 0],
            ..press
        },
        true,
        &c,
        &log,
    );
    assert_eq!(a.0.lock().unwrap().release_slot, Some(0));
    a.update(
        Keys {
            mapped: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(a.0.lock().unwrap().pending.is_some());
}
#[test]
fn session_reset_invalidates_cast_even_when_save_reuses_key_and_actor() {
    let (a, c, log) = setup(1, 6);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(
        &a,
        &[],
        |_| {
            a.reset_session(keys(true, false));
            true
        },
        &log
    )
    .is_none());
    {
        let s = a.0.lock().unwrap();
        assert!(s.actor.is_none() && s.key.is_none() && s.metadata.is_none());
        assert!(s.pending.is_none() && s.preview.is_none() && s.position.is_none());
        assert!(s.previous[0] && !s.active);
    }
    a.observe_actor((1, 33, 1), Some(7), Some((200_000, 200_000)), [0; 3]);
    a.update(keys(true, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
}
#[test]
fn shift_release_never_casts_and_holding_keys_never_repeats() {
    let (a, c, log) = setup(1, 6);
    a.update(keys(true, true), true, &c, &log);
    assert!(a.status().unwrap().contains("aiming"));
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    assert_eq!(
        take(&a, &[], |_| true, &log),
        Some(InputV1::action(
            InputKindV1::Skill,
            InputTargetV1::pos(300_000, 200_000)
        ))
    );
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
}
#[test]
fn pause_clears_pending_cast_and_held_skill_cannot_cast_on_resume() {
    let (a, c, log) = setup(1, 6);
    a.update(keys(true, false), true, &c, &log);
    a.clear_commands();
    a.update(keys(true, false), false, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_some());
}
#[test]
fn normal_cast_uses_mode_at_confirmation_and_minion_rejection_keeps_aiming() {
    let (a, c, log) = setup(0, 0);
    let units = [Unit {
        id: 2,
        position: (300_000, 200_000),
        radius: 10_000,
        is_champion: false,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: None,
    }];
    a.update(keys(true, true), true, &c, &log);
    let mut mode = keys(false, false);
    mode.champion_only = true;
    a.update(mode, true, &c, &log);
    assert_eq!(a.hud_skills().aiming, Some(0));
    mode.left = true;
    assert!(a.update(mode, true, &c, &log).left_reserved);
    assert!(take(&a, &units, |_| true, &log).is_none());
    assert_eq!(a.hud_skills().aiming, Some(0));
    assert!(take(&a, &units, |_| true, &log).is_none());
    mode.left = false;
    mode.champion_only = false;
    a.update(mode, true, &c, &log);
    mode.left = true;
    a.update(mode, true, &c, &log);
    assert_eq!(
        take(&a, &units, |_| true, &log).unwrap().target.target_id,
        2
    );
    assert_eq!(a.hud_skills().aiming, None);
}
#[test]
fn native_rejection_drops_cast_and_cancellation_cannot_replay_held_keys() {
    let (a, c, log) = setup(1, 6);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_none());
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    a.update(
        Keys {
            focused: false,
            ..Keys::default()
        },
        true,
        &c,
        &log,
    );
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    a.observe_actor((1, 33, 1), None, None, [0; 3]);
    assert!(take(&a, &[], |_| true, &log).is_none());
}
#[test]
fn held_right_button_does_not_block_new_casts_and_stop_cancels_pending_but_a_click_does_not() {
    let (a, c, log) = setup(1, 6);
    a.update(
        Keys {
            right: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    a.update(
        Keys {
            right: true,
            ..keys(true, false)
        },
        true,
        &c,
        &log,
    );
    assert!(take(&a, &[], |_| true, &log).is_some());
    for cancellation in [
        Keys {
            stop: true,
            ..keys(false, false)
        },
        Keys {
            escape: true,
            ..keys(false, false)
        },
        Keys {
            release: true,
            ..keys(false, false)
        },
    ] {
        a.update(keys(false, false), true, &c, &log);
        a.update(keys(true, false), true, &c, &log);
        a.update(cancellation, true, &c, &log);
        assert!(take(&a, &[], |_| true, &log).is_none());
    }
    // A new right-click keeps the pressed skill (1.4.2).
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    a.update(
        Keys {
            right: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(take(&a, &[], |_| true, &log).is_some());
}
#[test]
fn new_commands_cancel_mode_and_switching_skill_does_not_cast() {
    for cancel in [
        Keys {
            right: true,
            ..keys(false, false)
        },
        Keys {
            attack_move: true,
            ..keys(false, false)
        },
        Keys {
            recall: true,
            ..keys(false, false)
        },
        Keys {
            stop: true,
            ..keys(false, false)
        },
        Keys {
            escape: true,
            ..keys(false, false)
        },
        Keys {
            focused: false,
            ..Keys::default()
        },
    ] {
        let (a, c, log) = setup(1, 6);
        a.update(keys(true, true), true, &c, &log);
        a.update(keys(false, false), true, &c, &log);
        a.update(cancel, true, &c, &log);
        assert!(a.0.lock().unwrap().preview.is_none());
        assert!(take(&a, &[], |_| true, &log).is_none());
    }
    let (a, c, log) = setup(1, 6);
    a.update(keys(true, true), true, &c, &log);
    a.update(
        Keys {
            shift: true,
            abilities: [false, true, false],
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert_eq!(a.0.lock().unwrap().preview, Some(1));
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    assert!(a.0.lock().unwrap().preview.is_none());
    assert_eq!(
        take(&a, &[], |_| true, &log).unwrap().kind,
        InputKindV1::Skill.code()
    );
}
#[test]
fn cancellation_during_native_validation_cannot_deliver_stale_cast() {
    let (a, c, log) = setup(1, 6);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(
        &a,
        &[],
        |_| {
            a.update(
                Keys {
                    recall: true,
                    ..keys(false, false)
                },
                true,
                &c,
                &log,
            );
            true
        },
        &log
    )
    .is_none());
}
