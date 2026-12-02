//! The shop's build plan band (1.7.5-dev2), in the window's bottom row right
//! of the filter column: owned slots, a counts line, then every queued order
//! as a numbered tile in buying order. Drag a tile to move it; drag it out of
//! the band, right-click it or click its × to remove it (with Undo); Clear
//! empties the queue. Prices are by position (`shop::positions`), and yellow
//! corners mark the order the HUD strip shows next (`shop::upcoming_order`).
//! Since 1.7.5-dev3 an item dragged from a My builds card is queued where it
//! is dropped, and Save (under Clear) keeps the plan as a build; since
//! 1.7.5-dev4 also one dragged from the item grid or Recommended, a tile's
//! tooltip tells its place in the queue, and the gold shows on the reach line.
use super::*;

// Build plan band (window coordinates): right of the filter column, from
// the old Items / Queued row's top to the window's bottom.
const BAND_X: i32 = RAIL_W + 1;
pub(super) const BAND_Y: i32 = WINDOW.3 as i32 - 91;
const BAND_W: i32 = WINDOW.2 as i32 - BAND_X;
/// Queue tiles: size, spacing, and how many fit before the Clear button.
const QTILE: i32 = 52;
const QSTEP: i32 = 70;
pub(super) const QTILES: usize = 8;
/// Left edge of the first queue tile with six slots (the lane starts after
/// the champion's own slot count; see `ShopUi::lane`).
const LANE_X: i32 = BAND_X + 18 + SLOTS as i32 * 52 + 44;
/// Owned slot `i`'s left edge (`SLOTS` gives the chevron's place).
const fn slot_x(i: usize) -> i32 {
    BAND_X + 18 + i as i32 * 52
}
/// A queue tile's left edge, `k` places into the lane starting at `lane`.
const fn qtile_x(lane: i32, k: usize) -> i32 {
    lane + k as i32 * QSTEP
}

type BandNumbers = Option<(
    (Arc<Vec<shop::Item>>, shop::Live, Vec<shop::Order>, bool),
    (Vec<shop::Place>, Option<usize>),
)>;
thread_local! {
    static BAND: std::cell::RefCell<BandNumbers> = const { std::cell::RefCell::new(None) };
}
/// The band's prices (`shop::positions`) and the order the HUD shows next
/// (`shop::upcoming_order`), recomputed only when their inputs change.
fn band_numbers(view: &shop::View, vanilla: bool) -> (Vec<shop::Place>, Option<usize>) {
    BAND.with(|cache| {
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
        let result = (
            shop::positions(&view.cat, &view.live, &view.orders),
            shop::upcoming_order(&view.cat, &view.live, &view.orders, vanilla),
        );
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

/// A band tile, or an item on a My builds card, held with the left button;
/// it moves once the cursor has.
#[derive(Clone, Copy, Debug)]
pub(super) struct Drag {
    /// The tile's queue position; None for an item from a list (a card, the
    /// grid, Recommended): dropped in the band it is queued there, elsewhere
    /// nothing happens.
    pub(super) from: Option<usize>,
    pub(super) item: usize,
    pub(super) start: (f32, f32),
    pub(super) moving: bool,
    /// The queue's length when it started: a purchase in between cancels it.
    pub(super) len: usize,
    /// Last scroll step while held at the lane's edge.
    pub(super) scrolled: Option<Instant>,
}
pub(super) struct Undo {
    pub(super) key: Option<crate::native_timing::MatchKey>,
    pub(super) what: Undone,
    pub(super) at: Instant,
}
/// What Undo puts back.
pub(super) enum Undone {
    /// Orders a removal took, with their queue positions.
    Orders(Vec<(usize, shop::Order)>),
    /// The queue a Load replaced.
    Queue(Vec<shop::Order>),
    /// A champion's saved builds before a delete.
    Builds(String, Vec<crate::shop_builds::Build>),
}
/// How long the message offers Undo.
pub(super) const UNDO_FOR: Duration = Duration::from_secs(4);

/// The band's nodes, inside the shop window's template.
pub(super) fn template() -> String {
    let mut s = String::new();
    // Build plan band (1.7.5-dev2): right of the filter column, where the
    // Items / Queued row was. Owned slots, a counts line, then every queued
    // order as a tile in buying order (drag to move, drag out, right-click
    // or × to remove), and Clear.
    // Cut at the window's bottom-right corner.
    let strip = crate::ui_theme::shade(6, 0xff);
    s.push_str(&rect(
        "bottom",
        (BAND_X, BAND_Y, BAND_W - 4, 91),
        &strip,
        1521,
    ));
    s.push_str(&rect(
        "bottom_b",
        (BAND_X, BAND_Y, BAND_W, 87),
        &strip,
        1521,
    ));
    s.push_str(&rect(
        "bottom_rule",
        (BAND_X, BAND_Y - 1, BAND_W, 1),
        "~4b4a49ff",
        1522,
    ));
    for i in 0..SLOTS {
        let mut c = rect("fill", (1, 1, 44, 44), "161513ff", 1524);
        c.push_str(&art("icon", (4, 4, 38), 1525));
        // Projected purchase not yet made by the game (e.g. while paused).
        c.push_str(&glyph(
            "pending",
            "ef_clock",
            (30, 30, 14),
            "fdee00ff",
            1526,
        ));
        s.push_str(&format!("#slot{i}:color {{ x: {}px; y: {}px; width: 46px; height: 46px; color: #~4b4a49ff; ignore_event: false; visible: false; z: 1523;\n{c}}}\n", slot_x(i), BAND_Y + 10));
    }
    // Counts: owned slots, queued orders, gold the whole queue needs.
    let counts_y = BAND_Y + 65;
    for (n, (node, icon, x, color)) in [
        ("items_count", "ef_bag", 0, "eeececff"),
        ("queue_count", "ef_list", 72, "eeececff"),
        ("queue_total", "ef_coin", 136, "fdee00ff"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = slot_x(0) + x;
        s.push_str(&glyph(
            &format!("count_icon{n}"),
            icon,
            (x, counts_y + 2, 15),
            if n == 2 { "fdee00ff" } else { "989694ff" },
            1523,
        ));
        s.push_str(&label(
            node,
            (x + 20, counts_y, 100, 20),
            14,
            "",
            false,
            color,
            "Left",
            1523,
        ));
    }
    s.push_str(&glyph(
        "band_chevron",
        "ef_chevron_right",
        (slot_x(SLOTS) - 2, BAND_Y + 23, 20),
        "6f6d6bff",
        1523,
    ));
    // The line joining the tiles, under them.
    s.push_str(&rect(
        "queue_line",
        (0, BAND_Y + 10 + QTILE / 2 - 1, 0, 2),
        "~3e3c3aff",
        1523,
    ));
    for i in 0..QTILES {
        let mut c = rect("frame", (0, 0, QTILE, QTILE), "~4b4a49ff", 1524);
        c.push_str(&rect(
            "fill",
            (1, 1, QTILE - 2, QTILE - 2),
            "161513ff",
            1524,
        ));
        c.push_str(&art("icon", (4, 4, QTILE - 8), 1525));
        c.push_str(&rect("badge", (0, 0, 18, 18), "1c1a18ff", 1526));
        c.push_str(&label(
            "badge_text",
            (0, 0, 18, 18),
            11,
            "",
            true,
            "989694ff",
            "Center",
            1527,
        ));
        // What it starts from: ↑ an owned item, ↑ n the item order n leaves.
        c.push_str(&rect(
            "basis",
            (QTILE - 30, QTILE - 16, 30, 16),
            "1c1a18ff",
            1526,
        ));
        c.push_str(&glyph(
            "basis_icon",
            "ef_chevron_up",
            (QTILE - 29, QTILE - 15, 14),
            "989694ff",
            1527,
        ));
        c.push_str(&label(
            "basis_text",
            (QTILE - 15, QTILE - 16, 14, 16),
            11,
            "",
            true,
            "989694ff",
            "Left",
            1527,
        ));
        c.push_str(&glyph(
            "blocked",
            "ef_unavailable",
            ((QTILE - 20) / 2, (QTILE - 20) / 2, 20),
            "ff642eff",
            1527,
        ));
        c.push_str(&glyph(
            "pending",
            "ef_clock",
            (QTILE - 18, 2, 16),
            "fdee00ff",
            1527,
        ));
        s.push_str(&button(
            &format!("qtile{i}"),
            (0, BAND_Y + 10, QTILE, QTILE),
            "",
            12,
            1524,
            &c,
        ));
        s.push_str(&label(
            &format!("qprice{i}"),
            (0, BAND_Y + 64, QSTEP, 20),
            14,
            "",
            false,
            "eeececff",
            "Center",
            1524,
        ));
    }
    // The tile the HUD strip shows as the next purchase: yellow corners.
    let mut corners = String::new();
    let (a, b) = (0, QTILE + 8 - 10);
    for (n, (x, y, w, h)) in [
        (a, a, 10, 2),
        (a, a, 2, 10),
        (b, a, 10, 2),
        (b + 8, a, 2, 10),
        (a, b + 8, 10, 2),
        (a, b, 2, 10),
        (b, b + 8, 10, 2),
        (b + 8, b, 2, 10),
    ]
    .into_iter()
    .enumerate()
    {
        corners.push_str(&rect(&format!("c{n}"), (x, y, w, h), "fdee00ff", 1528));
    }
    s.push_str(&format!("#next_mark:empty {{ x: 0px; y: {}px; width: {}px; height: {}px; ignore_event: true; visible: false; z: 1528;\n{corners}}}\n", BAND_Y + 6, QTILE + 8, QTILE + 8));
    // How far the gold reaches (Vanilla order only), between two tiles, with
    // the gold on a tag across the band's top edge.
    s.push_str(&rect("reach", (0, BAND_Y + 9, 2, 73), "fdee00ff", 1528));
    let mut tag = glyph("coin", "ef_coin", (5, 3, 12), "fdee00ff", 1530);
    tag.push_str(&label(
        "text",
        (20, 0, 80, 18),
        12,
        "",
        true,
        "fdee00ff",
        "Left",
        1530,
    ));
    s.push_str(&format!("#reach_gold:color {{ x: 0px; y: {}px; width: 60px; height: 18px; color: #~1c1a18ff; rounding: Uniform {{ rounding: 3; }} ignore_event: true; visible: false; z: 1529;\n{tag}}}\n", BAND_Y - 9));
    // Where a dragged tile will land.
    s.push_str(&rect(
        "caret",
        (0, BAND_Y + 8, 3, QTILE + 4),
        "fdee00ff",
        1529,
    ));
    // Remove, on the hovered tile.
    let mut x = rect("plate", (0, 0, 18, 18), "1c1a18ff", 1530);
    x.push_str(&glyph("x", "ef_x", (3, 3, 12), "cbc9c7ff", 1531));
    s.push_str(&button("qx", (0, BAND_Y + 10, 18, 18), "", 12, 1530, &x));
    // Scrolling: back to the first tiles, and the orders past the last one.
    s.push_str(&button(
        "qprev",
        (slot_x(SLOTS) - 4, BAND_Y + 13, 24, 40),
        "‹",
        22,
        1525,
        &rect("plate", (0, 0, 24, 40), "~33312fff", 1524),
    ));
    s.push_str(&button(
        "qnext",
        (0, BAND_Y + 16, QTILE, 40),
        "",
        14,
        1525,
        &rect("plate", (0, 0, QTILE, 40), "~33312fff", 1524),
    ));
    s.push_str(&label(
        "qnext_text",
        (0, BAND_Y + 16, QTILE, 40),
        14,
        "",
        true,
        "eeececff",
        "Center",
        1526,
    ));
    // Clear the whole queue (with Undo).
    let mut clear = rect("frame", (0, 0, 34, 34), "~4b4a49ff", 1523);
    clear.push_str(&rect(
        "fill",
        (1, 1, 32, 32),
        &crate::ui_theme::shade(6, 0xff),
        1523,
    ));
    clear.push_str(&glyph("x", "ef_x", (9, 9, 16), "cbc9c7ff", 1524));
    s.push_str(&button(
        "clear",
        (BAND_X + BAND_W - 14 - 34, BAND_Y + 10, 34, 34),
        "",
        12,
        1523,
        &clear,
    ));
    // Save the plan as a build (My builds), under Clear.
    let mut save = rect("frame", (0, 0, 34, 34), "~4b4a49ff", 1523);
    save.push_str(&rect(
        "fill",
        (1, 1, 32, 32),
        &crate::ui_theme::shade(6, 0xff),
        1523,
    ));
    save.push_str(&glyph(
        "icon",
        "ef_bookmark_plus",
        (8, 8, 18),
        "cbc9c7ff",
        1524,
    ));
    s.push_str(&button(
        "bsave",
        (BAND_X + BAND_W - 14 - 34, BAND_Y + 48, 34, 34),
        "",
        12,
        1523,
        &save,
    ));
    // The dragged tile, following the cursor; red with an × over the window
    // outside the band (release removes it).
    let mut ghost = rect("fill", (1, 1, QTILE - 2, QTILE - 2), "161513ff", 1561);
    ghost.push_str(&art("icon", (4, 4, QTILE - 8), 1562));
    ghost.push_str(&rect("x_plate", (QTILE - 20, 0, 20, 20), "e34d4dff", 1563));
    ghost.push_str(&glyph("x", "ef_x", (QTILE - 17, 3, 14), "ffffffff", 1564));
    s.push_str(&format!("#ghost:color {{ x: 0px; y: 0px; width: {QTILE}px; height: {QTILE}px; color: #eeececff; ignore_event: true; visible: false; z: 1560;\n{ghost}}}\n"));
    s
}

impl ShopUi {
    /// Take orders out of the queue (by position) with a message offering Undo.
    pub(super) fn remove_orders(
        &mut self,
        ctx: &StableClient<'_>,
        hud: &HudUi,
        view: &shop::View,
        positions: &[usize],
        log: &Logger,
    ) {
        let taken = shop::SHOP.take_orders(positions);
        let Some((_, first)) = taken.first() else {
            return;
        };
        crate::ui_sound::window_click();
        let keys: Vec<&str> = taken
            .iter()
            .map(|(_, o)| view.cat[o.item].key.as_str())
            .collect();
        log.write(&format!(
            "SHOP UI removed {} order(s) {keys:?}",
            taken.len()
        ));
        let text = if taken.len() == 1 {
            let key = view.cat[first.item].key.clone();
            trf("Removed {item}", &[("item", &self.name(ctx, hud, &key))])
        } else {
            tr("Queue cleared").to_owned()
        };
        self.say(text);
        self.undo = Some(Undo {
            key: self.match_key,
            what: Undone::Orders(taken),
            at: Instant::now(),
        });
    }
    /// The message's Undo: this match, within `UNDO_FOR`.
    pub(super) fn undo_last(&mut self, log: &Logger) {
        let Some(undo) = self.undo.take() else {
            return;
        };
        if undo.key != self.match_key || undo.at.elapsed() >= UNDO_FOR {
            return;
        }
        match undo.what {
            Undone::Orders(taken) => {
                log.write(&format!("SHOP UI undo: {} order(s) back", taken.len()));
                shop::SHOP.restore(taken);
            }
            Undone::Queue(before) => {
                log.write(&format!(
                    "SHOP UI undo: the queue before Load back ({} order(s))",
                    before.len()
                ));
                shop::SHOP.set_queue(before);
            }
            Undone::Builds(champion, saved) => {
                log.write(&format!("SHOP UI undo: deleted build of {champion} back"));
                self.restore_builds(&champion, saved, log);
            }
        }
        crate::ui_sound::window_click();
        self.toast = None;
    }
    /// An item that can be dragged into the band: a My builds card's, a grid
    /// tile's or a Recommended row's (the tab shown).
    fn list_item(&self, ctx: &StableClient<'_>, cursor: Option<(f32, f32)>) -> Option<usize> {
        let over = |node: String| Self::hovered(ctx, &node, cursor);
        match self.tab {
            Tab::Builds => self.card_item(ctx, cursor),
            Tab::All => (0..self.tiles.len())
                .find_map(|i| self.tiles[i].filter(|_| over(format!("tile{i}")))),
            Tab::Recommended => {
                (0..self.recs.len()).find_map(|i| over(format!("rec{i}")).then(|| self.recs[i]))
            }
        }
    }
    /// Extra tooltip lines for a band tile (its place in the queue: the
    /// price line, then notes) or a card's item (it can be dragged).
    pub(super) fn tip_note(
        &self,
        ctx: &StableClient<'_>,
        view: &shop::View,
        cursor: Option<(f32, f32)>,
    ) -> Option<(Option<String>, String)> {
        use shop::{Basis, Place};
        let dim = |text: String| format!("<#989694ff>{text}<>");
        let Some(o) = self.band_tile(ctx, cursor).and_then(|k| self.band[k]) else {
            return self.card_item(ctx, cursor).map(|_| {
                (
                    None,
                    dim(tr("Drag into the band to queue it there").to_owned()),
                )
            });
        };
        let vanilla = crate::settings::option("shop_vanilla_order") == 1.;
        let (places, next) = band_numbers(view, vanilla);
        let mut notes = Vec::new();
        let price = match places.get(o).copied()? {
            Place::Open { cost, basis } => {
                match basis {
                    Basis::Owned => notes.push(tr("Upgrades an item you own").to_owned()),
                    Basis::Queued(n) => notes.push(trf("Builds on #{n}", &[("n", &(n + 1))])),
                    Basis::New => {}
                }
                trf(
                    "{gold} gold at this point in the queue",
                    &[("gold", &format!("<#fdee00ff>{}<>", number(cost)))],
                )
            }
            Place::Done => tr("buying").to_owned(),
            Place::Blocked => format!("<#ff642eff>{}<>", tr("No free slot")),
        };
        if next == Some(o) {
            notes.push(tr("Next purchase on your HUD").to_owned());
        }
        let notes: Vec<String> = notes.into_iter().map(dim).collect();
        Some((Some(price), notes.join("\n")))
    }
    /// Left edge of the band's first queue tile, after this champion's slots.
    fn lane(&self) -> i32 {
        if self.lane_x == 0 {
            LANE_X
        } else {
            self.lane_x
        }
    }
    /// The band tile under the cursor, by its place.
    pub(super) fn band_tile(
        &self,
        ctx: &StableClient<'_>,
        cursor: Option<(f32, f32)>,
    ) -> Option<usize> {
        (0..self.band.len())
            .find(|k| self.band[*k].is_some() && Self::hovered(ctx, &format!("qtile{k}"), cursor))
    }
    /// Where a dragged tile lands among `len` places (the queue's length to
    /// move a tile, one more to add an item): None outside the band.
    fn drop_at(&self, len: usize, cursor: (f32, f32)) -> Option<usize> {
        let (x, y) = (cursor.0 - WINDOW.0, cursor.1 - WINDOW.1);
        let inside = x >= (BAND_X + self.rail - 20) as f32
            && x <= WINDOW.2 + 20.
            && y >= (BAND_Y - 24) as f32
            && y <= WINDOW.3 + 24.;
        if !inside || len == 0 {
            return None;
        }
        let place = ((x - (self.lane() + QTILE / 2) as f32) / QSTEP as f32).round();
        Some((self.band_first as f32 + place).clamp(0., (len - 1) as f32) as usize)
    }
    /// Left button on a band tile: drag it to move it in the queue, or out
    /// of the band to remove it. Held at the lane's ends, the band scrolls.
    pub(super) fn update_drag(
        &mut self,
        ctx: &StableClient<'_>,
        hud: &HudUi,
        view: &shop::View,
        left: bool,
        cursor: Option<(f32, f32)>,
        log: &Logger,
    ) {
        let edge = left && !self.previous_left;
        self.previous_left = left;
        if edge {
            let on_x = self.band_x.is_some() && Self::hovered(ctx, "qx", cursor);
            let tile = self
                .band_tile(ctx, cursor)
                .and_then(|k| self.band[k])
                .and_then(|o| Some((Some(o), view.orders.get(o)?.item)));
            let card = || self.list_item(ctx, cursor).map(|item| (None, item));
            self.drag =
                tile.or_else(card)
                    .zip(cursor)
                    .filter(|_| !on_x)
                    .map(|((from, item), start)| Drag {
                        from,
                        item,
                        start,
                        moving: false,
                        len: view.orders.len(),
                        scrolled: None,
                    });
            return;
        }
        let Some(mut drag) = self.drag else {
            return;
        };
        // A purchase changed the queue under the drag: let go of it.
        if drag.len != view.orders.len() {
            self.drag = None;
            return;
        }
        let Some(p) = cursor else {
            if !left {
                self.drag = None;
            }
            return;
        };
        drag.moving |= (p.0 - drag.start.0).hypot(p.1 - drag.start.1) >= 6.;
        if left {
            let due = drag
                .scrolled
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(300));
            if drag.moving && due {
                let x = p.0 - WINDOW.0;
                let shown = visible_tiles(view.orders.len());
                if x > (qtile_x(self.lane(), shown) - 10) as f32
                    && self.band_first + shown < view.orders.len()
                {
                    self.band_first += 1;
                    drag.scrolled = Some(Instant::now());
                } else if x < (self.lane() - 10) as f32
                    && x >= (BAND_X + self.rail) as f32
                    && self.band_first > 0
                {
                    self.band_first -= 1;
                    drag.scrolled = Some(Instant::now());
                }
            }
            self.drag = Some(drag);
            return;
        }
        // Released.
        self.drag = None;
        if !drag.moving {
            return;
        }
        self.drag_ended = Some(Instant::now());
        let key = &view.cat[drag.item].key;
        let Some(from) = drag.from else {
            // A card's item: queued where it is dropped.
            if let Some(to) = self.drop_at(view.orders.len() + 1, p) {
                if !view.manual {
                    crate::ui_sound::denied();
                    self.say(tr(
                        "Manual shopping is off: turn it on in Settings › Advanced › General",
                    ));
                    return;
                }
                let mut order = shop::new_order(&view.live, drag.item);
                order.path = self.chosen_path(drag.item);
                shop::SHOP.restore(vec![(to, order)]);
                crate::ui_sound::window_click();
                log.write(&format!(
                    "SHOP UI queued {key} at {to} (dragged from a list)"
                ));
            }
            return;
        };
        match self.drop_at(view.orders.len(), p) {
            None => self.remove_orders(ctx, hud, view, &[from], log),
            Some(to) if to != from => {
                if shop::SHOP.move_order(from, to, drag.item) {
                    crate::ui_sound::window_click();
                    log.write(&format!("SHOP UI moved order {from} {key} to {to}"));
                }
            }
            Some(_) => {}
        }
    }

    pub(super) fn render_bottom(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        cursor: Option<(f32, f32)>,
    ) {
        use shop::{Basis, Place};
        let capacity = view.capacity.clamp(view.live.owned.len(), SLOTS).max(1);
        // The band slides with the filter column (`ShopUi::rail`).
        let dx = self.rail;
        let (band_x, band_w) = (BAND_X + dx, BAND_W - dx);
        // Cut at the window's bottom-left corner too once it reaches it.
        let cut = if band_x < 4 { 4 - band_x } else { 0 };
        self.props(
            ctx,
            "bottom",
            format!("x: {}px; width: {}px;", band_x + cut, band_w - 4 - cut),
        );
        self.props(
            ctx,
            "bottom_b",
            format!("x: {band_x}px; width: {band_w}px;"),
        );
        self.props(
            ctx,
            "bottom_rule",
            format!("x: {band_x}px; width: {band_w}px;"),
        );
        for (n, (node, x)) in [
            ("items_count", 0),
            ("queue_count", 72),
            ("queue_total", 136),
        ]
        .into_iter()
        .enumerate()
        {
            let x = slot_x(0) + x + dx;
            self.props(ctx, &format!("count_icon{n}"), format!("x: {x}px;"));
            self.props(ctx, node, format!("x: {}px;", x + 20));
        }
        self.lane_x = slot_x(capacity) + 44 + dx;
        let lane = self.lane_x;
        let vanilla = crate::settings::option("shop_vanilla_order") == 1.;
        let (places, next) = band_numbers(view, vanilla);
        let len = view.orders.len();
        let owned = view.live.owned.len();
        // Slots the queue's new chains will fill get a lighter outline.
        let new_chains = places
            .iter()
            .filter(|p| {
                matches!(
                    p,
                    Place::Open {
                        basis: Basis::New,
                        ..
                    }
                )
            })
            .count();
        self.text(
            ctx,
            "items_count",
            &format!("{owned} / {}", view.capacity.max(owned)),
        );
        for i in 0..SLOTS {
            let node = format!("slot{i}");
            self.visible(ctx, &node, i < capacity);
            let key = view.live.owned.get(i).map(|o| view.cat[*o].key.clone());
            self.icon(ctx, &format!("{node}.icon"), hud, key.as_deref());
            // A slot the projection changed but the game has not bought yet:
            // yellow outline and clock.
            let pending = view.live.owned.get(i) != self.real.owned.get(i)
                && view.live.owned.get(i).is_some();
            let reserved = (owned..owned + new_chains).contains(&i);
            let color = if pending {
                "fdee00ff"
            } else if reserved {
                "76746fff"
            } else {
                "~4b4a49ff"
            };
            self.props(
                ctx,
                &node,
                format!("x: {}px; color: #{color};", slot_x(i) + dx),
            );
            self.visible(ctx, &format!("{node}.pending"), pending);
        }
        let total: usize = places
            .iter()
            .map(|p| match p {
                Place::Open { cost, .. } => *cost,
                _ => 0,
            })
            .sum();
        self.text(ctx, "queue_count", &len.to_string());
        self.text(ctx, "queue_total", &number(total));
        // `next`: the order the HUD strip shows next; with Vanilla order,
        // `reach` is the last order the gold covers when bought in order.
        let reach = if vanilla {
            let mut sum = 0;
            let mut last = None;
            for (o, place) in places.iter().enumerate() {
                match place {
                    Place::Done => last = Some(o),
                    Place::Open { cost, .. } if sum + cost <= view.live.gold => {
                        sum += cost;
                        last = Some(o);
                    }
                    _ => break,
                }
            }
            last
        } else {
            None
        };
        // What the lane shows: the queue, or while a tile is dragged the
        // others, with a gap where it would land (none outside the band).
        let drag = self.drag.filter(|d| d.moving);
        // A card's item adds a place; a tile moves within the queue.
        let landing = drag
            .zip(cursor)
            .and_then(|(d, c)| self.drop_at(len + usize::from(d.from.is_none()), c));
        let display: Vec<Option<usize>> = match drag {
            None => (0..len).map(Some).collect(),
            Some(d) => {
                let mut v: Vec<Option<usize>> =
                    (0..len).filter(|o| Some(*o) != d.from).map(Some).collect();
                if let Some(to) = landing {
                    v.insert(to.min(v.len()), None);
                }
                v
            }
        };
        let shown = visible_tiles(display.len());
        self.band_first = self.band_first.min(display.len().saturating_sub(shown));
        self.band.clear();
        let (mut next_at, mut reach_at, mut caret_at, mut x_at) = (None, None, None, None);
        for k in 0..QTILES {
            let node = format!("qtile{k}");
            let price = format!("qprice{k}");
            let x = qtile_x(lane, k);
            let slot = if k < shown {
                display.get(self.band_first + k).copied()
            } else {
                None
            };
            let Some(Some(o)) = slot else {
                if slot.is_some() {
                    caret_at = Some(x + QTILE / 2 - 1);
                }
                self.band.push(None);
                self.visible(ctx, &node, false);
                self.visible(ctx, &price, false);
                continue;
            };
            self.band.push(Some(o));
            let key = view.cat[view.orders[o].item].key.clone();
            let place = places.get(o).copied().unwrap_or(Place::Blocked);
            let hovered = drag.is_none() && Self::hovered(ctx, &node, cursor);
            let frame = match place {
                Place::Blocked => "ff642eff",
                _ if hovered => "eeececff",
                _ => "~4b4a49ff",
            };
            self.props(ctx, &node, format!("visible: true; x: {x}px;"));
            self.props(ctx, &format!("{node}.frame"), format!("color: #{frame};"));
            self.icon(ctx, &format!("{node}.icon"), hud, Some(&key));
            self.text(ctx, &format!("{node}.badge_text"), &(o + 1).to_string());
            self.visible(ctx, &format!("{node}.blocked"), place == Place::Blocked);
            self.visible(ctx, &format!("{node}.pending"), place == Place::Done);
            let basis = match place {
                Place::Open {
                    basis: Basis::Owned,
                    ..
                } => Some(String::new()),
                Place::Open {
                    basis: Basis::Queued(n),
                    ..
                } => Some((n + 1).to_string()),
                _ => None,
            };
            for part in ["basis", "basis_icon", "basis_text"] {
                self.visible(ctx, &format!("{node}.{part}"), basis.is_some());
            }
            self.text(
                ctx,
                &format!("{node}.basis_text"),
                basis.as_deref().unwrap_or(""),
            );
            let (text, color) = match place {
                Place::Done => (tr("buying").to_owned(), "fdee00ff"),
                Place::Open { cost, .. } if reach.is_some_and(|r| o <= r) => {
                    (number(cost), "fdee00ff")
                }
                Place::Open { cost, .. } => (number(cost), "eeececff"),
                Place::Blocked => ("—".to_owned(), "ff642eff"),
            };
            self.props(
                ctx,
                &price,
                format!(
                    "visible: true; x: {}px; color: #{color};",
                    x + QTILE / 2 - QSTEP / 2
                ),
            );
            self.text(ctx, &price, &text);
            if drag.is_none() {
                if next == Some(o) {
                    next_at = Some(x);
                }
                if reach == Some(o) {
                    reach_at = Some(x);
                }
                if hovered {
                    x_at = Some((x, o));
                }
            }
        }
        let filled = display.len().saturating_sub(self.band_first).min(shown);
        self.props(
            ctx,
            "queue_line",
            format!(
                "visible: {}; x: {}px; width: {}px;",
                filled >= 2,
                qtile_x(lane, 0) + QTILE / 2,
                filled.saturating_sub(1) as i32 * QSTEP
            ),
        );
        self.props(
            ctx,
            "next_mark",
            format!(
                "visible: {}; x: {}px;",
                next_at.is_some(),
                next_at.unwrap_or(0) - 4
            ),
        );
        self.props(
            ctx,
            "reach",
            format!(
                "visible: {}; x: {}px;",
                reach_at.is_some(),
                reach_at.unwrap_or(0) + QTILE + (QSTEP - QTILE) / 2 - 1
            ),
        );
        let gold = number(view.live.gold);
        let w = crate::hud_style::width(&gold, 12.) as i32 + 28;
        let rx = reach_at.unwrap_or(0) + QTILE + (QSTEP - QTILE) / 2;
        self.props(
            ctx,
            "reach_gold",
            format!(
                "visible: {}; x: {}px; width: {w}px;",
                reach_at.is_some(),
                rx - w / 2
            ),
        );
        self.text(ctx, "reach_gold.text", &gold);
        self.props(
            ctx,
            "caret",
            format!(
                "visible: {}; x: {}px;",
                caret_at.is_some(),
                caret_at.unwrap_or(0)
            ),
        );
        self.band_x = x_at.map(|(_, o)| o);
        self.props(
            ctx,
            "qx",
            format!(
                "visible: {}; x: {}px;",
                x_at.is_some(),
                x_at.map_or(0, |(x, _)| x + QTILE - 18)
            ),
        );
        // Scrolling: ‹ in the chevron's place, "+N ›" after the last tile.
        let before = self.band_first > 0;
        let after = display.len().saturating_sub(self.band_first + shown);
        self.props(
            ctx,
            "band_chevron",
            format!("visible: {}; x: {}px;", !before, slot_x(capacity) - 2 + dx),
        );
        self.props(
            ctx,
            "qprev",
            format!(
                "visible: {before}; x: {}px; text: {{ color: #eeececff; }}",
                slot_x(capacity) - 4 + dx
            ),
        );
        let more_x = qtile_x(lane, shown);
        self.props(
            ctx,
            "qnext",
            format!("visible: {}; x: {more_x}px;", after > 0),
        );
        self.props(
            ctx,
            "qnext_text",
            format!("visible: {}; x: {more_x}px;", after > 0),
        );
        self.text(ctx, "qnext_text", &format!("+{after} ›"));
        self.props(
            ctx,
            "clear.x",
            format!(
                "color: #{};",
                if len == 0 { "6f6d6bff" } else { "cbc9c7ff" }
            ),
        );
        // The dragged tile follows the cursor; red with an × outside the band
        // (a card's item is not removed: it just does nothing there).
        match drag.zip(cursor) {
            Some((d, c)) => {
                let out = landing.is_none() && d.from.is_some();
                self.props(
                    ctx,
                    "ghost",
                    format!(
                        "visible: true; x: {:.0}px; y: {:.0}px; color: #{};",
                        c.0 - WINDOW.0 - (QTILE / 2) as f32,
                        c.1 - WINDOW.1 - (QTILE / 2) as f32,
                        if out { "e34d4dff" } else { "eeececff" }
                    ),
                );
                let key = view.cat[d.item].key.clone();
                self.icon(ctx, "ghost.icon", hud, Some(&key));
                self.visible(ctx, "ghost.x_plate", out);
                self.visible(ctx, "ghost.x", out);
            }
            None => self.visible(ctx, "ghost", false),
        }
    }
}

/// Band tiles shown for a queue of `len`: all ten, or nine and "+N".
fn visible_tiles(len: usize) -> usize {
    if len > QTILES {
        QTILES - 1
    } else {
        QTILES
    }
}
