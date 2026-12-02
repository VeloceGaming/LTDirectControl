//! Recipes and prices: the recipe browser, the path choice for modded items,
//! and the gold an item costs now.
use super::*;
pub(super) fn offer(view: &shop::View, item: usize) -> shop::Offer {
    offer_path(view, item, None)
}
pub(super) fn offer_path(view: &shop::View, item: usize, path: Option<&[usize]>) -> shop::Offer {
    OFFERS.with(|cache| {
        let mut cache = cache.borrow_mut();
        // Holding the catalogue keeps its identity unique across matches.
        let fresh = cache.0.as_ref().is_some_and(|(cat, live, orders)| {
            Arc::ptr_eq(cat, &view.cat) && *live == view.live && *orders == view.orders
        });
        if !fresh {
            cache.0 = Some((view.cat.clone(), view.live.clone(), view.orders.clone()));
            cache.1.clear();
        }
        cache
            .1
            .entry((item, path.map(<[usize]>::to_vec)))
            .or_insert_with(|| match path {
                None => shop::offer(&view.cat, &view.live, &view.orders, item),
                Some(path) => {
                    shop::offer_with_path(&view.cat, &view.live, &view.orders, item, Some(path))
                }
            })
            .clone()
    })
}

/// Cost of this displayed branch, not the cheapest competing branch. A full
/// bag blocks purchase but must not turn its price into a single step price.
pub(super) fn recipe_cost(view: &shop::View, path: &[usize]) -> (usize, bool) {
    let Some(&target) = path.last() else {
        return (0, false);
    };
    match offer_path(view, target, Some(path)) {
        shop::Offer::Plan(steps) => {
            let cost = steps.iter().map(|s| view.cat[s.item()].price).sum();
            (cost, view.live.gold >= cost)
        }
        _ => (path.iter().map(|i| view.cat[*i].price).sum(), false),
    }
}
/// `shop::project` for the real inventory and queue, recomputed on change.
/// Reads "Vanilla order" directly, so toggling it while paused shows at once.
pub(super) fn projected(view: &shop::View) -> (shop::Live, Vec<usize>) {
    let vanilla = crate::settings::option("shop_vanilla_order") == 1.;
    PROJECTION.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(((cat, live, orders, was), result)) = cache.as_ref() {
            if Arc::ptr_eq(cat, &view.cat)
                && *live == view.live
                && *orders == view.orders
                && *was == vanilla
            {
                return result.clone();
            }
        }
        let result = shop::project(&view.cat, &view.live, &view.orders, vanilla);
        *cache = Some((
            (
                view.cat.clone(),
                view.live.clone(),
                view.orders.clone(),
                vanilla,
            ),
            result.clone(),
        ));
        result
    })
}

impl RecipeBrowser {
    pub(super) fn follow(&mut self, focus: usize, target: usize) {
        let from = if self.browsed.contains(&focus) {
            Some(&self.browsed)
        } else {
            self.paths.iter().find(|path| path.contains(&focus))
        };
        let mut path = from
            .map(|p| {
                p.iter()
                    .copied()
                    .take_while(|i| *i != focus)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        path.extend([focus, target]);
        self.browsed = path;
        self.cached = None;
        self.page = 0;
        self.column = 0;
    }

    pub(super) fn prepare(
        &mut self,
        view: &shop::View,
        root: usize,
        chosen: Option<&[usize]>,
    ) -> Vec<usize> {
        let fresh = self
            .cached
            .as_ref()
            .is_some_and(|(cat, item, _)| Arc::ptr_eq(cat, &view.cat) && *item == root);
        if !fresh {
            self.cached = Some((
                view.cat.clone(),
                root,
                crate::shop_recipe::Tree::new(&view.cat, root),
            ));
        }
        let auto = match offer_path(view, root, chosen) {
            shop::Offer::Plan(steps) => {
                let start = match steps.first() {
                    Some(shop::Step::Upgrade { slot, .. }) => view.live.owned.get(*slot).copied(),
                    _ => None,
                };
                start
                    .into_iter()
                    .chain(steps.iter().map(|s| s.item()))
                    .collect::<Vec<_>>()
            }
            _ => Vec::new(),
        };
        let tree = &self.cached.as_ref().unwrap().2;
        self.auto = tree.index_for_suffix(&auto);
        if !fresh {
            let chosen = tree
                .index_for_suffix(chosen.unwrap_or(&self.browsed))
                .or(self.auto)
                .unwrap_or(0);
            self.page = chosen / RECIPE_ROWS;
            self.column = 0;
        }
        self.page = self.page.min(tree.len().saturating_sub(1) / RECIPE_ROWS);
        let start = self.page * RECIPE_ROWS;
        self.paths = (start..start.saturating_add(RECIPE_ROWS).min(tree.len()))
            .filter_map(|i| tree.path(i))
            .collect();
        self.column = self.column.min(self.max_column());
        auto
    }

    pub(super) fn total(&self) -> usize {
        self.cached.as_ref().map_or(0, |(_, _, tree)| tree.len())
    }

    pub(super) fn max_column(&self) -> usize {
        self.paths
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .saturating_sub(1)
            / self.columns()
    }

    pub(super) fn columns(&self) -> usize {
        if self.branched() {
            RECIPE_CHOICE_COLS
        } else {
            RECIPE_COLS
        }
    }

    pub(super) fn branched(&self) -> bool {
        self.total() > 1
    }

    pub(super) fn detailed(&self) -> bool {
        self.branched() || self.max_column() > 0
    }

    pub(super) fn paths_y(&self) -> f32 {
        RECIPE_Y + if self.branched() { RECIPE_MODE_H } else { 0. }
    }

    pub(super) fn buy_y(&self) -> f32 {
        if self.detailed() {
            self.paths_y() + self.paths.len().max(1) as f32 * RECIPE_ROW_H + 10.
        } else {
            BUY_Y
        }
    }

    pub(super) fn item_y(&self, slot: usize) -> f32 {
        self.paths_y()
            + if self.detailed() { 20. } else { 0. }
            + (slot / RECIPE_COLS) as f32 * RECIPE_ROW_H
    }

    pub(super) fn cells(&self) -> Vec<Option<usize>> {
        self.paths
            .iter()
            .flat_map(|path| {
                (0..RECIPE_COLS).map(|i| {
                    if i < self.columns() {
                        path.get(self.column * self.columns() + i).copied()
                    } else {
                        None
                    }
                })
            })
            .collect()
    }
}

impl ShopUi {
    /// Explicit item choice first; focused components can use its prefix.
    pub(super) fn chosen_path(&self, item: usize) -> Option<Vec<usize>> {
        self.choices.get(&item).cloned().or_else(|| {
            let path = self.choices.get(&self.root?)?;
            let at = path.iter().position(|i| *i == item)?;
            Some(path[..=at].to_vec())
        })
    }

    pub(super) fn purchase_offer(&self, view: &shop::View, item: usize) -> shop::Offer {
        match self.chosen_path(item) {
            Some(path) => offer_path(view, item, Some(&path)),
            None => offer(view, item),
        }
    }

    /// Enough gold for the complete remaining purchase and a usable slot.
    pub(super) fn buyable(&self, view: &shop::View, item: usize) -> bool {
        self.remaining(view, item)
            .is_some_and(|t| view.live.gold >= t)
    }

    pub(super) fn recipe_choice(
        &mut self,
        ctx: &mut StableClient<'_>,
        node: &str,
        label: &str,
        visible: bool,
        selected: bool,
        cursor: Option<(f32, f32)>,
    ) {
        self.visible(ctx, node, visible);
        let hover = visible && Self::hovered(ctx, node, cursor);
        let t = self
            .motion
            .tonal(&format!("choice_{node}"), f32::from(hover), 0.1);
        let (base, over, ink, border) = if selected {
            (0xfdee_00ff, 0xcfc0_00ff, "1c1a18ff", "fdee00ff")
        } else {
            (
                crate::ui_theme::tone(0x3a38_37ff),
                crate::ui_theme::tone(0x2927_26ff),
                "eeececff",
                "6f6d6bff",
            )
        };
        let back = hud_motion::color(base, over, t);
        self.props(ctx, node, format!("ignore_event: false; btn: {{ back_color: #{back}; color: #{border}; stroke: 1; }} text: {{ text: {}; size: 16; color: #{ink}; }}", json(label)));
    }

    pub(super) fn recipe_control(
        &mut self,
        ctx: &mut StableClient<'_>,
        node: &str,
        label: &str,
        visible: bool,
        enabled: bool,
        cursor: Option<(f32, f32)>,
    ) {
        self.visible(ctx, node, visible);
        let hover = visible && enabled && Self::hovered(ctx, node, cursor);
        let back = self.tone(node, hover);
        let color = if enabled { INFO } else { "6f6d6bff" };
        self.props(ctx, node, format!("ignore_event: {}; btn: {{ back_color: #{back:08x}; }} text: {{ text: {}; color: #{color}; }}", !enabled, json(label)));
    }

    /// Price label in League's sense: what you still need (red when you
    /// cannot afford it now), or a muted step price when owned.
    pub(super) fn price_label(
        &mut self,
        ctx: &mut StableClient<'_>,
        node: &str,
        view: &shop::View,
        item: usize,
    ) {
        let (text, color) = match self.remaining(view, item) {
            // An owned finished item (one copy each): its price, muted. Owned
            // base parts show what another copy costs.
            None if view.live.owned.contains(&item) => (number(view.cat[item].price), "989694ff"),
            Some(t) => (
                number(t),
                if view.live.gold >= t {
                    "eeececff"
                } else {
                    "ff642eff"
                },
            ),
            None => (number(view.cat[item].price), "6f6d6bff"),
        };
        self.text(ctx, node, &text);
        self.props(ctx, node, format!("color: #{color};"));
    }
}
