//! Tests for `hud_motion_pass.rs`.
use super::*;
fn on() -> Pass {
    let mut p = Pass::default();
    p.set_on(true);
    p
}
fn off() -> Pass {
    let mut p = Pass::default();
    p.set_on(false);
    p
}
#[test]
fn shared_timings_follow_the_motion_language() {
    // Breathing: starts at rest, peaks at half the period, stays in 0..1.
    assert_eq!(breathe(0., 2.4), 0.);
    assert!((breathe(1.2, 2.4) - 1.).abs() < 1e-4);
    assert!((breathe(2.4, 2.4)).abs() < 1e-4);
    for i in 0..100 {
        let b = breathe(i as f32 * 0.07, 3.);
        assert!((0. ..=1.).contains(&b));
    }
    // Held at full, then down.
    assert_eq!(hold_fade(0.25, 0.3, 0.2), 1.);
    assert_eq!(hold_fade(0.5, 0.3, 0.2), 0.);
    // The lift: 70 % at the change, full after 100 ms.
    assert!((lift(0.) - 0.7).abs() < 1e-5);
    assert_eq!(lift(TONAL), 1.);
    assert_eq!(scale(0xff642eff, 0.5), 0x803217ff);
    assert_eq!(fade(0xfdee00ff, 0.4), 0xfdee0066);
    assert_eq!(icon_tint(1., 1.), "color: #ffffffff;");
}
#[test]
fn a5_a_newly_covered_piece_flashes_and_the_coin_hops_once() {
    use crate::clock::test_clock;
    use std::time::Duration;
    test_clock::stop();
    let mut p = on();
    // First sight: nothing.
    assert_eq!(a5_route_ding(&mut p, Some(4), 1, 2), (None, 0.));
    // One more step covered: the piece flashes, the coin hops.
    assert_eq!(a5_route_ding(&mut p, Some(4), 2, 3), (Some(3), 2.));
    test_clock::advance(Duration::from_millis(50));
    assert_eq!(a5_route_ding(&mut p, Some(4), 2, 3), (None, 2.));
    test_clock::advance(Duration::from_millis(60));
    assert_eq!(a5_route_ding(&mut p, Some(4), 2, 3), (None, 0.));
    // Fewer covered, or a new target: no ding.
    assert_eq!(a5_route_ding(&mut p, Some(4), 1, 2), (None, 0.));
    assert_eq!(a5_route_ding(&mut p, Some(7), 3, 4), (None, 0.));
    let mut p = off();
    a5_route_ding(&mut p, Some(4), 1, 2);
    assert_eq!(a5_route_ding(&mut p, Some(4), 2, 3), (None, 0.));
}
#[test]
fn a6_a7_the_sweep_and_glint_play_only_while_ready() {
    use crate::clock::test_clock;
    use std::time::Duration;
    test_clock::stop();
    let mut p = on();
    assert_eq!(a6_ready_sweep(&mut p, true), None);
    test_clock::advance(Duration::from_millis(2000));
    assert_eq!(a6_ready_sweep(&mut p, true), Some(-40.));
    test_clock::advance(Duration::from_millis(256));
    assert_eq!(a6_ready_sweep(&mut p, true), Some(-10.));
    test_clock::advance(Duration::from_millis(300));
    assert_eq!(a6_ready_sweep(&mut p, true), None);
    assert_eq!(a7_coin_glint(&mut p, true), None);
    test_clock::advance(Duration::from_millis(4050));
    assert_eq!(a7_coin_glint(&mut p, true), Some(0));
    assert_eq!(a6_ready_sweep(&mut p, false), None);
    assert_eq!(a7_coin_glint(&mut p, false), None);
    let mut p = off();
    assert_eq!(a6_ready_sweep(&mut p, true), None);
}
#[test]
fn a8_the_turret_rises_then_fills_and_sinks_faster() {
    use crate::clock::test_clock;
    use std::time::Duration;
    test_clock::stop();
    let ms = |n| test_clock::advance(Duration::from_millis(n));
    let mut p = on();
    assert_eq!(a8_turret(&mut p, true), (0., 0.));
    ms(50);
    assert_eq!(a8_turret(&mut p, true), (0.5, 0.));
    ms(50);
    assert_eq!(a8_turret(&mut p, true).0, 1.);
    ms(100);
    assert_eq!(a8_turret(&mut p, true), (1., 1.));
    ms(30);
    assert_eq!(a8_turret(&mut p, false), (0.5, 0.));
    ms(30);
    assert_eq!(a8_turret(&mut p, false), (0., 0.));
    let mut p = off();
    assert_eq!(a8_turret(&mut p, true), (1., 1.));
    assert_eq!(a8_turret(&mut p, false), (0., 0.));
}
#[test]
fn b6_dims_on_death_and_lifts_the_skills_60_ms_apart() {
    assert_eq!(b6_dim(true, Some(0.), 0.), 0.);
    assert_eq!(b6_dim(true, Some(0.4), 0.), 1.);
    assert_eq!(b6_dim(true, None, 0.), 1.);
    assert_eq!(b6_dim(false, Some(0.06), 0.06), 1.);
    assert_eq!(b6_dim(false, Some(0.46), 0.06), 0.);
    assert!(b6_dim(false, Some(0.2), 0.12) > b6_dim(false, Some(0.2), 0.));
    assert_eq!(b6_dim(false, None, 0.), 0.);
}
#[test]
fn first_sight_never_animates_and_only_a_change_does() {
    let mut p = on();
    assert_eq!(b4_level_lift(&mut p, 4, 0xffffffff), 0xffffffff);
    assert_ne!(b4_level_lift(&mut p, 5, 0xffffffff), 0xffffffff);
    // Gold starts at rest on its first value.
    assert_eq!(b2_gold_roll(&mut p, 500), 500);
    // Learning a slot at first sight (match start, swap) drains nothing.
    assert_eq!(b4_learned_drain(&mut p, 2, true), (None, false));
    let mut q = on();
    b4_learned_drain(&mut q, 2, false);
    let (height, cue) = b4_learned_drain(&mut q, 2, true);
    assert!(height.is_some_and(|h| h > 70.) && !cue);
    // An item appearing in an empty slot fades in; the first sight does not.
    assert_eq!(b5_item_bought(&mut p, 0, Some("a")), (1., 0.));
    b5_item_bought(&mut p, 1, None);
    let (alpha, edge) = b5_item_bought(&mut p, 1, Some("b"));
    assert!(alpha < 0.05 && edge == 1.);
    // B1: a drop turns the trail the warning colour; healing does not.
    let mut b = on();
    assert_eq!(b1_damage_chunk(&mut b, 80., 0xefe6cfff), 0xefe6cfff);
    assert_eq!(b1_damage_chunk(&mut b, 90., 0xefe6cfff), 0xefe6cfff);
    assert_eq!(b1_damage_chunk(&mut b, 60., 0xefe6cfff), WARNING);
    // D1: the first kill sweeps, a death count staying the same does not.
    let mut d = on();
    d1_stats_hairline(&mut d, Some(0), true);
    assert_eq!(
        d1_stats_hairline(&mut d, Some(0), true).sources()[0].1,
        "visible: false;"
    );
    assert!(d1_stats_hairline(&mut d, Some(1), true).sources()[0]
        .1
        .starts_with("visible: true"));
}
#[test]
fn off_returns_every_input_unchanged() {
    let mut p = off();
    assert_eq!(a1_purchase_breathe(&mut p, true, 0xfdee00ff), 0xfdee00ff);
    assert_eq!(s5_low_health_heartbeat(&mut p, 0.6), 0.6);
    b1_damage_chunk(&mut p, 90., 0xefe6cfff);
    assert_eq!(b1_damage_chunk(&mut p, 40., 0xefe6cfff), 0xefe6cfff);
    assert_eq!(b2_gold_roll(&mut p, 10), 10);
    assert_eq!(b2_gold_roll(&mut p, 900), 900);
    b4_level_lift(&mut p, 2, 0xffffffff);
    assert_eq!(b4_level_lift(&mut p, 3, 0xffffffff), 0xffffffff);
    b4_learned_drain(&mut p, 1, false);
    assert_eq!(b4_learned_drain(&mut p, 1, true), (None, false));
    b5_item_bought(&mut p, 0, None);
    assert_eq!(b5_item_bought(&mut p, 0, Some("x")), (1., 0.));
    b5_next_item(&mut p, Some("a"));
    assert_eq!(b5_next_item(&mut p, Some("b")), 1.);
    assert_eq!(c1_slot_hover(&mut p, 0, true), 0.);
    assert_eq!(c2_item_press(&p, 1.), 1.);
}
#[test]
fn off_writes_the_end_state_of_every_new_node() {
    let mut p = off();
    s6_window_entrance(&mut p, false, 1360.);
    for (_, source) in a2_recall_progress(&mut p, true, true)
        .sources()
        .into_iter()
        .chain(a3_drain_comet(&mut p, 0, true, 30., 0xffffffff).sources())
        .chain(d1_stats_hairline(&mut p, Some(3), true).sources())
        .chain(s6_window_entrance(&mut p, true, 1360.))
    {
        assert!(source.starts_with("visible: false"), "{source}");
    }
    b6_death_dim(&mut p, Some(true), true);
    for (_, source) in b6_death_dim(&mut p, Some(false), true).sources() {
        assert!(source.starts_with("visible: false"), "{source}");
    }
}
#[test]
fn death_darkens_only_the_skill_slots_under_their_cooldown_numbers() {
    // Under the slot's cooldown number, key and lock (z 1005 and up).
    assert_eq!(B6_Z, 1004);
    let mut p = Pass::default();
    p.set_on(true);
    b6_death_dim(&mut p, Some(true), true);
    let b6 = b6_death_dim(&mut p, Some(false), true);
    let writes = b6.sources();
    assert_eq!(writes.len(), 3);
    assert!(writes.iter().all(|(id, _)| id.starts_with("b6_veil_skill")));
    // The drawn veils carry what the nodes received.
    for ((_, source), (shown, color)) in writes.iter().zip(b6.view()) {
        assert_eq!(source, &format!("visible: {shown}; color: #{color:08x};"));
    }
}
#[test]
fn turning_on_late_replays_nothing() {
    let mut p = off();
    b4_level_lift(&mut p, 1, 0xffffffff);
    b4_level_lift(&mut p, 2, 0xffffffff);
    p.set_on(true);
    assert_eq!(b4_level_lift(&mut p, 2, 0xffffffff), 0xffffffff);
}
#[test]
fn s5_heartbeat_quickens_from_3_s_at_the_threshold_to_1_s_at_no_health() {
    assert_eq!(s5_cycle(0.35), 3.);
    assert_eq!(s5_cycle(1.), 1.);
    assert_eq!(s5_cycle(0.), 3.);
    assert!((s5_cycle(0.675) - 2.).abs() < 1e-5);
    // Depth 70-100 %: the first frame is at full strength.
    let mut p = on();
    assert_eq!(s5_low_health_heartbeat(&mut p, 0.8), 0.8);
    for _ in 0..20 {
        let s = s5_low_health_heartbeat(&mut p, 0.8);
        assert!((0.56 - 1e-4..=0.8).contains(&s));
    }
}
#[test]
fn s6_plays_once_per_show_and_not_on_a_quick_reopen() {
    let mut p = on();
    s6_window_entrance(&mut p, false, 1360.);
    let shown = s6_window_entrance(&mut p, true, 1360.);
    assert!(shown[1].1.starts_with("visible: true"));
    // Still shown (a page change): it runs on, it does not restart.
    let at = p.age("s6");
    s6_window_entrance(&mut p, true, 1360.);
    assert!(p.age("s6") >= at);
    // Hidden and shown again at once: no restart.
    p.forget("s6");
    s6_window_entrance(&mut p, false, 1360.);
    s6_window_entrance(&mut p, true, 1360.);
    assert!(p.age("s6").is_none());
}
#[test]
fn shop_opening_has_only_a_fade_in_every_state() {
    for mut p in [on(), off()] {
        assert!(!s6_shop_nodes((1360, 850), 1590).contains("s6_line"));
        for shown in [false, true, true, false] {
            let writes = s6_shop_entrance(&mut p, shown);
            assert_eq!(writes.len(), 1);
            assert_eq!(writes[0].0, "s6_veil");
        }
    }
}
#[test]
fn s7_converges_from_10_px_then_fades() {
    assert_eq!(s7_motion(0.), (10., 1.));
    assert_eq!(s7_motion(S7_CONVERGE), (0., 1.));
    assert_eq!(s7_motion(S7_CONVERGE + S7_FADE).1, 0.);
}
