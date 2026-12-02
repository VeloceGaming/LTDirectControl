//! The shop band's queue lane (cleanup stage 3, from `render_bottom`):
//! the queue's tiles, the marks over them, scrolling and the dragged tile.
use super::*;
use shop::{Basis, Place};

/// What the lane's parts share in one frame of `render_bottom`.
#[derive(Clone, Copy)]
pub(super) struct BandFrame<'a> {
    /// Each order's place: bought, open (cost, basis) or blocked.
    pub(super) places: &'a [Place],
    /// The lane in order: an order, or the gap where a dragged tile lands.
    pub(super) display: &'a [Option<usize>],
    /// The order the HUD strip shows next.
    pub(super) next: Option<usize>,
    /// With Vanilla order: the last order the gold covers.
    pub(super) reach: Option<usize>,
    /// A tile being dragged, and the lane place it would land on.
    pub(super) drag: Option<Drag>,
    pub(super) landing: Option<usize>,
    /// The lane's left edge and the tiles that fit in it.
    pub(super) lane: i32,
    pub(super) shown: usize,
    /// Item slots shown, the band's slide with the filter column, and the
    /// queue's length.
    pub(super) capacity: usize,
    pub(super) dx: i32,
    pub(super) len: usize,
}

/// Where the next-order mark, the gold reach, the drop caret and the
/// hovered tile's × (x, order) go.
pub(super) type Marks = (Option<i32>, Option<i32>, Option<i32>, Option<(i32, usize)>);

impl ShopUi {
    /// The queue's tiles in the lane (a gap where a dragged tile would land),
    /// with their prices. Returns where the next-order mark, the gold reach,
    /// the drop caret and the hovered tile's × go.
    pub(super) fn render_tiles(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        frame: &BandFrame<'_>,
        cursor: Option<(f32, f32)>,
    ) -> Marks {
        let BandFrame {
            places,
            display,
            next,
            reach,
            drag,
            lane,
            shown,
            ..
        } = *frame;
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
        (next_at, reach_at, caret_at, x_at)
    }

    /// The line joining the tiles, the next-order mark, the gold reach and
    /// its amount, the drop caret and the hovered tile's ×.
    pub(super) fn render_marks(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        frame: &BandFrame<'_>,
        marks: Marks,
    ) {
        let BandFrame {
            display,
            lane,
            shown,
            ..
        } = *frame;
        let (next_at, reach_at, caret_at, x_at) = marks;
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
    }

    /// Scrolling (‹ in the chevron's place, "+N ›" after the last tile) and
    /// the Clear button's ×, grey on an empty queue.
    pub(super) fn render_scrolling(&mut self, ctx: &mut StableClient<'_>, frame: &BandFrame<'_>) {
        let BandFrame {
            display,
            lane,
            shown,
            capacity,
            dx,
            len,
            ..
        } = *frame;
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
    }

    /// The dragged tile under the cursor.
    pub(super) fn render_ghost(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        frame: &BandFrame<'_>,
        cursor: Option<(f32, f32)>,
    ) {
        let BandFrame { drag, landing, .. } = *frame;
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
