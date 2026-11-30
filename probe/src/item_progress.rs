//! Item purchase progress (1.7.11-dev7; design
//! `design/hud/item-progress-locked/LOCKED.md`, local): what the HUD's
//! purchase column shows, as a pure function of the catalogue, the
//! inventory, the gold and the orders. `player_hud` turns it into the view,
//! `hud_draw::column` draws it.
//!
//! The orders are the shop's queue with Manual shopping on, else the game's
//! own build list (it buys in that order, like Vanilla order). The target is
//! the order the buyer buys from next; its route is every step from a base
//! item to it, owned steps first. The gold covers the steps in route order.
use crate::shop::{self, Assigned, Item, Live, Order, Step};

/// One step of the target's route, as its piece of the tile's border.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    /// Already in the inventory.
    Owned,
    /// The gold pays for it now.
    Covered,
    /// The gold is on its way to it: the share paid (0..1).
    Filling(f32),
    /// Still to come.
    Waiting,
}

/// The column's second tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Second {
    None,
    /// The part the gold goes to next (dimmed).
    Saving(usize),
    /// What you would hold after shopping now: the furthest covered step.
    Ready(usize),
    /// On the target's last step: the next order (>>).
    Next(usize),
    /// Vanilla order off, while a later order buys first: the first order,
    /// waiting (||).
    Paused(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// The target item (catalogue index).
    pub target: usize,
    pub pieces: Vec<Piece>,
    /// No free slot for the target's route: the gold is not the problem.
    pub blocked: bool,
    pub second: Second,
    /// Vanilla order off: the target is a later order than the first.
    pub bypass: bool,
    /// The gold the filling step still needs.
    pub need: Option<usize>,
    /// The filling step's item: the next thing the gold buys toward.
    pub step: Option<usize>,
    /// The other orders still to buy, in queue order (the turret).
    pub later: Vec<usize>,
}

/// Steps from a base item to `item` (1 for a base item), the shortest
/// recipe chain; None past six steps or for an item no base reaches.
fn depth(cat: &[Item], item: usize, limit: usize) -> Option<usize> {
    let it = cat.get(item)?;
    if it.tier == 0 {
        return Some(1);
    }
    if limit == 0 {
        return None;
    }
    (0..cat.len())
        .filter(|p| cat[*p].next.contains(&item))
        .filter_map(|p| depth(cat, p, limit - 1))
        .min()
        .map(|d| d + 1)
}

/// The game's build list as orders, for automatic shopping.
pub fn build_orders(live: &Live) -> Vec<Order> {
    live.build
        .iter()
        .map(|item| Order {
            item: *item,
            excluded: Vec::new(),
            path: None,
        })
        .collect()
}

/// The column for these orders; None while nothing is left to buy.
pub fn progress(cat: &[Item], live: &Live, orders: &[Order], vanilla: bool) -> Option<Progress> {
    let cap = live.slots();
    let full = cap > 0 && live.owned.len() >= cap;
    let assigned = shop::assign(cat, &live.owned, orders, full);
    let open: Vec<usize> = (0..orders.len())
        .filter(|n| matches!(assigned[*n], Assigned::Open(_)))
        .collect();
    let first = *open.first()?;
    // In order (Vanilla order, the game's own buying) the first order waits
    // even when it is blocked; otherwise the buyer's real next buy.
    let pick = if vanilla {
        first
    } else {
        shop::upcoming_order(cat, live, orders, vanilla).unwrap_or(first)
    };
    let target = orders[pick].item;
    let later = open
        .iter()
        .filter(|n| **n != pick)
        .map(|n| orders[*n].item)
        .collect::<Vec<_>>();
    let bypass = pick != first;
    let Assigned::Open(Some(steps)) = &assigned[pick] else {
        return Some(Progress {
            target,
            pieces: vec![Piece::Waiting; depth(cat, target, 6).unwrap_or(1)],
            blocked: true,
            second: Second::None,
            bypass,
            need: None,
            step: None,
            later,
        });
    };
    // The steps already owned: the chain up to the item the route upgrades.
    let owned = match steps.first() {
        Some(Step::Upgrade { slot, .. }) => {
            live.owned
                .get(*slot)
                .map_or(0, |held| match &orders[pick].path {
                    Some(path) => path.iter().position(|p| p == held).map_or(0, |at| at + 1),
                    None => depth(cat, *held, 6).unwrap_or(1),
                })
        }
        _ => 0,
    };
    let mut pieces = vec![Piece::Owned; owned];
    let (mut gold, mut need, mut step, mut ready) = (live.gold, None, None, None);
    for s in steps {
        let price = cat[s.item()].price;
        pieces.push(if step.is_some() {
            Piece::Waiting
        } else if gold >= price {
            gold -= price;
            ready = Some(s.item());
            Piece::Covered
        } else {
            need = Some(price - gold);
            step = Some(s.item());
            Piece::Filling(if price == 0 {
                1.
            } else {
                gold as f32 / price as f32
            })
        });
    }
    let second = if bypass {
        Second::Paused(orders[first].item)
    } else if pieces.len() == 1 {
        Second::None
    } else if let Some(item) = ready {
        Second::Ready(item)
    } else if step == Some(target) {
        later.first().map_or(Second::None, |n| Second::Next(*n))
    } else {
        step.map_or(Second::None, Second::Saving)
    };
    Some(Progress {
        target,
        pieces,
        blocked: false,
        second,
        bypass,
        need,
        step,
        later,
    })
}

#[cfg(test)]
mod tests {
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
    /// A 5-step chain (0 -> 1 -> 2 -> 3 -> 4, 100 gold each) and a loose
    /// base item 5 (50 gold).
    fn cat() -> Vec<Item> {
        vec![
            item("a", 0, 100, &[1]),
            item("b", 1, 100, &[2]),
            item("c", 2, 100, &[3]),
            item("d", 3, 100, &[4]),
            item("e", 4, 100, &[]),
            item("loose", 0, 50, &[]),
        ]
    }
    fn order(item: usize) -> Order {
        Order {
            item,
            excluded: Vec::new(),
            path: None,
        }
    }
    fn live(owned: &[usize], gold: usize) -> Live {
        Live {
            owned: owned.to_vec(),
            build: Vec::new(),
            gold,
            capacity: 6,
        }
    }
    #[test]
    fn saving_shows_the_route_and_the_part_the_gold_goes_to() {
        let p = progress(&cat(), &live(&[0], 40), &[order(4)], true).unwrap();
        assert_eq!(p.target, 4);
        assert_eq!(
            p.pieces,
            [
                Piece::Owned,
                Piece::Filling(0.4),
                Piece::Waiting,
                Piece::Waiting,
                Piece::Waiting
            ]
        );
        assert_eq!(
            (p.need, p.step, p.second),
            (Some(60), Some(1), Second::Saving(1))
        );
    }
    #[test]
    fn covered_steps_make_the_furthest_one_ready() {
        let p = progress(&cat(), &live(&[0], 230), &[order(4)], true).unwrap();
        assert_eq!(
            p.pieces,
            [
                Piece::Owned,
                Piece::Covered,
                Piece::Covered,
                Piece::Filling(0.3),
                Piece::Waiting
            ]
        );
        assert_eq!((p.second, p.need), (Second::Ready(2), Some(70)));
    }
    #[test]
    fn the_last_step_shows_the_next_order() {
        let p = progress(&cat(), &live(&[3], 75), &[order(4), order(5)], true).unwrap();
        assert_eq!(p.pieces.len(), 5);
        assert_eq!(p.pieces[4], Piece::Filling(0.75));
        assert_eq!(p.second, Second::Next(5));
        assert_eq!(p.later, [5]);
        // With nothing after it, no second tile.
        let p = progress(&cat(), &live(&[3], 75), &[order(4)], true).unwrap();
        assert_eq!(p.second, Second::None);
    }
    #[test]
    fn a_loose_order_is_one_piece_without_a_second_tile() {
        let p = progress(&cat(), &live(&[], 30), &[order(5)], true).unwrap();
        assert_eq!(p.pieces, [Piece::Filling(0.6)]);
        assert_eq!(p.second, Second::None);
    }
    #[test]
    fn vanilla_order_off_targets_the_real_next_buy_and_pauses_the_first() {
        // The first order's step (100) is not affordable, the loose item (50)
        // is: the buyer takes it first.
        let p = progress(&cat(), &live(&[], 60), &[order(4), order(5)], false).unwrap();
        assert_eq!((p.target, p.bypass, p.second), (5, true, Second::Paused(4)));
        // Once the gold covers the first order's step, it is the target again.
        let p = progress(&cat(), &live(&[], 120), &[order(4), order(5)], false).unwrap();
        assert_eq!((p.target, p.bypass), (4, false));
    }
    #[test]
    fn a_full_inventory_blocks_a_new_chain() {
        let mut l = live(&[5, 5], 500);
        l.capacity = 2;
        let p = progress(&cat(), &l, &[order(4)], true).unwrap();
        assert!(p.blocked);
        assert_eq!(p.pieces.len(), 5);
        assert_eq!((p.need, p.second), (None, Second::None));
        // In order, a blocked first order stays the target although a
        // later one could still be bought (it upgrades an owned item).
        let p = progress(&cat(), &l, &[order(4), order(1)], true).unwrap();
        assert!(p.blocked && p.target == 4);
    }
    #[test]
    fn nothing_to_buy_shows_nothing() {
        assert_eq!(progress(&cat(), &live(&[4], 0), &[order(4)], true), None);
        assert_eq!(progress(&cat(), &live(&[], 0), &[], true), None);
    }
    #[test]
    fn the_games_build_list_is_the_queue_in_automatic_shopping() {
        let mut l = live(&[0], 100);
        l.build = vec![4, 5];
        let p = progress(&cat(), &l, &build_orders(&l), true).unwrap();
        assert_eq!((p.target, p.later.as_slice()), (4, &[5][..]));
    }
}
