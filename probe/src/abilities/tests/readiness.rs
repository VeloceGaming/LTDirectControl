//! Tests for `abilities.rs`: readiness.
use super::*;
#[test]
fn backswing_requires_observed_attack_commit_and_retained_ready_cast() {
    let (a, c, log) = setup(2, 5);
    a.observe_level((1, 33, 1), 7, 1);
    budget(&a, 3);
    a.observe_attack_started((1, 33, 1), 7, 5, 60);
    a.update(keys(true, false), true, &c, &log);
    take(&a, &[], |_| false, &log);
    assert!(!a.attack_interrupt((1, 33, 1), 7, 5, 55));
    assert!(a.attack_interrupt((1, 33, 1), 7, 6, 54));
    assert!(!a.attack_interrupt((1, 33, 1), 8, 6, 54));
    assert!(!a.attack_interrupt((1, 34, 1), 7, 6, 54));
    assert!(!a.attack_interrupt((1, 33, 1), 7, 6, 61));
    a.clear_commands();
    assert!(!a.attack_interrupt((1, 33, 1), 7, 6, 54));
}
#[test]
fn manual_release_needs_only_the_passed_hit_tick_and_current_attack() {
    let (a, _c, _log) = setup(2, 5);
    budget(&a, 3);
    assert!(a.committed_attack_start((1, 33, 1), 7, 20, 30).is_none());
    a.observe_attack_started((1, 33, 1), 7, 13, 50);
    // Hit tick 13 must be strictly passed; no skill request is needed.
    assert!(a.committed_attack_start((1, 33, 1), 7, 13, 37).is_none());
    assert!(a.committed_attack_start((1, 33, 1), 7, 14, 36).is_some());
    assert!(a.committed_attack_start((1, 33, 1), 8, 14, 36).is_none());
    assert!(a.committed_attack_start((1, 34, 1), 7, 14, 36).is_none());
    // A cooldown above the attack's own start belongs to a later attack.
    assert!(a.committed_attack_start((1, 33, 1), 7, 14, 51).is_none());
    // Leaving action 3 forgets the attack.
    budget(&a, 0);
    assert!(a.committed_attack_start((1, 33, 1), 7, 14, 36).is_none());
}
#[test]
fn declared_uses_prevent_rounding_phantom_counts_and_reject_single_use() {
    let c = Charges {
        capacity: 5,
        cost: 1,
        uses: 3,
    };
    assert_eq!(c.remaining(0), 3); // capacity/cost alone would report five.
    assert!(!Charges {
        capacity: 3,
        cost: 1,
        uses: 1
    }
    .multi());
    let (a, _camera, _log) = setup(2, 5);
    budget(&a, 0);
    assert_eq!(a.hud_skills().period[0], Some(120)); // one use's refill: the bar.
    a.0.lock().unwrap().charges.as_mut().unwrap().1 = Instant::now() - Duration::from_millis(260);
    assert_eq!(a.hud_skills().uses[0], Some(3));
    assert_eq!(a.hud_skills().ready[0], None); // display retention never authorizes a cast.
    assert_eq!(a.hud_skills().period[0], None);
    a.observe_charges(
        (1, 33, 1),
        7,
        [Some(Charges {
            capacity: 3,
            cost: 1,
            uses: 1,
        }); 3],
    );
    assert_eq!(a.hud_skills().uses[0], None);
    a.reset_session(Keys::default());
    assert_eq!(a.hud_skills().uses[0], None);
}
#[test]
fn charges_follow_the_games_cooldown_read() {
    let read = |cooltime, max_charges, unlocked| mod_api_stable::CooldownV1 {
        cooltime,
        max_charges,
        unlocked,
        ..Default::default()
    };
    // A 3-use slot on a 360-tick cycle: each use costs 120 ticks, which
    // is also the cooldown bar's full length.
    let c = Charges::from_cooldown(read(360, 3, true));
    assert_eq!(
        c,
        Some(Charges {
            capacity: 360,
            cost: 120,
            uses: 3
        })
    );
    assert_eq!(c.map(Charges::period), Some(120));
    // One use: the bar is the whole cycle. A slot with no cooldown at all.
    let one = Charges::from_cooldown(read(90, 1, true));
    assert_eq!(one.map(|c| (c.uses, c.period())), Some((1, 90)));
    assert_eq!(
        Charges::from_cooldown(read(0, 2, true)).map(|c| c.uses),
        Some(1)
    );
    // Locked (not learned yet) or an absurd count: nothing.
    assert!(Charges::from_cooldown(read(360, 3, false)).is_none());
    assert!(Charges::from_cooldown(read(360, 65, true)).is_none());
    // The remaining uses follow the remaining cooldown, as before.
    let c = Charges::from_cooldown(read(360, 3, true)).unwrap();
    assert_eq!(c.remaining(0), 3);
    assert_eq!(c.remaining(130), 1);
    assert_eq!(c.remaining(360), 0);
    // The next use's refill while some are left (Ghost W in play, 0.6.5:
    // a 900-tick cycle, 3 uses, the counter at 300 after one use: two
    // left, the third in 300 ticks; the game's read said 299, a tick
    // behind the counter).
    let ghost = Charges::from_cooldown(read(900, 3, true)).unwrap();
    assert_eq!(ghost.refill(300), Some(300));
    assert_eq!(ghost.refill(450), Some(150));
    assert_eq!(ghost.refill(0), None); // all three ready
    assert_eq!(ghost.refill(700), None); // none left: the ordinary cooldown
    assert_eq!(
        Charges::from_cooldown(read(90, 1, true))
            .unwrap()
            .refill(30),
        None
    );
}
#[test]
fn busy_cast_keeps_target_identity_and_casts_once_after_animation() {
    let (a, c, log) = setup(0, 7);
    budget(&a, 3);
    a.update(keys(true, false), true, &c, &log);
    let u = enemy(29, (300_000, 200_000));
    assert_eq!(
        take(&a, &[u], |_| false, &log),
        Some(InputV1::move_to(200_000, 200_000))
    );
    a.update(
        Keys {
            cursor: Some((800., 537.)),
            ..keys(false, false)
        },
        true,
        &c,
        &log,
    );
    budget(&a, 0);
    let moved = enemy(29, (280_000, 200_000));
    let other = enemy(30, u.position);
    let cast = take(&a, &[moved, other], |_| true, &log).unwrap();
    assert_eq!(cast.target.target_id, 29);
    assert!(take(&a, &[moved, other], |_| true, &log).is_none());
}
#[test]
fn busy_native_action_cannot_consume_valid_cast_and_acknowledgement_prevents_replay() {
    let (a, c, log) = setup(1, 5);
    budget(&a, 3);
    a.update(keys(true, false), true, &c, &log);
    assert_eq!(
        take(&a, &[], |_| true, &log),
        Some(InputV1::move_to(200_000, 200_000))
    );
    budget(&a, 0);
    let cast = take(&a, &[], |_| true, &log).unwrap();
    a.acknowledge_native((1, 33, 1), 7, 1, false, 3, &log); // Different slot cannot dismiss Q.
    assert!(a.0.lock().unwrap().dispatched.is_some());
    a.acknowledge_native((1, 33, 1), 7, 0, false, 3, &log);
    budget(&a, 0);
    assert_eq!(take(&a, &[], |_| true, &log), Some(cast));
    a.acknowledge_native((1, 33, 1), 7, 0, true, 4, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
    assert!(a.0.lock().unwrap().dispatched.is_none());
}
#[test]
fn busy_queue_expires_and_cooldown_rejection_never_waits_for_recharge() {
    let (a, c, log) = setup(1, 5);
    budget(&a, 4);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_some());
    a.0.lock().unwrap().pending.as_mut().unwrap().at = Instant::now() - Duration::from_secs(2);
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.observe_actor((1, 33, 1), Some(7), Some((200_000, 200_000)), [360, 0, 0]);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_none());
    a.observe_actor((1, 33, 1), Some(7), Some((200_000, 200_000)), [0; 3]);
    assert!(take(&a, &[], |_| true, &log).is_none());
}
#[test]
fn newly_started_action_gets_one_refresh_but_other_rejections_do_not_queue() {
    let (a, c, log) = setup(1, 5);
    budget(&a, 0); // Last observation predates a newly started action.
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_some());
    budget(&a, 4);
    assert!(take(&a, &[], |_| false, &log).is_some());
    budget(&a, 0);
    assert!(take(&a, &[], |_| true, &log).is_some());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| false, &log).is_some());
    assert!(take(&a, &[], |_| false, &log).is_none());
    assert!(take(&a, &[], |_| true, &log).is_none());
}
#[test]
fn native_charge_budget_keeps_multi_use_readiness_until_last_cast() {
    let (a, _c, _log) = setup(2, 5);
    budget(&a, 0);
    for (cooldown, uses, ready, wait) in [
        (0, 3, true, 0),
        (120, 2, true, 0),
        (240, 1, true, 0),
        (360, 0, false, 120),
        (241, 0, false, 1),
        (240, 1, true, 0),
    ] {
        a.observe_actor(
            (1, 33, 1),
            Some(7),
            Some((200_000, 200_000)),
            [cooldown, 0, 0],
        );
        let hud = a.hud_skills();
        assert_eq!(hud.uses[0], Some(uses));
        assert_eq!(hud.uses_max[0], Some(3));
        assert_eq!(hud.ready[0], Some(ready));
        assert_eq!(hud.wait[0], Some(wait));
    }
}
#[test]
fn an_unlearned_or_locked_skill_is_never_sent_even_when_the_game_accepts_it() {
    // `valid` stands for the game's own input check, which on 0.6.5
    // accepted a skill not learned yet (1.5.0-dev24, Crossbowman W).
    let press = |level: usize, locked: Option<[bool; 3]>| {
        let (a, camera, log) = setup(2, 5);
        a.observe_level((1, 33, 1), 7, level);
        if let Some(locked) = locked {
            a.observe_locked((1, 33, 1), 7, locked);
        }
        budget(&a, 0);
        a.update(keys(true, false), true, &camera, &log);
        take(&a, &[], |_| true, &log).is_some()
    };
    // Below the slot's level (Q needs 1).
    assert!(!press(0, None));
    // Learned by level, but the game's cooldown read says locked.
    assert!(!press(5, Some([true, false, false])));
    // Learned and unlocked, or no lock reading yet: sent as before.
    assert!(press(5, Some([false, true, true])));
    assert!(press(5, None));
}
#[test]
fn geometry_sampling_is_identity_scoped_throttled_and_resets_on_death() {
    let (a, _, log) = setup(2, 0);
    let key = (1, 33, 1);
    assert!(a.geometry_due(key, 7));
    assert!(!a.geometry_due(key, 8));
    a.observe_geometry((2, 33, 1), 7, Default::default(), &log);
    assert!(a.geometry_due(key, 7));
    a.observe_geometry(key, 7, Default::default(), &log);
    assert!(!a.geometry_due(key, 7));
    let mut s = a.0.lock().unwrap();
    s.geometry.as_mut().unwrap().1 = Instant::now() - Duration::from_millis(101);
    drop(s);
    assert!(a.geometry_due(key, 7));
    a.observe_actor(key, Some(7), None, [0; 3]);
    assert!(a.0.lock().unwrap().geometry.is_none());
}
#[test]
fn expired_or_wrong_match_metadata_does_not_guess_or_queue_casts() {
    let (a, c, log) = setup(1, 6);
    a.0.lock().unwrap().metadata.as_mut().unwrap().at = Instant::now() - Duration::from_secs(1);
    a.update(keys(true, false), true, &c, &log);
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.observe_metadata(
        (1, 33, 1),
        7,
        [Descriptor::from_fields(1, 6, 70_000, 0, 1, 0); 3],
        &log,
    );
    assert!(take(&a, &[], |_| true, &log).is_none());
    a.update(keys(false, false), true, &c, &log);
    a.update(keys(true, false), true, &c, &log);
    a.observe_actor((9, 34, 1), Some(7), Some((200_000, 200_000)), [0; 3]);
    assert!(take(&a, &[], |_| true, &log).is_none());
}
#[test]
fn native_ranges_include_level_growth_and_bonus_and_reject_missing_effects() {
    assert_eq!(
        Descriptor::from_fields(1, 6, 70_000, 5_000, 3, 2_000)
            .unwrap()
            .range,
        82_000
    );
    assert!(Descriptor::from_fields(u32::MAX, 6, 70_000, 0, 1, 0).is_none());
    assert!(Descriptor::from_fields(1, 14, 70_000, 0, 1, 0).is_none());
    assert!(Descriptor::from_fields(1, 6, u64::MAX, 5_000, 3, 0).is_none());
}
