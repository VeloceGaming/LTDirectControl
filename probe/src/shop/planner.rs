//! Planning what to buy: the paths through an item's recipe, the order of the
//! next purchases, what each costs and what the queue becomes after a
//! purchase.
use super::*;
/// A new order for `target` against the inventory the shop shows.
pub fn new_order(live: &Live, target: usize) -> Order {
    Order {
        item: target,
        path: None,
        excluded: (0..live.owned.len())
            .filter(|i| live.owned[*i] == target)
            .collect(),
    }
}

/// A chosen chain must be a real, acyclic route from a base to its target.
pub(super) fn valid_path(cat: &[Item], path: &[usize], target: usize) -> bool {
    path.last() == Some(&target)
        && path
            .first()
            .is_some_and(|i| cat.get(*i).is_some_and(|p| p.tier == 0))
        && path
            .iter()
            .enumerate()
            .all(|(n, i)| *i < cat.len() && !path[..n].contains(i))
        && path
            .windows(2)
            .all(|edge| cat[edge[0]].next.contains(&edge[1]))
}

/// Plan strictly along the player's chosen chain. Other owned branches cannot
/// substitute for it, even if they are cheaper. A full bag therefore waits.
pub(super) fn plan_on_path(
    cat: &[Item],
    owned: &[usize],
    avail: &dyn Fn(usize) -> bool,
    target: usize,
    path: &[usize],
    full: bool,
) -> Option<Vec<Step>> {
    if !valid_path(cat, path, target) {
        return None;
    }
    let mut best = None;
    for (slot, item) in owned.iter().enumerate().filter(|(i, _)| avail(*i)) {
        if let Some(at) = path[..path.len() - 1].iter().position(|p| p == item) {
            if best.is_none_or(|(_, previous)| at > previous) {
                best = Some((slot, at));
            }
        }
    }
    let (mut slot, start) = match best {
        Some((slot, at)) => (Some(slot), at + 1),
        None if full => return None,
        None => (None, 0),
    };
    Some(
        path[start..]
            .iter()
            .map(|&item| {
                let step = match slot {
                    Some(slot) => Step::Upgrade { slot, item },
                    None => Step::New { item },
                };
                slot = Some(slot.unwrap_or(owned.len()));
                step
            })
            .collect(),
    )
}

/// Cheapest route to `target` starting from owned slots that `avail` allows,
/// or from a new base item; `slots_full` excludes routes needing a new slot.
pub(super) fn plan_from(
    cat: &[Item],
    owned: &[usize],
    avail: &dyn Fn(usize) -> bool,
    target: usize,
    slots_full: bool,
) -> Option<Vec<Step>> {
    if target >= cat.len() {
        return None;
    }
    type Route = (Option<usize>, Vec<usize>);
    fn routes(
        cat: &[Item],
        owned: &[usize],
        avail: &dyn Fn(usize) -> bool,
        key: usize,
        depth: usize,
        root: bool,
    ) -> Vec<Route> {
        if !root {
            if let Some(slot) = (0..owned.len()).find(|i| owned[*i] == key && avail(*i)) {
                return vec![(Some(slot), Vec::new())];
            }
        }
        let mut out = Vec::new();
        if cat[key].tier == 0 {
            out.push((None, vec![key]));
        }
        if depth < 6 {
            for p in (0..cat.len()).filter(|i| cat[*i].next.contains(&key)) {
                for (slot, mut steps) in routes(cat, owned, avail, p, depth + 1, false) {
                    steps.push(key);
                    out.push((slot, steps));
                }
            }
        }
        out
    }
    let cost = |steps: &Vec<usize>| steps.iter().map(|i| cat[*i].price).sum::<usize>();
    let (slot, items) = routes(cat, owned, avail, target, 0, true)
        .into_iter()
        .filter(|(slot, _)| !(slots_full && slot.is_none()))
        .min_by_key(|(slot, steps)| (cost(steps), slot.is_none()))?;
    let mut slot = slot;
    let mut out = Vec::new();
    for item in items {
        out.push(match slot {
            Some(s) => Step::Upgrade { slot: s, item },
            None => Step::New { item },
        });
        // Later steps upgrade the slot the first step filled.
        slot = Some(slot.unwrap_or(owned.len()));
    }
    Some(out)
}

/// Cheapest route from what the champion owns to `target`, as purchase steps.
/// None when the target is owned or unreachable.
#[cfg(test)]
pub fn plan(cat: &[Item], owned: &[usize], target: usize, slots_full: bool) -> Option<Vec<Step>> {
    if owned.contains(&target) {
        return None;
    }
    plan_from(cat, owned, &|_| true, target, slots_full)
}
/// In queue order, each order claims the slot that satisfies it (a copy it
/// did not exclude) or the slot its route upgrades from, so a later order
/// never takes a part an earlier one is building on.
pub fn assign(cat: &[Item], owned: &[usize], orders: &[Order], full: bool) -> Vec<Assigned> {
    let mut claimed = vec![false; owned.len()];
    orders
        .iter()
        .map(|o| {
            if let Some(i) = (0..owned.len())
                .find(|i| !claimed[*i] && owned[*i] == o.item && !o.excluded.contains(i))
            {
                claimed[i] = true;
                return Assigned::Done(i);
            }
            let free = claimed.clone();
            let avail = |i: usize| !free[i] && owned[i] != o.item;
            let steps = match &o.path {
                Some(path) => plan_on_path(cat, owned, &avail, o.item, path, full),
                None => plan_from(cat, owned, &avail, o.item, full),
            };
            if let Some(Step::Upgrade { slot, .. }) = steps.as_ref().and_then(|s| s.first()) {
                if *slot < claimed.len() {
                    claimed[*slot] = true;
                }
            }
            Assigned::Open(steps)
        })
        .collect()
}

/// Orders the inventory satisfies leave the queue. The slot that satisfied
/// one is then excluded from the later orders for the same item: several
/// copies queued together own none of them yet, and the first finished copy
/// must not also finish the second.
pub fn retire(queue: &mut Vec<Order>, assigned: &[Assigned]) {
    let finished: Vec<(usize, usize)> = queue
        .iter()
        .zip(assigned)
        .filter_map(|(o, a)| match a {
            Assigned::Done(slot) => Some((o.item, *slot)),
            Assigned::Open(_) => None,
        })
        .collect();
    let mut done = assigned.iter().map(|a| matches!(a, Assigned::Done(_)));
    queue.retain(|_| !done.next().unwrap_or(false));
    for (item, slot) in finished {
        for order in queue.iter_mut().filter(|o| o.item == item) {
            if !order.excluded.contains(&slot) {
                order.excluded.push(slot);
            }
        }
    }
}

pub(super) fn slots_full(live: &Live) -> bool {
    let cap = live.slots();
    cap > 0 && live.owned.len() >= cap
}

/// The next step the buyer hands out, at the game's price. Normally the first
/// open order whose next step is affordable. With `vanilla` (the game's own
/// rule, "Vanilla order" in the shop) only the first open order buys: later
/// orders wait until it is finished, so slots are not filled with parts of
/// several items.
pub fn next_step(
    cat: &[Item],
    live: &Live,
    orders: &[Order],
    vanilla: bool,
) -> Option<(usize, Step)> {
    let open = open_steps(cat, live, orders);
    let affordable = |(_, step): &&(usize, Step)| live.gold >= cat[step.item()].price;
    if vanilla {
        open.first().filter(affordable).copied()
    } else {
        open.iter().find(affordable).copied()
    }
}
/// Each order still to buy (by queue position) with its next step.
pub(super) fn open_steps(cat: &[Item], live: &Live, orders: &[Order]) -> Vec<(usize, Step)> {
    assign(cat, &live.owned, orders, slots_full(live))
        .into_iter()
        .enumerate()
        .filter_map(|(n, a)| match a {
            Assigned::Open(Some(steps)) => Some((n, *steps.first()?)),
            _ => None,
        })
        .collect()
}
/// The strip's "next purchase": the order item and step the buyer will buy
/// next. Without Vanilla order that is the first affordable step, or, while
/// none is affordable, the cheapest one (the first that gold will reach).
/// With Vanilla order it is always the first open order.
pub fn upcoming(
    cat: &[Item],
    live: &Live,
    orders: &[Order],
    vanilla: bool,
) -> Option<(usize, Step)> {
    upcoming_pick(cat, live, orders, vanilla).map(|(n, step)| (orders[n].item, step))
}
/// The queue position of `upcoming`'s order (the shop band marks it).
pub fn upcoming_order(cat: &[Item], live: &Live, orders: &[Order], vanilla: bool) -> Option<usize> {
    upcoming_pick(cat, live, orders, vanilla).map(|(n, _)| n)
}
pub(super) fn upcoming_pick(
    cat: &[Item],
    live: &Live,
    orders: &[Order],
    vanilla: bool,
) -> Option<(usize, Step)> {
    let open = open_steps(cat, live, orders);
    let price = |step: &Step| cat[step.item()].price;
    if vanilla {
        open.first().copied()
    } else {
        open.iter()
            .find(|(_, step)| live.gold >= price(step))
            .or_else(|| open.iter().min_by_key(|(_, step)| price(step)))
            .copied()
    }
}

/// Tests: each order's band price (0 when satisfied, None when blocked).
#[cfg(test)]
pub fn order_costs(cat: &[Item], live: &Live, orders: &[Order]) -> Vec<Option<usize>> {
    positions(cat, live, orders)
        .into_iter()
        .map(|p| match p {
            Place::Done => Some(0),
            Place::Open { cost, .. } => Some(cost),
            Place::Blocked => None,
        })
        .collect()
}
/// Each order's price as if every order before it were already bought, in
/// queue order (the shop band). Buying itself still follows `next_step`: with
/// Vanilla order off the buyer can take parts of a later order first, so
/// these are the prices of the queue as shown, not a forecast of the buyer.
pub fn positions(cat: &[Item], live: &Live, orders: &[Order]) -> Vec<Place> {
    bought_in_order(cat, live, orders).0
}
/// The inventory once every order is bought in queue order (orders without a
/// free slot are left out): what My builds' Save keeps.
pub fn final_items(cat: &[Item], live: &Live, orders: &[Order]) -> Vec<usize> {
    bought_in_order(cat, live, orders).1
}
/// The queue bought in order: each order's place and the final inventory.
pub(super) fn bought_in_order(
    cat: &[Item],
    live: &Live,
    orders: &[Order],
) -> (Vec<Place>, Vec<usize>) {
    let assigned = assign(cat, &live.owned, orders, slots_full(live));
    let cap = live.slots();
    let mut owned = live.owned.clone();
    // Which order left the item now in each slot (None: owned before).
    let mut source: Vec<Option<usize>> = vec![None; owned.len()];
    let mut out = Vec::with_capacity(orders.len());
    for (n, (order, assigned)) in orders.iter().zip(&assigned).enumerate() {
        if matches!(assigned, Assigned::Done(_)) {
            out.push(Place::Done);
            continue;
        }
        let full = cap > 0 && owned.len() >= cap;
        let steps = {
            let avail = |i: usize| owned[i] != order.item && !order.excluded.contains(&i);
            match &order.path {
                Some(path) => plan_on_path(cat, &owned, &avail, order.item, path, full),
                None => plan_from(cat, &owned, &avail, order.item, full),
            }
        };
        let Some(steps) = steps else {
            out.push(Place::Blocked);
            continue;
        };
        let basis = match steps.first() {
            Some(Step::Upgrade { slot, .. }) => source
                .get(*slot)
                .copied()
                .flatten()
                .map_or(Basis::Owned, Basis::Queued),
            _ => Basis::New,
        };
        let cost = steps.iter().map(|s| cat[s.item()].price).sum();
        for step in steps {
            match step {
                Step::Upgrade { slot, item } if slot < owned.len() => {
                    owned[slot] = item;
                    source[slot] = Some(n);
                }
                Step::Upgrade { item, .. } | Step::New { item } => {
                    owned.push(item);
                    source.push(Some(n));
                }
            }
        }
        out.push(Place::Open { cost, basis });
    }
    (out, owned)
}
pub fn offer(cat: &[Item], live: &Live, orders: &[Order], target: usize) -> Offer {
    offer_with_path(cat, live, orders, target, None)
}

/// Preview the same order the buyer receives, including an optional path.
pub fn offer_with_path(
    cat: &[Item],
    live: &Live,
    orders: &[Order],
    target: usize,
    path: Option<&[usize]>,
) -> Offer {
    if target >= cat.len() {
        return Offer::Blocked;
    }
    // No purchase is blocked: any item can be bought again (user's rule).
    // Only a new chain needs a free slot, which the game itself enforces.
    let mut all = orders.to_vec();
    let mut order = new_order(live, target);
    order.path = path.map(<[usize]>::to_vec);
    all.push(order);
    match assign(cat, &live.owned, &all, slots_full(live)).pop() {
        Some(Assigned::Open(Some(steps))) => Offer::Plan(steps),
        Some(Assigned::Open(None)) => Offer::Blocked,
        _ => Offer::Owned,
    }
}

/// The steps the buyer will hand out next while the champion stays in base,
/// run ahead of time exactly as `publish` chooses them (`next_step`), one step
/// at a time. Returns the projected inventory/gold and the items bought.
pub fn project(cat: &[Item], live: &Live, orders: &[Order], vanilla: bool) -> (Live, Vec<usize>) {
    let mut out = live.clone();
    let mut bought = Vec::new();
    for _ in 0..64 {
        let Some((_, step)) = next_step(cat, &out, orders, vanilla) else {
            break;
        };
        out.gold -= cat[step.item()].price;
        match step {
            Step::Upgrade { slot, item } => out.owned[slot] = item,
            Step::New { item } => out.owned.push(item),
        }
        bought.push(step.item());
    }
    (out, bought)
}
