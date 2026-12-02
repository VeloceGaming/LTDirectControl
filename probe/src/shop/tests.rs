//! Tests for `shop.rs`.
use super::*;

fn item(key: &str, tier: usize, price: usize, next: &[usize]) -> Item {
    Item {
        key: key.into(),
        tier,
        price,
        category: String::new(),
        icon: String::new(),
        stats: Vec::new(),
        next: next.to_vec(),
        enabled: true,
    }
}
fn tagged(key: &str, icon: &str, price: usize) -> Item {
    Item {
        icon: icon.into(),
        ..item(key, 0, price, &[])
    }
}
fn sorted(cat: &[Item]) -> Vec<&str> {
    let mut items: Vec<usize> = (0..cat.len()).collect();
    sort_tier(cat, &mut items);
    items.iter().map(|i| cat[*i].key.as_str()).collect()
}
#[test]
fn a_tier_follows_the_games_order_by_icon_tag_then_registry_order() {
    // Base items registered out of order, at equal prices.
    let base = [
        tagged("vital_orb", "t1_5", 500),
        tagged("dagger", "t1_1", 500),
        tagged("arcane_crystal", "t1_4", 500),
        tagged("ironsword", "t1_0", 500),
        tagged("mystic_cloak", "t1_3", 500),
        tagged("steel_armor", "t1_2", 500),
    ];
    let order = [
        "ironsword",
        "dagger",
        "steel_armor",
        "mystic_cloak",
        "arcane_crystal",
        "vital_orb",
    ];
    assert_eq!(sorted(&base), order);
    // Another mod's items (own tags, none, or a lookalike) come after
    // the base items in registry order, whatever their price.
    let mut mixed = vec![
        tagged("riot_boots", "boots_of_speed", 300),
        tagged("riot_dirk", "", 1100),
    ];
    mixed.extend(base.iter().cloned());
    mixed.extend([
        tagged("riot_blade", "t1_x", 250),
        tagged("riot_amp", "riot_t1_2", 400),
        tagged("riot_tome", "t_3", 435),
    ]);
    let mut expected = order.to_vec();
    expected.extend([
        "riot_boots",
        "riot_dirk",
        "riot_blade",
        "riot_amp",
        "riot_tome",
    ]);
    assert_eq!(sorted(&mixed), expected);
    // No tagged item: registry order.
    let untagged = [
        tagged("b", "", 900),
        tagged("a", "x", 100),
        tagged("c", "", 500),
    ];
    assert_eq!(sorted(&untagged), ["b", "a", "c"]);
    // Higher tiers carry their own number in front: t2_0 .. t5_5.
    let tier2 = [
        tagged("hardened_heart", "t2_5", 500),
        tagged("wind_dagger", "t2_1", 500),
    ];
    assert_eq!(sorted(&tier2), ["wind_dagger", "hardened_heart"]);
    assert_eq!(icon_number("t12_34"), Some(34));
    assert_eq!(icon_number("t1_"), None);
}
// 0 sword -> 1 longsword -> {2 dirk, 3 axe}; 4 dagger -> 5 wind -> 3 axe;
// 3 axe -> 6 flare; 7 boots (tier 0, no upgrades)
fn riot() -> Arc<Vec<Item>> {
    Arc::new(vec![
        item("ironsword", 0, 250, &[1]),
        item("longsword", 1, 500, &[2, 3]),
        item("dirk", 2, 400, &[]),
        item("axe", 2, 500, &[6]),
        item("dagger", 0, 250, &[5]),
        item("wind", 1, 500, &[3]),
        item("flare", 3, 700, &[]),
        item("boots", 0, 250, &[]),
    ])
}
/// Skip the once-per-match game decision (tested on its own below).
fn plan_done(shop: &Shop) {
    shop.0.lock().unwrap().planned = true;
}
#[test]
fn recover_makes_the_shop_usable_after_a_panic_under_its_lock() {
    let shop = Shop::default();
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _held = shop.0.lock().unwrap();
        panic!("test");
    }));
    assert!(shop.0.lock().is_err());
    shop.recover();
    assert!(shop.0.lock().is_ok());
}
#[test]
fn the_game_decides_once_after_start_before_manual_answers() {
    let shop = Shop::new();
    shop.due((1, 1, 1), 1);
    shop.publish(
        Mode::Prestart {
            controlled: Some(0xa),
            hold: vec![0xa, 0xb],
        },
        Some(riot()),
        live(&[], 500),
        |_| {},
    );
    // Before Start: held, no game decision.
    assert_eq!(shop.new_item_answer(0xa), Answer::Nothing);
    shop.publish(Mode::Manual(0xa), Some(riot()), live(&[], 500), |_| {});
    assert!(!shop.view().unwrap().planned);
    // Upgrade questions never ask the game.
    assert_eq!(shop.upgrade_answer(0xa), Answer::Nothing);
    assert_eq!(shop.new_item_answer(0xa), Answer::AskGameFirst);
    assert_eq!(shop.new_item_answer(0xa), Answer::Nothing);
    // Ready only after a publish that follows the game's decision (it
    // runs in the buyer, after the tick's publish).
    shop.game_decided(Some(0), (Some(4), Some(6)));
    assert!(!shop.view().unwrap().planned);
    let lines = std::sync::Mutex::new(Vec::new());
    shop.publish(Mode::Manual(0xa), Some(riot()), live(&[], 500), |l| {
        lines.lock().unwrap().push(l.to_owned())
    });
    assert!(lines
        .lock()
        .unwrap()
        .iter()
        .any(|l| l.contains("SHOP DRY RUN") && l.contains("Some(4) -> Some(6)")));
    assert!(shop.view().unwrap().planned);
    // A new match asks again.
    shop.due((2, 1, 1), 1);
    shop.publish(Mode::Manual(0xa), Some(riot()), live(&[], 500), |_| {});
    assert_eq!(shop.new_item_answer(0xa), Answer::AskGameFirst);
}
fn order(item: usize) -> Order {
    Order {
        item,
        excluded: Vec::new(),
        path: None,
    }
}
fn live(owned: &[usize], gold: usize) -> Option<Live> {
    Some(Live {
        owned: owned.to_vec(),
        build: vec![6, 7, 2, 2],
        gold,
        capacity: 0,
    })
}

#[test]
fn plan_upgrades_an_owned_part_and_picks_the_cheapest_branch() {
    let cat = riot();
    assert_eq!(
        plan(&cat, &[7, 1], 6, false),
        Some(vec![
            Step::Upgrade { slot: 1, item: 3 },
            Step::Upgrade { slot: 1, item: 6 },
        ])
    );
    let steps = plan(&cat, &[7], 6, false).unwrap();
    assert!(matches!(steps[0], Step::New { item: 0 | 4 }));
    assert!(matches!(
        steps.last(),
        Some(Step::Upgrade { slot: 1, item: 6 })
    ));
    assert_eq!(plan(&cat, &[6], 6, false), None);
    // Full inventory: only routes from an owned item remain.
    assert_eq!(plan(&cat, &[7], 6, true), None);
}

#[test]
fn never_buys_a_non_base_item_as_new() {
    let cat = riot();
    for target in 0..cat.len() {
        if let Some(steps) = plan(&cat, &[], target, false) {
            if let Step::New { item } = steps[0] {
                assert_eq!(cat[item].tier, 0, "{}", cat[target].key);
            }
        }
    }
}

#[test]
fn nothing_is_bought_unless_the_player_queues_it() {
    let shop = Shop::new();
    let lines = std::cell::RefCell::new(Vec::new());
    let w = |l: &str| lines.borrow_mut().push(l.to_owned());
    assert!(shop.due((1, 1, 1), 5));
    assert!(!shop.due((1, 1, 1), 5));
    plan_done(&shop);
    // Manual on, rich, nothing queued: every answer is Nothing.
    shop.publish(Mode::Manual(0xabc), Some(riot()), live(&[1], 5000), w);
    assert_eq!(shop.upgrade_answer(0xabc), Answer::Nothing);
    assert_eq!(shop.new_item_answer(0xabc), Answer::Nothing);
    // Other champions keep their native answers.
    assert_eq!(shop.upgrade_answer(0xdef), Answer::Native);
    // Buying from the shop hands out exactly one step at a time.
    shop.buy(order(6));
    shop.publish(Mode::Manual(0xabc), Some(riot()), live(&[1], 600), w);
    assert_eq!(shop.new_item_answer(0xabc), Answer::Nothing);
    assert_eq!(
        shop.upgrade_answer(0xabc),
        Answer::Upgrade { slot: 0, item: 3 }
    );
    assert_eq!(shop.upgrade_answer(0xabc), Answer::Nothing);
    // Not enough gold for the next step: nothing, and the item stays queued.
    shop.publish(Mode::Manual(0xabc), Some(riot()), live(&[3], 100), w);
    assert_eq!(shop.upgrade_answer(0xabc), Answer::Nothing);
    assert_eq!(shop.view().unwrap().queue, vec![6]);
    assert!(shop.view().unwrap().in_base);
    // Data unavailable while manual: fail closed, not native.
    shop.publish(Mode::Manual(0xabc), None, None, w);
    assert_eq!(shop.upgrade_answer(0xabc), Answer::Nothing);
    // Manual off or AI control: native answers again.
    shop.publish(Mode::Native("off"), Some(riot()), live(&[3], 900), w);
    assert_eq!(shop.upgrade_answer(0xabc), Answer::Native);
    assert!(!lines
        .borrow()
        .iter()
        .any(|l| l.starts_with("SHOP UNEXPECTED")));
}

#[test]
fn before_start_this_matchs_champions_wait_and_others_are_untouched() {
    let shop = Shop::new();
    shop.due((1, 1, 1), 1);
    plan_done(&shop);
    // Lane not final yet: no controlled champion, all ten held.
    shop.publish(
        Mode::Prestart {
            controlled: None,
            hold: vec![0xa, 0xb],
        },
        Some(riot()),
        None,
        |_| {},
    );
    assert_eq!(shop.new_item_answer(0xa), Answer::Nothing);
    assert_eq!(shop.upgrade_answer(0xb), Answer::Nothing);
    // A champion of another simulation keeps its native answer.
    assert_eq!(shop.new_item_answer(0xc), Answer::Native);
    // Started: only the controlled champion stays manual.
    shop.publish(Mode::Manual(0xa), Some(riot()), live(&[], 500), |_| {});
    assert_eq!(shop.new_item_answer(0xa), Answer::Nothing);
    assert_eq!(shop.new_item_answer(0xb), Answer::Native);
}

#[test]
fn projection_matches_the_steps_the_hooks_hand_out() {
    let cat = riot();
    let queue = vec![2, 6]; // dirk, then flare
    let start = Live {
        owned: vec![1],
        build: vec![6, 7, 2, 2],
        gold: 1500,
        capacity: 0,
    };
    let orders: Vec<Order> = queue.iter().map(|t| order(*t)).collect();
    let (projected, bought) = project(&cat, &start, &orders, false);
    // Dirk first (400) from the longsword; then flare needs a new chain
    // (equal-cost routes: the iron sword one is planned first):
    // ironsword 250 -> longsword 500; axe 500 is unaffordable at 350 left.
    assert_eq!(bought, vec![2, 0, 1]);
    assert_eq!(projected.gold, 1500 - 400 - 250 - 500);
    assert_eq!(projected.owned, vec![2, 1]);
    // Step by step through the real hooks gives the same purchases.
    let shop = Shop::new();
    shop.due((1, 1, 1), 1);
    plan_done(&shop);
    for t in &queue {
        shop.buy(order(*t));
    }
    let mut live_now = start.clone();
    for expected in &bought {
        shop.publish(
            Mode::Manual(0xabc),
            Some(riot()),
            Some(live_now.clone()),
            |_| {},
        );
        let answer = match shop.upgrade_answer(0xabc) {
            Answer::Nothing => shop.new_item_answer(0xabc),
            a => a,
        };
        match answer {
            Answer::Upgrade { slot, item } => {
                live_now.owned[slot] = item;
                live_now.gold -= cat[item].price;
                assert_eq!(item, *expected);
            }
            Answer::New { item } => {
                live_now.owned.push(item);
                live_now.gold -= cat[item].price;
                assert_eq!(item, *expected);
            }
            other => panic!("expected a step, got {other:?}"),
        }
    }
    assert_eq!(live_now, projected);
    // Dirk is owned now and left the queue; boots join after the flare.
    assert_eq!(shop.enqueue_back(&[2, 7, 6], |_| None), 1);
    assert_eq!(shop.view().unwrap().queue, vec![6, 7]);
    // A build listing an item twice queues the missing copy: one dirk
    // is owned, one flare is queued.
    assert_eq!(shop.enqueue_back(&[2, 2, 6, 6, 7], |_| None), 2);
    assert_eq!(shop.view().unwrap().queue, vec![6, 7, 2, 6]);
    assert_eq!(shop.enqueue_back(&[2, 2, 6, 6, 7], |_| None), 0);
}

#[test]
fn lock_free_rejection_matches_the_locked_answers() {
    let shop = Shop::new();
    shop.due((1, 1, 1), 1);
    plan_done(&shop);
    // Manual shopping off: everyone is native.
    shop.publish(Mode::Native("off"), Some(riot()), live(&[], 900), |_| {});
    assert_eq!(shop.new_item_answer(0xabc), Answer::Native);
    // Manual: others stay native, the controlled player gets its step.
    shop.buy(order(2));
    shop.publish(Mode::Manual(0xabc), Some(riot()), live(&[], 900), |_| {});
    assert_eq!(shop.new_item_answer(0xdef), Answer::Native);
    assert_eq!(shop.upgrade_answer(0), Answer::Native);
    assert_eq!(shop.new_item_answer(0xabc), Answer::New { item: 0 });
    // Pre-start: every held player buys nothing, even other ones.
    shop.publish(
        Mode::Prestart {
            controlled: None,
            hold: vec![0xdef],
        },
        Some(riot()),
        live(&[], 900),
        |_| {},
    );
    assert_eq!(shop.new_item_answer(0xdef), Answer::Nothing);
    assert_eq!(shop.new_item_answer(0x123), Answer::Native);
    // A new match clears the mirrored player and hold.
    shop.due((2, 1, 1), 1);
    plan_done(&shop);
    assert_eq!(shop.new_item_answer(0xdef), Answer::Native);
}

#[test]
fn an_unqueued_purchase_is_reported() {
    let shop = Shop::new();
    let lines = std::cell::RefCell::new(Vec::new());
    let w = |l: &str| lines.borrow_mut().push(l.to_owned());
    shop.due((1, 1, 1), 1);
    plan_done(&shop);
    shop.publish(Mode::Manual(0xabc), Some(riot()), live(&[1], 900), w);
    shop.publish(Mode::Manual(0xabc), Some(riot()), live(&[3], 400), w);
    assert!(lines
        .borrow()
        .iter()
        .any(|l| l.starts_with("SHOP UNEXPECTED")));
}

#[test]
fn vanilla_order_waits_for_the_first_order_instead_of_buying_parts_of_later_ones() {
    let cat = riot();
    let me = live(&[1], 450).unwrap(); // longsword; flare's next step (axe) costs 500
    let orders = [order(6), order(7)]; // flare, then boots (250)
                                       // Default rule: the affordable boots are bought now.
    assert_eq!(
        next_step(&cat, &me, &orders, false),
        Some((1, Step::New { item: 7 }))
    );
    // Vanilla order: wait for the axe; nothing for the boots yet.
    assert_eq!(next_step(&cat, &me, &orders, true), None);
    let richer = Live {
        gold: 500,
        ..me.clone()
    };
    assert_eq!(
        next_step(&cat, &richer, &orders, true),
        Some((0, Step::Upgrade { slot: 0, item: 3 }))
    );
    // The projection follows the same rule.
    assert!(project(&cat, &me, &orders, true).1.is_empty());
    assert_eq!(project(&cat, &me, &orders, false).1, vec![7]);
    // The strip shows what will really be bought next.
    assert_eq!(
        upcoming(&cat, &me, &orders, true),
        Some((6, Step::Upgrade { slot: 0, item: 3 }))
    );
    assert_eq!(
        upcoming(&cat, &me, &orders, false),
        Some((7, Step::New { item: 7 }))
    );
    // Nothing affordable: the cheapest next step is the one gold reaches first.
    let broke = Live {
        gold: 100,
        ..me.clone()
    };
    assert_eq!(
        upcoming(&cat, &broke, &orders, false),
        Some((7, Step::New { item: 7 }))
    );
    assert_eq!(
        upcoming(&cat, &broke, &orders, true),
        Some((6, Step::Upgrade { slot: 0, item: 3 }))
    );
}

#[test]
fn a_later_affordable_item_is_not_blocked_and_keeps_off_earlier_parts() {
    let shop = Shop::new();
    shop.due((1, 1, 1), 1);
    plan_done(&shop);
    shop.buy(order(6)); // flare: builds on the owned longsword (next step 500)
    shop.buy(order(7)); // boots
    shop.take_orders(&[1]); // removes just the boots order
    shop.buy(order(2)); // dirk
    shop.publish(Mode::Manual(0xabc), Some(riot()), live(&[1], 450), |_| {});
    // Flare's next step is unaffordable, so it does not block the dirk;
    // but the longsword is flare's part, so the dirk starts a new chain.
    assert_eq!(shop.upgrade_answer(0xabc), Answer::Nothing);
    assert_eq!(shop.new_item_answer(0xabc), Answer::New { item: 0 });
    assert_eq!(shop.view().unwrap().queue, vec![6, 2]);
}

#[test]
fn band_prices_follow_queue_order_as_if_earlier_orders_were_bought() {
    let cat = riot();
    let me = live(&[1], 450).unwrap();
    let open = |cost, basis| Place::Open { cost, basis };
    // Flare first takes the owned longsword; the dirk then starts over.
    assert_eq!(
        positions(&cat, &me, &[order(6), order(2)]),
        vec![open(1200, Basis::Owned), open(1150, Basis::New)]
    );
    // Moved: the dirk takes the longsword and flare starts over.
    assert_eq!(
        positions(&cat, &me, &[order(2), order(6)]),
        vec![open(400, Basis::Owned), open(1950, Basis::New)]
    );
    // A later order builds on what an earlier one leaves.
    let empty = live(&[], 0).unwrap();
    assert_eq!(
        positions(&cat, &empty, &[order(1), order(2)]),
        vec![open(750, Basis::New), open(400, Basis::Queued(0))]
    );
    // Satisfied orders are being bought; no slot left is blocked.
    let full = Live {
        capacity: 1,
        ..live(&[7], 0).unwrap()
    };
    assert_eq!(positions(&cat, &full, &[order(2)]), vec![Place::Blocked]);
    assert_eq!(
        positions(&cat, &live(&[2], 0).unwrap(), &[order(2)]),
        vec![Place::Done]
    );
    // The band marks the order the HUD shows next.
    let orders = [order(6), order(2)];
    assert_eq!(upcoming_order(&cat, &me, &orders, true), Some(0));
    assert_eq!(upcoming_order(&cat, &me, &orders, false), Some(1));
}

#[test]
fn the_band_moves_takes_and_restores_orders() {
    let shop = Shop::new();
    for item in [6, 7, 2] {
        shop.buy(order(item));
    }
    let items = |shop: &Shop| {
        shop.0
            .lock()
            .unwrap()
            .queue
            .iter()
            .map(|o| o.item)
            .collect::<Vec<_>>()
    };
    assert!(shop.move_order(2, 0, 2));
    assert!(!shop.move_order(0, 1, 6));
    assert_eq!(items(&shop), [2, 6, 7]);
    assert!(!shop.move_order(0, 3, 2));
    let taken = shop.take_orders(&[2, 0, 9]);
    assert_eq!(
        taken.iter().map(|(p, o)| (*p, o.item)).collect::<Vec<_>>(),
        [(0, 2), (2, 7)]
    );
    assert_eq!(items(&shop), [6]);
    shop.restore(taken);
    assert_eq!(items(&shop), [2, 6, 7]);
    // Undo after the queue shrank: positions are clamped.
    let taken = shop.take_orders(&[2]);
    shop.take_orders(&[0, 1]);
    shop.restore(taken);
    assert_eq!(items(&shop), [7]);
    // Load: the queue is replaced, owned copies are skipped; Undo puts
    // the old queue back.
    shop.0.lock().unwrap().live = live(&[7], 0).unwrap();
    let before = shop.replace_queue(&[7, 6, 2], |_| None).unwrap();
    assert_eq!(before.iter().map(|o| o.item).collect::<Vec<_>>(), [7]);
    assert_eq!(items(&shop), [6, 2]);
    shop.set_queue(before);
    assert_eq!(items(&shop), [7]);
}

#[test]
fn save_keeps_the_inventory_the_queue_ends_with() {
    let cat = riot();
    // The owned longsword becomes flare; boots take a new slot.
    let me = live(&[1, 4], 0).unwrap();
    assert_eq!(final_items(&cat, &me, &[order(6), order(7)]), [6, 4, 7]);
    // No free slot: the blocked order is left out.
    let full = Live { capacity: 2, ..me };
    assert_eq!(final_items(&cat, &full, &[order(7), order(6)]), [6, 4]);
    assert_eq!(
        final_items(&cat, &live(&[], 0).unwrap(), &[]),
        Vec::<usize>::new()
    );
}

#[test]
fn duplicates_need_another_copy_and_nothing_is_blocked() {
    let mut cat = (*riot()).clone();
    cat[6].tier = 3; // flare: a finished (level 4) item
    let me = Live {
        owned: vec![0],
        build: vec![6, 7, 2, 2],
        gold: 1000,
        capacity: 0,
    };
    // A second iron sword is a new purchase, not "already owned".
    assert_eq!(
        offer(&cat, &me, &[], 0),
        Offer::Plan(vec![Step::New { item: 0 }])
    );
    let orders = vec![new_order(&me, 0)];
    assert_eq!(orders[0].excluded, vec![0]);
    let (after, bought) = project(&cat, &me, &orders, false);
    assert_eq!((after.owned.clone(), bought), (vec![0, 0], vec![0]));
    // The queue is satisfied by the new copy, not the old one.
    assert!(matches!(
        assign(&cat, &after.owned, &orders, false)[0],
        Assigned::Done(1)
    ));
    // Two pending orders of the same part: two new copies.
    let two = vec![new_order(&me, 0), new_order(&me, 0)];
    assert_eq!(project(&cat, &me, &two, false).0.owned, vec![0, 0, 0]);
    // No purchase is blocked: a finished item can be bought again too.
    let with_flare = Live {
        owned: vec![6],
        ..me.clone()
    };
    assert!(matches!(offer(&cat, &with_flare, &[], 6), Offer::Plan(_)));
    assert!(matches!(
        offer(&cat, &me, &[new_order(&me, 6)], 6),
        Offer::Plan(_)
    ));
}

fn branch_catalogue() -> Arc<Vec<Item>> {
    Arc::new(vec![
        item("sword", 0, 250, &[1]),
        item("pickaxe", 1, 500, &[2, 3]),
        item("scepter", 2, 800, &[4]),
        item("axe", 2, 500, &[4]),
        item("blade", 3, 750, &[]),
    ])
}

fn pinned_order(live: &Live, path: &[usize]) -> Order {
    let mut order = new_order(live, *path.last().unwrap());
    order.path = Some(path.to_vec());
    order
}

#[test]
fn chosen_expensive_path_drives_preview_projection_hud_and_buyer() {
    let cat = branch_catalogue();
    let mut me = Live {
        owned: vec![1],
        gold: 1550,
        capacity: 4,
        ..Live::default()
    };
    let path = [0, 1, 2, 4];
    let order = pinned_order(&me, &path);
    assert_eq!(
        offer_with_path(&cat, &me, &[], 4, Some(&path)),
        Offer::Plan(vec![
            Step::Upgrade { slot: 0, item: 2 },
            Step::Upgrade { slot: 0, item: 4 },
        ])
    );
    assert_eq!(
        positions(&cat, &me, std::slice::from_ref(&order)),
        vec![Place::Open {
            cost: 1550,
            basis: Basis::Owned
        }]
    );
    assert_eq!(
        upcoming(&cat, &me, std::slice::from_ref(&order), true),
        Some((4, Step::Upgrade { slot: 0, item: 2 }))
    );
    let (after, bought) = project(&cat, &me, std::slice::from_ref(&order), true);
    assert_eq!(after.owned, vec![4]);
    assert_eq!(after.gold, 0);
    assert_eq!(bought, vec![2, 4]);
    // The actual decision hooks consume the identical order as projection.
    let shop = Shop::new();
    shop.due((1, 1, 1), 1);
    plan_done(&shop);
    shop.buy(order);
    for (owned, gold, expected) in [
        (1, 1550, Answer::Upgrade { slot: 0, item: 2 }),
        (2, 750, Answer::Upgrade { slot: 0, item: 4 }),
        (4, 0, Answer::Nothing),
    ] {
        me.owned = vec![owned];
        me.gold = gold;
        shop.publish(
            Mode::Manual(0xabc),
            Some(cat.clone()),
            Some(me.clone()),
            |_| {},
        );
        assert_eq!(shop.upgrade_answer(0xabc), expected);
    }
    assert!(shop.view().unwrap().queue.is_empty());
}

#[test]
fn selected_branch_never_substitutes_an_owned_alternative_when_full() {
    let cat = branch_catalogue();
    let full = Live {
        owned: vec![3],
        gold: 5000,
        capacity: 1,
        ..Live::default()
    };
    let path = [0, 1, 2, 4];
    assert_eq!(
        offer(&cat, &full, &[], 4),
        Offer::Plan(vec![Step::Upgrade { slot: 0, item: 4 }])
    );
    assert_eq!(
        offer_with_path(&cat, &full, &[], 4, Some(&path)),
        Offer::Blocked
    );
    let order = pinned_order(&full, &path);
    assert_eq!(
        next_step(&cat, &full, std::slice::from_ref(&order), false),
        None
    );
    assert_eq!(
        project(&cat, &full, std::slice::from_ref(&order), false),
        (full.clone(), vec![])
    );
    let room = Live {
        capacity: 2,
        ..full
    };
    assert_eq!(
        next_step(&cat, &room, &[order], false),
        Some((0, Step::New { item: 0 }))
    );
}

#[test]
fn chosen_duplicate_orders_claim_components_once_and_keep_independent_paths() {
    let cat = branch_catalogue();
    let me = Live {
        owned: vec![1],
        gold: 5000,
        capacity: 4,
        ..Live::default()
    };
    let orders = [
        pinned_order(&me, &[0, 1, 2, 4]),
        pinned_order(&me, &[0, 1, 3, 4]),
    ];
    assert_eq!(
        order_costs(&cat, &me, &orders),
        vec![Some(1550), Some(2000)]
    );
    for vanilla in [false, true] {
        let (after, bought) = project(&cat, &me, &orders, vanilla);
        assert_eq!(after.owned, vec![4, 4]);
        assert_eq!(after.gold, 1450);
        assert_eq!(bought, vec![2, 4, 0, 1, 3, 4]);
        assert_eq!(
            assign(&cat, &after.owned, &orders, false),
            vec![Assigned::Done(0), Assigned::Done(1)]
        );
    }
}

#[test]
fn invalid_chosen_paths_fail_closed_without_reverting_to_automatic() {
    let cat = branch_catalogue();
    let me = Live {
        gold: 5000,
        capacity: 4,
        ..Live::default()
    };
    for bad in [
        vec![],
        vec![4],
        vec![0, 4],
        vec![999, 4],
        vec![0, 1, 2, 1, 4],
        vec![0, 1, 2],
    ] {
        assert_eq!(
            offer_with_path(&cat, &me, &[], 4, Some(&bad)),
            Offer::Blocked,
            "{bad:?}"
        );
    }
    let mut owned = me.clone();
    owned.owned = vec![1, 2];
    assert_eq!(
        offer_with_path(&cat, &owned, &[], 4, Some(&[0, 1, 2, 4])),
        Offer::Plan(vec![Step::Upgrade { slot: 1, item: 4 }])
    );
}

#[test]
fn items_the_game_reports_as_not_enabled_keep_their_index_but_lose_their_recipes() {
    let keys: Vec<String> = ["part", "off_part", "final", "off_final"]
        .map(String::from)
        .to_vec();
    let spec = |tier: u64, enabled: bool, next: &[&str]| serde_json::json!({"tier": tier, "price": 100, "enabled": enabled, "next_tier": next});
    let meta: crate::native_items::Catalogue = [
        ("part", spec(0, true, &["final", "off_final"])),
        ("off_part", spec(0, false, &["final"])),
        ("final", spec(1, true, &[])),
        ("off_final", spec(1, false, &[])),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let cat = catalogue(&keys, &meta).unwrap();
    // Indices are the registry's: the game's build lists use them.
    assert_eq!(cat.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(), keys);
    assert_eq!(
        cat.iter().map(|i| i.enabled).collect::<Vec<_>>(),
        [true, false, true, false]
    );
    // No recipe leads into or out of an item that is off.
    assert_eq!(cat[0].next, vec![2]);
    assert!(cat[1].next.is_empty());
}
#[test]
fn copies_queued_together_are_each_bought() {
    // Four copies queued while owning none (the 1.1.11 report): the first
    // finished copy retired one order per purchase until none was left.
    let order = |item| Order {
        item,
        excluded: Vec::new(),
        path: None,
    };
    let mut queue = vec![order(7), order(7), order(7), order(3)];
    let pass = |queue: &mut Vec<Order>, owned: &[usize]| {
        let assigned: Vec<Assigned> = {
            let mut claimed = vec![false; owned.len()];
            queue
                .iter()
                .map(|o| {
                    match (0..owned.len())
                        .find(|i| !claimed[*i] && owned[*i] == o.item && !o.excluded.contains(i))
                    {
                        Some(i) => {
                            claimed[i] = true;
                            Assigned::Done(i)
                        }
                        None => Assigned::Open(None),
                    }
                })
                .collect()
        };
        retire(queue, &assigned);
        queue.len()
    };
    // The first copy is finished in slot 0.
    assert_eq!(pass(&mut queue, &[7]), 3);
    // A component of the second copy arrives, then is upgraded: the
    // finished copy in slot 0 satisfies nothing more.
    assert_eq!(pass(&mut queue, &[7, 1]), 3);
    assert_eq!(pass(&mut queue, &[7, 2]), 3);
    // The second copy finishes in slot 1, later the third in slot 2.
    assert_eq!(pass(&mut queue, &[7, 7]), 2);
    assert_eq!(pass(&mut queue, &[7, 7, 1]), 2);
    assert_eq!(pass(&mut queue, &[7, 7, 7]), 1);
    assert_eq!(queue[0].item, 3);
}
#[test]
fn whole_build_queue_copies_preferences_and_automatic_orders_stay_unpinned() {
    let cat = branch_catalogue();
    let me = Live {
        gold: 5000,
        capacity: 4,
        ..Live::default()
    };
    assert_eq!(new_order(&me, 4).path, None);
    let shop = Shop::new();
    shop.due((1, 1, 1), 1);
    plan_done(&shop);
    shop.publish(Mode::Manual(0xabc), Some(cat), Some(me), |_| {});
    assert_eq!(shop.enqueue_back(&[4], |_| Some(vec![0, 1, 2, 4])), 1);
    let view = shop.view().unwrap();
    assert_eq!(view.orders[0].path, Some(vec![0, 1, 2, 4]));
    assert_eq!(
        order_costs(&view.cat, &view.live, &view.orders),
        vec![Some(2300)]
    );
}
