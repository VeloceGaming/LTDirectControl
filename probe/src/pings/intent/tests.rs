//! Tests for `intent.rs`.
use super::*;
const REACH: PingReach = PingReach {
    calls: true,
    objectives: true,
};
fn team(me: u8) -> Team {
    Team {
        me: Some(me),
        pos: std::array::from_fn(|i| Some((i as u64 * 100_000, 500_000))),
        reach: REACH,
    }
}
fn mask(on: &[usize]) -> Mask {
    std::array::from_fn(|i| on.contains(&i))
}
fn lane(lane: u8) -> Place {
    Place::Lane {
        lane,
        at: (90_000, 500_000),
        enemy: None,
    }
}
fn here(place: Place) -> Here {
    Here {
        place,
        near_me: None,
    }
}
const SERPEN: Pit = Pit {
    tag: Objective::SERPEN,
    at: (610_000, 610_000),
};
const MORGARD: Pit = Pit {
    tag: Objective::MORGARD,
    at: (288_000, 288_000),
};
const ALL: [Glyph; 14] = [
    Glyph::Go,
    Glyph::Defend,
    Glyph::Missing,
    Glyph::Take,
    Glyph::Contest,
    Glyph::Leave,
    Glyph::Push,
    Glyph::Coming,
    Glyph::Accepted,
    Glyph::Busy,
    Glyph::Declined,
    Glyph::Assist,
    Glyph::Poke,
    Glyph::AllIn,
];

#[test]
fn each_glyph_colour_is_the_one_the_pixel_art_has() {
    let record: serde_json::Value =
        serde_json::from_str(include_str!("../../../../tools/records/ping-assets.json")).unwrap();
    for g in ALL {
        let name = super::super::wheel_draw::stem(g);
        let hex = record["colours"][name].as_str().unwrap();
        assert_eq!(format!("#{:06x}", g.color() >> 8), hex, "{name}");
    }
}

#[test]
fn the_eight_slots_sit_on_their_directions_with_their_words() {
    assert_eq!(Slot::at(0), Some(Slot::OnMyWay), "right");
    assert_eq!(Slot::at(1), Some(Slot::AllIn), "down-right");
    assert_eq!(Slot::at(2), Some(Slot::AssistMe), "down");
    assert_eq!(Slot::at(3), Some(Slot::DefendHere), "down-left");
    assert_eq!(Slot::at(4), Some(Slot::EnemyMissing), "left");
    assert_eq!(Slot::at(5), Some(Slot::Poke), "up-left");
    assert_eq!(Slot::at(6), Some(Slot::Retreat), "up");
    assert_eq!(Slot::at(7), Some(Slot::TakeHere), "up-right");
    assert_eq!(Slot::at(8), None);
    assert_eq!(
        Slot::TakeHere.place_word(Place::Pit(SERPEN)),
        Some(crate::lang::tr("Serpen"))
    );
    assert_eq!(
        Slot::OnMyWay.place_word(lane(2)),
        Some(crate::lang::tr("Bottom lane"))
    );
    assert_eq!(Slot::Retreat.place_word(lane(2)), None);
    let ground = Place::Ground {
        at: (1, 1),
        enemy: None,
    };
    assert_eq!(Slot::TakeHere.place_word(ground), None);
}

#[test]
fn take_and_defend_read_the_lane_with_its_laners_or_everyone() {
    // Bottom lane, from the mid laner (2): bottom's two laners.
    let t = team(2);
    let bottom = mask(&[3, 4]);
    let all = mask(&[0, 1, 3, 4]);
    let choice = |s| wheel(here(lane(2)), s, &t);
    assert_eq!(
        choice(Slot::TakeHere),
        Choice {
            glyph: Glyph::Push,
            order: Order::Send(Send::Objective(Objective::with_lane(4, 2)), bottom)
        }
    );
    assert_eq!(
        choice(Slot::DefendHere).order,
        Order::Send(Send::Objective(Objective::with_lane(3, 2)), bottom)
    );
    // Mid from the mid laner: his own lane's orders go to everyone.
    assert_eq!(
        wheel(here(lane(1)), Slot::TakeHere, &t).order,
        Order::Send(Send::Objective(Objective::with_lane(4, 1)), all)
    );
    // The pit: take, contest; the base: defense to all, push nearest.
    let pit = |s| wheel(here(Place::Pit(SERPEN)), s, &t);
    assert_eq!(
        pit(Slot::TakeHere),
        Choice {
            glyph: Glyph::Take,
            order: Order::Send(Send::Objective(Objective::pit(1, 1, false)), all)
        }
    );
    assert_eq!(
        pit(Slot::DefendHere),
        Choice {
            glyph: Glyph::Contest,
            order: Order::Send(Send::Objective(Objective::pit(1, 1, true)), all)
        }
    );
    let base = here(Place::Base((20_000, 915_000)));
    assert_eq!(
        wheel(base, Slot::DefendHere, &t).order,
        Order::Send(Send::Objective(Objective::DEFENSE), all)
    );
    assert_eq!(
        wheel(base, Slot::TakeHere, &t).order,
        Order::Send(Send::Objective(Objective::with_lane(4, 2)), bottom)
    );
}

#[test]
fn the_ground_calls_the_fight_on_a_near_enemy_and_else_marks() {
    let t = team(0);
    let enemy = Enemy {
        entity: 25,
        index: Some(3),
    };
    let near = Place::Ground {
        at: (1, 1),
        enemy: Some(enemy),
    };
    assert_eq!(
        wheel(here(near), Slot::TakeHere, &t),
        Choice {
            glyph: Glyph::Contest,
            order: Order::Fight(25)
        }
    );
    assert_eq!(wheel(here(near), Slot::DefendHere, &t), mark(Glyph::Defend));
    let empty = Place::Ground {
        at: (1, 1),
        enemy: None,
    };
    assert_eq!(wheel(here(empty), Slot::TakeHere, &t), mark(Glyph::Go));
}

#[test]
fn assist_me_calls_the_fight_near_the_player_and_else_marks_him() {
    let t = team(2);
    let near_me = Some(Enemy {
        entity: 31,
        index: None,
    });
    let at = Here {
        place: lane(0),
        near_me,
    };
    assert_eq!(
        wheel(at, Slot::AssistMe, &t),
        Choice {
            glyph: Glyph::Assist,
            order: Order::Fight(31)
        }
    );
    assert_eq!(
        wheel(here(lane(0)), Slot::AssistMe, &t),
        mark(Glyph::Assist)
    );
    assert_eq!(t.me_at(), Some((200_000, 500_000)));
}

#[test]
fn on_my_way_holds_every_laner_of_the_points_lane() {
    let t = team(2);
    // Bottom: both laners, 3 (x 300) and 4 (x 400), whatever the point.
    let point = Place::Lane {
        lane: 2,
        at: (390_000, 500_000),
        enemy: None,
    };
    assert_eq!(
        wheel(here(point), Slot::OnMyWay, &t),
        Choice {
            glyph: Glyph::Coming,
            order: Order::Drive(Drive::Hold { lane: 2 }, mask(&[3, 4]))
        }
    );
    // Never the jungler, never the player: his own lane has no other
    // laner on mid.
    assert_eq!(wheel(here(lane(1)), Slot::OnMyWay, &t), mark(Glyph::Coming));
    // Off-lane: the nearest lane (bottom, by the bottom base).
    let off = Place::Ground {
        at: (20_000, 915_000),
        enemy: None,
    };
    assert_eq!(off.lane(), 2);
    assert!(matches!(
        wheel(here(off), Slot::OnMyWay, &t).order,
        Order::Drive(Drive::Hold { lane: 2 }, _)
    ));
}

#[test]
fn enemy_missing_regroups_every_other_laner_and_writes_vision_for_all() {
    let regroup = |me: u8, l: u8| match wheel(here(lane(l)), Slot::EnemyMissing, &team(me)).order {
        Order::Missing { regroup, .. } => regroup,
        other => panic!("{other:?}"),
    };
    // The player top (0): mid's ping reaches bottom, top's mid and
    // bottom, bottom's mid; never the jungler (1) or the player.
    assert_eq!(regroup(0, 1), mask(&[3, 4]));
    assert_eq!(regroup(0, 0), mask(&[2, 3, 4]));
    assert_eq!(regroup(0, 2), mask(&[2]));
    // The player mid (2): a side lane's ping reaches the other side.
    assert_eq!(regroup(2, 0), mask(&[3, 4]));
    assert_eq!(regroup(2, 2), mask(&[0]));
    assert_eq!(
        wheel(here(lane(1)), Slot::EnemyMissing, &team(0)).order,
        Order::Missing {
            enemy: Some(2),
            fog: mask(&[1, 2, 3, 4]),
            regroup: mask(&[3, 4]),
        }
    );
}

#[test]
fn retreat_reaches_the_allies_near_the_point() {
    let t = team(0);
    // Allies at x 100, 200, 300, 400; the point at x 250: all four
    // within 300.
    let point = Place::Ground {
        at: (250_000, 500_000),
        enemy: None,
    };
    assert_eq!(
        wheel(here(point), Slot::Retreat, &t).order,
        Order::Drive(Drive::Retreat, mask(&[1, 2, 3, 4]))
    );
    let far = Place::Ground {
        at: (250_000, 100_000),
        enemy: None,
    };
    assert_eq!(wheel(here(far), Slot::Retreat, &t), mark(Glyph::Leave));
}

#[test]
fn poke_and_all_in_are_team_plans() {
    let t = team(0);
    assert_eq!(
        wheel(here(lane(1)), Slot::Poke, &t).order,
        Order::Plan(PlanCall::Poke, mask(&[1, 2, 3, 4]))
    );
    assert_eq!(wheel(here(lane(1)), Slot::AllIn, &t).glyph, Glyph::AllIn);
}

#[test]
fn take_and_defend_at_a_pit_set_the_finishing_rule() {
    let t = team(0);
    let pit = |s| wheel(here(Place::Pit(SERPEN)), s, &t).order;
    assert_eq!(
        finish(pit(Slot::TakeHere), REACH),
        Some(PlanCall::TakeSerpen)
    );
    assert_eq!(
        finish(pit(Slot::DefendHere), REACH),
        Some(PlanCall::DefendSerpen)
    );
    let monster = click(Clicked::Monster(40, SERPEN), &t).unwrap().order;
    assert_eq!(finish(monster, REACH), Some(PlanCall::TakeSerpen));
    let morgard = wheel(here(Place::Pit(MORGARD)), Slot::TakeHere, &t).order;
    assert_eq!(finish(morgard, REACH), Some(PlanCall::TakeMorgard));
    let defend = wheel(here(Place::Pit(MORGARD)), Slot::DefendHere, &t).order;
    assert_eq!(finish(defend, REACH), Some(PlanCall::DefendMorgard));
    // A lane, the base, a plan: none.
    for s in [Slot::TakeHere, Slot::DefendHere, Slot::Poke] {
        assert_eq!(finish(wheel(here(lane(1)), s, &t).order, REACH), None);
    }
    // Where no team plan is sent (0.6.5).
    let objectives_only = PingReach {
        calls: false,
        objectives: true,
    };
    assert_eq!(finish(pit(Slot::TakeHere), objectives_only), None);
}

#[test]
fn a_click_names_that_unit() {
    let t = team(2);
    let enemy = Enemy {
        entity: 25,
        index: None,
    };
    assert_eq!(
        click(Clicked::Enemy(enemy), &t).map(|c| c.order),
        Some(Order::Fight(25))
    );
    assert_eq!(
        click(Clicked::Monster(40, SERPEN), &t).map(|c| c.glyph),
        Some(Glyph::Take)
    );
    assert_eq!(
        click(Clicked::Tower(9, 0), &t).map(|c| c.order),
        Some(Order::Send(
            Send::Objective(Objective::with_lane(4, 0)),
            mask(&[0])
        ))
    );
    assert_eq!(click(Clicked::Ally(3), &t), None, "reserved");
    assert_eq!(
        click(Clicked::Fog((1, 1), Some(0)), &t).map(|c| c.order),
        Some(Order::Fog(Some(0), mask(&[0, 1, 3, 4])))
    );
    let ground = Place::Ground {
        at: (1, 1),
        enemy: None,
    };
    assert_eq!(click(Clicked::Ground(ground), &t), Some(mark(Glyph::Go)));
}

#[test]
fn nothing_reachable_or_nobody_alive_marks_the_place() {
    let mut t = team(0);
    t.reach = PingReach::default();
    for s in Slot::RING {
        let order = wheel(here(lane(2)), s, &t).order;
        assert_eq!(order, Order::Mark, "{s:?}");
    }
    // Dead teammates do not hear.
    let mut t = team(0);
    t.pos = [None; 5];
    t.pos[0] = Some((0, 0));
    let enemy = Enemy {
        entity: 25,
        index: Some(1),
    };
    assert_eq!(
        click(Clicked::Enemy(enemy), &t).map(|c| c.order),
        Some(Order::Mark)
    );
}
