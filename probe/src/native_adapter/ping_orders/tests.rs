//! Tests for `ping_orders.rs`.
use super::*;

const SERPEN_TAKE: Objective = Objective::pit(Objective::SERPEN, Objective::SETUP, false);
fn facts(tick: u64, objective: Objective, reason: (u8, u64)) -> Facts {
    Facts {
        tick,
        objective,
        reason,
        seen: [0; 5],
        battle: false,
    }
}
fn one(index: usize) -> [bool; 5] {
    std::array::from_fn(|i| i == index)
}
/// A laner's think on PassiveLine, lane `line`.
fn laning(tick: u64, line: u8) -> Think {
    Think {
        tick,
        plan: PlanKind::PassiveLine,
        raw_plan: 3,
        line,
        push_basis: 2,
        tps: 60,
        kind0: true,
        ..Think::default()
    }
}
fn fighting(tick: u64) -> Think {
    Think {
        plan: PlanKind::Battle,
        raw_plan: 1,
        ..laning(tick, 0)
    }
}

#[test]
fn the_battle_byte_is_byte_two_and_the_phase_byte_one() {
    assert_eq!(Objective::SERPEN_SETUP_BATTLE.u24(), 0x01_01_01);
    assert_eq!(Objective::MORGARD_SETUP_BATTLE.u24(), 0x01_01_00);
    assert_eq!(SERPEN_TAKE.u24(), 0x00_01_01);
    assert_eq!(SERPEN_TAKE.text(), "0x000101[Serpen(Setup)]");
    assert_eq!(
        Objective::with_lane(Objective::NEXUS, 2).text(),
        "0x000204[Nexus(2=Bottom)]"
    );
    assert_eq!(Objective::NONE.u24(), 0xff);
}

#[test]
fn an_objective_is_set_then_asked_again_only_while_none() {
    let mut o = Orders::default();
    let n = o.post(Send::Objective(SERPEN_TAKE), one(3));
    let p = o.step(3, facts(100, Objective::NONE, (0x20, 10)));
    assert_eq!((p.serial, p.set), (n, Some(SERPEN_TAKE)));
    o.written(3, (0x20, 10));
    assert_eq!(o.step(3, facts(110, SERPEN_TAKE, (0x20, 10))).set, None);
    let p = o.step(3, facts(120, Objective::NONE, (0x29, 115)));
    assert_eq!(p.set, Some(SERPEN_TAKE));
    o.written(3, (0x29, 115));
    assert_eq!(
        o.step(3, facts(130, Objective::NONE, (0x29, 115))).set,
        Some(SERPEN_TAKE)
    );
    assert_eq!(
        o.step(2, facts(130, Objective::NONE, (0, 0))),
        Plan::default()
    );
}

#[test]
fn a_permanent_reason_newer_than_the_write_ends_it_and_an_old_one_does_not() {
    let mut o = Orders::default();
    o.post(Send::Objective(SERPEN_TAKE), one(0));
    o.step(0, facts(100, Objective::NONE, (0x21, 40)));
    o.written(0, (0x21, 40));
    assert_eq!(
        o.step(0, facts(110, Objective::NONE, (0x21, 40))).set,
        Some(SERPEN_TAKE)
    );
    o.written(0, (0x21, 40));
    let p = o.step(0, facts(120, Objective::NONE, (0x21, 118)));
    assert_eq!(p.set, None);
    assert!(p.lines[0].contains("ended=refused"), "{:?}", p.lines);
    assert!(p.lines[0].contains("reason=0x21"));
    assert_eq!(o.step(0, facts(130, Objective::NONE, (0, 0))).set, None);
}

#[test]
fn it_never_writes_over_the_ais_own_choice_and_ends_with_the_window() {
    let mut o = Orders::default();
    let nexus = Objective::with_lane(Objective::NEXUS, 0);
    o.post(Send::Objective(nexus), one(2));
    o.step(2, facts(100, Objective::NONE, (0, 0)));
    o.written(2, (0, 0));
    let p = o.step(2, facts(105, Objective::SERPEN_SETUP_BATTLE, (0, 0)));
    assert_eq!(p.set, None);
    assert!(p.lines[0].contains("ended=ai_choice by=0x010101"));
    o.post(Send::Objective(nexus), one(2));
    o.step(2, facts(200, Objective::NONE, (0, 0)));
    o.written(2, (0, 0));
    assert!(o.step(2, facts(400, nexus, (0, 0))).lines.is_empty());
    let p = o.step(2, facts(200 + STANDING_TICKS + 1, nexus, (0, 0)));
    assert!(p.lines[0].contains("ended=window result=holds held=2"));
    assert!(!permanent(0x04) && permanent(0x03) && permanent(0x28));
    assert!(!permanent(0x30) && !permanent(0x29) && !permanent(0x31));
}

#[test]
fn a_teammate_on_it_is_written_nothing_and_accepted() {
    let mut o = Orders::default();
    let hunt = Objective::pit(Objective::SERPEN, 3, true);
    let n = o.post(Send::Objective(SERPEN_TAKE), one(1));
    let p = o.step(1, facts(100, hunt, (0, 0)));
    assert_eq!(p.set, None, "Setup never over Hunt");
    assert!(p.lines[0].contains("answer=on_it"), "{:?}", p.lines);
    assert_eq!(o.answers(n)[1], Some(Status::Accepted));
    let top = Objective::with_lane(Objective::NEXUS, 0);
    let mid = Objective::with_lane(Objective::NEXUS, 1);
    assert!(on_it(top, top) && !on_it(top, mid) && !on_it(top, Objective::NONE));
    assert!(on_it(Objective::DEFENSE, Objective::DEFENSE));
    o.post(Send::Objective(top), one(2));
    assert_eq!(o.step(2, facts(120, mid, (0, 0))).set, Some(top));
}

#[test]
fn a_fog_ping_writes_the_unseen_longest_enemy_once_for_all() {
    let mut o = Orders::default();
    let fog = Fog {
        at: (300_000, 400_000),
        enemy: None,
        visible: [true, false, false, true, false],
    };
    let n = o.post(Send::Fog(fog), [true, true, false, false, false]);
    let mut f = facts(100, Objective::NONE, (0, 0));
    // Enemy 0 is seen longest ago but visible now: enemy 4 it is.
    f.seen = [1, 90, 50, 2, 40];
    assert_eq!(o.step(0, f).vision, Some((4, (300_000, 400_000))));
    assert_eq!(o.answers(n)[0], Some(Status::Sent));
    // The second teammate gets the same enemy, whatever he saw.
    f.seen = [0, 0, 0, 0, 99];
    assert_eq!(o.step(1, f).vision.map(|v| v.0), Some(4));
    o.post(
        Send::Fog(Fog {
            enemy: Some(2),
            ..fog
        }),
        one(3),
    );
    assert_eq!(o.step(3, f).vision.map(|v| v.0), Some(2));
}

#[test]
fn the_same_reason_three_times_in_a_row_is_a_refusal() {
    let mut o = Orders::default();
    let defense = Objective::with_lane(Objective::DEFENSE_LINE, 1);
    let n = o.post(Send::Objective(defense), one(3));
    o.step(3, facts(100, Objective::NONE, (0, 0)));
    o.written(3, (0, 0));
    for (k, tick) in [110u64, 120].into_iter().enumerate() {
        let p = o.step(3, facts(tick, Objective::NONE, (0x06, tick - 2)));
        assert_eq!(p.set, Some(defense), "clear {}", k + 1);
        o.written(3, (0x06, tick - 2));
    }
    let p = o.step(3, facts(130, Objective::NONE, (0x06, 128)));
    assert_eq!(p.set, None);
    assert!(
        p.lines[0].contains("ended=refused same_reason x3 held=0 retries=2 reason=0x06"),
        "{:?}",
        p.lines
    );
    assert_eq!(o.answers(n)[3], Some(Status::Declined));
}

#[test]
fn a_newer_order_replaces_the_old_and_the_setter_refused_ends_it() {
    // Superseded 2026-11-04 (1.7.1-dev18, spec section 11.6): a fog
    // ping no longer replaces the take; the take is asked again at the
    // same step.
    let mut o = Orders::default();
    let take = o.post(Send::Objective(SERPEN_TAKE), one(3));
    o.step(3, facts(100, Objective::NONE, (0, 0)));
    let fog = Fog {
        at: (1, 1),
        enemy: Some(0),
        visible: [false; 5],
    };
    o.post(Send::Fog(fog), one(3));
    let p = o.step(3, facts(101, Objective::NONE, (0, 0)));
    assert_eq!(
        (p.serial, p.set, p.vision.is_some()),
        (take, Some(SERPEN_TAKE), true)
    );
    let n = o.post(Send::Objective(SERPEN_TAKE), one(3));
    o.step(3, facts(200, Objective::NONE, (0, 0)));
    o.not_written(3);
    assert_eq!(o.answers(n)[3], Some(Status::Unsent));
    assert_eq!(
        o.step(3, facts(201, Objective::NONE, (0, 0))),
        Plan::default()
    );
}

#[test]
fn a_hold_writes_both_flags_at_every_think_and_puts_them_back() {
    let mut o = Orders::default();
    let n = o.post_window(Drive::Hold { lane: 2 }, one(3));
    assert_eq!(o.answers(n)[3], Some(Status::Pending));
    let mut t = laning(1000, 2);
    t.waiting = 1;
    let (w, lines) = o.drive(3, t);
    assert_eq!(
        w,
        [
            Write::Flag(Flag::HoldWave, 1),
            Write::Flag(Flag::Waiting, 1)
        ]
    );
    assert!(lines[0].contains("answer=Accepted") && lines[0].contains("until=1600"));
    assert_eq!(o.answers(n)[3], Some(Status::Accepted));
    // Every think again; a fight meanwhile: busy, nothing written.
    assert_eq!(o.drive(3, laning(1100, 2)).0.len(), 2);
    assert!(o.drive(3, fighting(1200)).0.is_empty());
    assert_eq!(o.answers(n)[3], Some(Status::Busy));
    // The window's end: the saved values back (hold 0, waiting 1).
    let (w, lines) = o.drive(3, laning(1600, 2));
    assert_eq!(
        w,
        [
            Write::Flag(Flag::HoldWave, 0),
            Write::Flag(Flag::Waiting, 1)
        ]
    );
    assert!(lines[0].contains("why=window result=Accepted"), "{lines:?}");
    assert_eq!(o.answers(n)[3], Some(Status::Accepted));
    assert!(o.drive(3, laning(1700, 2)).0.is_empty(), "done");
}

#[test]
fn a_rebuilt_plan_keeps_its_own_values_and_the_client_can_close() {
    let mut o = Orders::default();
    let n = o.post_window(Drive::Hold { lane: 0 }, one(0));
    o.drive(0, laning(100, 0));
    o.close(Some(n));
    // Closed while the plan was rebuilt (push_basis changed): nothing
    // is put back.
    let mut t = laning(130, 0);
    t.push_basis = 5;
    t.hold_wave = 1;
    let (w, lines) = o.drive(0, t);
    assert!(w.is_empty());
    assert!(lines[0].contains("why=closed"), "{lines:?}");
    // On another lane, or never laning: declined at the end.
    let n = o.post_window(Drive::Hold { lane: 1 }, one(0));
    o.drive(0, laning(200, 0));
    assert_eq!(o.answers(n)[0], Some(Status::Busy));
    o.drive(0, laning(200 + 600, 0));
    assert_eq!(o.answers(n)[0], Some(Status::Declined));
}

#[test]
fn the_bottom_supports_hold_is_refused_once_the_games_rule_runs() {
    let mut o = Orders::default();
    let n = o.post_window(Drive::Hold { lane: 2 }, one(4));
    let mut t = laning(100, 2);
    t.support_rule = true;
    let (w, lines) = o.drive(4, t);
    assert!(w.is_empty());
    assert!(
        lines[0].contains("why=support_rule result=Declined"),
        "{lines:?}"
    );
    assert_eq!(o.answers(n)[4], Some(Status::Declined));
}

#[test]
fn retreat_latches_a_fight_regroups_a_laner_and_declines_the_rest() {
    let mut o = Orders::default();
    let n = o.post_window(Drive::Retreat, [true, true, true, false, false]);
    // A fighter: the latch to the window's end (5 s at 60 ticks).
    let (w, _) = o.drive(0, fighting(100));
    assert_eq!(w, [Write::Latch(400)]);
    // Latched (the game's update keeps it): not written again.
    let mut t = fighting(110);
    t.latch = (1, 400);
    assert!(o.drive(0, t).0.is_empty());
    // A new fight plan starts with it clear: re-asserted.
    assert_eq!(o.drive(0, fighting(120)).0, [Write::Latch(400)]);
    // A laner: regroup.
    assert_eq!(
        o.drive(1, laning(100, 0)).0,
        [Write::Flag(Flag::RegroupNow, 1)]
    );
    // The jungler: his own plan, declined at once.
    let jungle = Think {
        plan: PlanKind::Other,
        raw_plan: 7,
        ..laning(100, 0)
    };
    let (w, lines) = o.drive(2, jungle);
    assert!(
        w.is_empty() && lines[0].contains("why=own_plan"),
        "{lines:?}"
    );
    assert_eq!(o.answers(n)[2], Some(Status::Declined));
    // At the end the latch clears itself; the laner's flag goes back.
    let mut t = fighting(400);
    t.latch = (1, 400);
    assert!(o.drive(0, t).0.is_empty());
    assert_eq!(
        o.drive(1, laning(400, 0)).0,
        [Write::Flag(Flag::RegroupNow, 0)]
    );
}

#[test]
fn a_newer_window_puts_back_the_old_one_without_undoing_itself() {
    // Enemy missing, then Retreat on the same laner.
    let mut o = Orders::default();
    let fog = Fog {
        at: (1, 1),
        enemy: None,
        visible: [false; 5],
    };
    let n = o.post_missing(fog, [true; 5], one(2));
    assert_eq!(o.step(2, facts(100, Objective::NONE, (0, 0))).serial, n);
    assert_eq!(o.answers(n)[2], Some(Status::Pending), "the window answers");
    o.drive(2, laning(100, 1));
    assert_eq!(o.answers(n)[2], Some(Status::Accepted));
    o.post_window(Drive::Retreat, one(2));
    let mut t = laning(110, 1);
    t.regroup_now = 1;
    let (w, _) = o.drive(2, t);
    assert_eq!(
        w,
        [
            Write::Flag(Flag::RegroupNow, 0),
            Write::Flag(Flag::RegroupNow, 1)
        ],
        "the old put back first, then the new: 1 stays"
    );
    // An early end of a retreat clears only the mod's own latch.
    let mut o = Orders::default();
    let n = o.post_window(Drive::Retreat, one(0));
    o.drive(0, fighting(100));
    o.close(Some(n));
    let mut t = fighting(130);
    t.latch = (1, 400);
    assert_eq!(o.drive(0, t).0, [Write::Unlatch]);
    let n = o.post_window(Drive::Retreat, one(0));
    o.drive(0, fighting(200));
    o.close(Some(n));
    let mut t = fighting(230);
    t.latch = (1, 999);
    assert!(o.drive(0, t).0.is_empty(), "the game's own latch");
}

#[test]
fn a_fog_ping_never_ends_a_running_objective() {
    let mut o = Orders::default();
    let take = o.post(Send::Objective(SERPEN_TAKE), one(3));
    o.step(3, facts(100, Objective::NONE, (0, 0)));
    o.written(3, (0, 0));
    let fog = Fog {
        at: (1, 1),
        enemy: Some(0),
        visible: [false; 5],
    };
    let n = o.post(Send::Fog(fog), [true; 5]);
    // His next step: the vision write and the take asked again.
    let p = o.step(3, facts(110, Objective::NONE, (0, 0)));
    assert_eq!(p.vision, Some((0, (1, 1))));
    assert_eq!(p.set, Some(SERPEN_TAKE));
    assert_eq!(o.answers(n)[0], Some(Status::Pending), "not his step yet");
    assert_eq!(o.answers(take)[3], Some(Status::Busy));
    let p = o.step(0, facts(110, Objective::NONE, (0, 0)));
    assert_eq!(
        (p.vision.is_some(), o.answers(n)[0]),
        (true, Some(Status::Sent))
    );
}

#[test]
fn a_fog_ping_leaves_a_running_window_alone_and_answers_for_itself() {
    let fog = Fog {
        at: (1, 1),
        enemy: Some(0),
        visible: [false; 5],
    };
    // On my way's hold on the bottom laner, then a fog ping to everyone
    // (the armed click) and Enemy missing elsewhere (its fog part).
    for missing in [false, true] {
        let mut o = Orders::default();
        let hold = o.post_window(Drive::Hold { lane: 2 }, one(3));
        o.drive(3, laning(100, 2));
        let n = if missing {
            o.post_missing(fog, [true; 5], one(2))
        } else {
            o.post(Send::Fog(fog), [true; 5])
        };
        assert_eq!(o.step(3, facts(110, Objective::NONE, (0, 0))).serial, n);
        assert_eq!(o.answers(n)[3], Some(Status::Sent));
        // The hold keeps writing, nothing put back, and the fog's
        // answer stays.
        let (w, lines) = o.drive(3, laning(120, 2));
        assert_eq!(
            w,
            [
                Write::Flag(Flag::HoldWave, 1),
                Write::Flag(Flag::Waiting, 1)
            ],
            "{lines:?}"
        );
        assert_eq!(o.answers(n)[3], Some(Status::Sent));
        assert_eq!(o.answers(hold)[3], None, "the latest order's row");
    }
    // An objective order still replaces the window.
    let mut o = Orders::default();
    o.post_window(Drive::Hold { lane: 2 }, one(3));
    let mut t = laning(100, 2);
    t.hold_wave = 0;
    o.drive(3, t);
    o.post(Send::Objective(SERPEN_TAKE), one(3));
    let (_, lines) = o.drive(3, laning(110, 2));
    assert!(lines[0].contains("drive replaced"), "{lines:?}");
}

#[test]
fn no_write_ever_goes_under_another_plan() {
    let kinds = [PlanKind::Battle, PlanKind::PassiveLine, PlanKind::Other];
    for drive in [Drive::Hold { lane: 0 }, Drive::Regroup, Drive::Retreat] {
        for a in kinds {
            for b in kinds {
                for c in kinds {
                    let mut o = Orders::default();
                    o.post_window(drive, one(0));
                    for (k, plan) in [a, b, c].into_iter().enumerate() {
                        let t = Think {
                            plan,
                            ..laning(100 + 200 * k as u64, 0)
                        };
                        let (writes, _) = o.drive(0, t);
                        assert!(
                            writes.iter().all(|w| w.owner() == plan),
                            "{drive:?} {writes:?}"
                        );
                        if k == 1 {
                            o.post_window(Drive::Retreat, one(0));
                        }
                    }
                }
            }
        }
    }
    // Not kind 0, or no clock: nothing written, declined.
    let mut o = Orders::default();
    let n = o.post_window(Drive::Regroup, one(0));
    let t = Think {
        kind0: false,
        ..laning(100, 0)
    };
    assert!(o.drive(0, t).0.is_empty());
    assert_eq!(o.answers(n)[0], Some(Status::Declined));
}
