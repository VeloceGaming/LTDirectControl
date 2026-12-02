//! Tests for `abilities.rs`: feedback.
use super::*;
#[test]
fn hud_hover_is_visual_only_and_normal_cast_keeps_priority() {
    let (a, c, log) = setup(2, 5);
    a.observe_level((1, 33, 1), 7, 5);
    a.set_hud_hover(Some(1));
    let (preview, hover) = a.preview_data().unwrap();
    assert!(hover && preview.ready);
    assert!(preview.aim.is_none() && preview.target.is_none());
    assert_eq!(a.hud_skills().aiming, None);
    assert!(a.cursor_feedback(false).is_none());
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(true, true), true, &c, &log);
    a.set_hud_hover(Some(2));
    let (preview, hover) = a.preview_data().unwrap();
    assert!(!hover && preview.aim.is_some());
    assert_eq!(a.hud_skills().aiming, Some(0));
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.set_hud_hover(None);
    assert!(!a.preview_data().unwrap().1);
}
#[test]
fn unavailable_press_cues_only_its_slot_without_changing_normal_cast_or_repeating_on_hold() {
    let (a, camera, log) = setup(2, 5);
    a.observe_level((1, 33, 1), 7, 5);
    a.observe_actor((1, 33, 1), Some(7), Some((200_000, 200_000)), [60, 0, 0]);
    a.update(keys(true, true), true, &camera, &log);
    let first = a.hud_skills().denied_at;
    assert!(first[0].is_some());
    assert_eq!(&first[1..], &[None, None]);
    assert_eq!(a.hud_skills().aiming, Some(0));
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(true, true), true, &camera, &log);
    assert_eq!(a.hud_skills().denied_at, first);
    a.update(keys(false, true), true, &camera, &log);
    a.update(keys(true, true), true, &camera, &log);
    assert!(a.hud_skills().denied_at[0] >= first[0]);
    a.update(
        Keys {
            focused: false,
            ..keys(false, false)
        },
        true,
        &camera,
        &log,
    );
    assert_eq!(a.hud_skills().denied_at, [None; 3]);
    a.observe_actor((1, 33, 1), Some(8), Some((200_000, 200_000)), [0; 3]);
    assert_eq!(a.0.lock().unwrap().denied_at, [None; 3]);
}
#[test]
fn remaining_charge_is_usable_and_does_not_cue_a_denial() {
    let (a, camera, log) = setup(2, 5);
    a.observe_level((1, 33, 1), 7, 5);
    budget(&a, 0);
    a.observe_actor((1, 33, 1), Some(7), Some((200_000, 200_000)), [240, 0, 0]);
    a.update(keys(true, false), true, &camera, &log);
    assert_eq!(a.hud_skills().uses[0], Some(1));
    assert_eq!(a.hud_skills().denied_at, [None; 3]);
    assert!(take(&a, &[], |_| true, &log).is_some());
    a.acknowledge_native((1, 33, 1), 7, 0, false, 0, &log);
    assert!(a.hud_skills().denied_at[0].is_some());
}
#[test]
fn hud_hover_clears_on_leave_and_requires_fresh_alive_focused_state() {
    let (a, c, log) = setup(1, 5);
    a.observe_level((1, 33, 1), 7, 1);
    a.set_hud_hover(Some(1));
    assert!(!a.preview_data().unwrap().0.ready); // W not learned.
    a.set_hud_hover(None);
    assert!(a.preview_data().is_none());
    a.set_hud_hover(Some(3));
    assert!(a.preview_data().is_none());
    a.set_hud_hover(Some(0));
    a.0.lock().unwrap().hud_hover.as_mut().unwrap().1 =
        Instant::now() - FRESH - Duration::from_millis(1);
    assert!(a.preview_data().is_none());
    a.set_hud_hover(Some(0));
    assert!(a.preview_data().unwrap().0.ready);
    a.update(
        Keys {
            focused: false,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(a.preview_data().is_none());
    a.update(keys(false, false), true, &c, &log);
    a.observe_actor((1, 33, 1), Some(7), None, [0; 3]);
    assert!(a.preview_data().is_none());
}
#[test]
fn diagnostics_identify_expiry_and_target_miss() {
    let (a, c, _) = setup(1, 5);
    let log = logger("cast-diagnostics-36");
    budget(&a, 3);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_some());
    a.update(
        Keys {
            right: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    a.0.lock().unwrap().pending.as_mut().unwrap().at =
        Instant::now() - BUFFER - Duration::from_millis(1);
    assert!(take(&a, &[], |_| false, &log).is_none());
    let (targeted, camera, _) = setup(0, 6);
    targeted.update(keys(true, false), true, &camera, &log);
    assert!(take(&targeted, &[], |_| false, &log).is_none());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-cast-diagnostics-36.log");
    let lines = std::fs::read_to_string(path).unwrap();
    for reason in [
        "reason=buffer-expired",
        "reason=cursor-missed-eligible-target",
    ] {
        assert!(lines.contains(reason), "missing {reason}: {lines}");
    }
}
#[test]
fn wait_diagnostics_record_action_changes_without_logging_each_retry() {
    let (a, c, _) = setup(1, 5);
    let log = logger("wait-diagnostics-36");
    budget(&a, 3);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_some());
    assert!(take(&a, &[], |_| true, &log).is_some());
    budget(&a, 4);
    assert!(take(&a, &[], |_| true, &log).is_some());
    budget(&a, 0);
    let input = take(&a, &[], |_| true, &log).unwrap();
    assert_eq!(input.kind, KINDS[0].code());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-wait-diagnostics-36.log");
    let lines = std::fs::read_to_string(path).unwrap();
    assert_eq!(lines.matches("ABILITY WAIT").count(), 2);
    assert!(lines.contains("native_action=Some(3)"));
    assert!(lines.contains("native_action=Some(4)"));
    assert!(lines.contains("reason=dispatched"));
}
#[test]
fn rejection_feedback_distinguishes_unlock_and_cooldown_without_changing_validator() {
    let (a, c, log) = setup(1, 5);
    a.observe_level((1, 33, 1), 7, 1);
    a.update(
        Keys {
            abilities: [false, true, false],
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert!(take(&a, &[], |_| false, &log).is_none());
    use crate::hud_draw::{Chip, ChipKind};
    // W needs level 3: its tile gets the lock and the level (1.7.9-dev9).
    assert_eq!(
        a.feedback_chip(),
        Some(Chip {
            slot: 1,
            kind: ChipKind::Level(3)
        })
    );
    a.update(keys(false, false), true, &c, &log);
    a.observe_actor((1, 33, 1), Some(7), Some((200_000, 200_000)), [120, 0, 0]);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_none());
    // Cooling down: no chip (the tile counts down).
    assert_eq!(a.feedback_chip(), None);
    a.clear_commands();
    assert!(a.feedback_chip().is_none());
}
#[test]
fn all_slots_preview_only_and_normal_cast_once_with_snapshot_aim_at_zoom() {
    for slot in 0..3 {
        let (a, c, log) = setup(1, 6);
        let mut pressed = keys(false, true);
        pressed.abilities[slot] = true;
        a.update(pressed, true, &c, &log);
        assert!(take(&a, &[], |_| true, &log).is_none());
        assert!(a.status().unwrap().starts_with(NAMES[slot]));
        a.update(keys(false, false), true, &c, &log);
        pressed.shift = false;
        a.update(pressed, true, &c, &log);
        // Moving camera/cursor after the press must not change the cast aim.
        let mut frame = c.frame().unwrap();
        frame.extent = (512., 512.);
        frame.center = (400., 400.);
        c.capture(frame);
        a.update(
            Keys {
                cursor: Some((1400., 600.)),
                ..pressed
            },
            true,
            &c,
            &log,
        );
        assert_eq!(
            take(&a, &[], |_| true, &log),
            Some(InputV1::action(
                KINDS[slot],
                InputTargetV1::pos(300_000, 200_000)
            ))
        );
        assert!(take(&a, &[], |_| true, &log).is_none());
    }
}
#[test]
fn hud_click_leaves_aiming_open_and_camera_keys_do_not_cancel() {
    let (a, c, log) = setup(1, 6);
    a.update(keys(true, true), true, &c, &log);
    a.update(
        Keys {
            space: true,
            camera_toggle: true,
            team_info: true,
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    assert_eq!(a.0.lock().unwrap().preview, Some(0));
    c.set_command_blocked(&[crate::camera::Rect {
        x: 1100.,
        y: 500.,
        w: 100.,
        h: 100.,
    }]);
    assert!(
        !a.update(
            Keys {
                left: true,
                ..keys(false, false)
            },
            true,
            &c,
            &log
        )
        .left_reserved
    );
    assert!(take(&a, &[], |_| true, &log).is_none());
    assert_eq!(a.0.lock().unwrap().preview, Some(0));
}
