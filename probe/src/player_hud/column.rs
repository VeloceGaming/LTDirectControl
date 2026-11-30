//! The HUD's purchase column (1.7.11-dev7): its view from the shop's data,
//! its icon nodes and its motion (A5-A8). The drawing is
//! `hud_draw::column`; what it shows is `item_progress`.
use super::*;

/// The setting the pin keeps (`settings.rs`, never a row).
const PINNED: &str = "purchase_panel_pinned";

/// The purchase column's icon nodes besides the target's: the second tile,
/// the turret's three order tiles and its next step (node, tile size).
pub(super) const COLUMN_NODES: [(&str, usize); 5] = [
    ("second", 32),
    ("turret0", 24),
    ("turret1", 24),
    ("turret2", 24),
    ("turret_step", 24),
];
/// The purchase column's icons (1.7.11-dev7) and what its motion follows.
#[derive(Clone, Default)]
pub(super) struct ColumnIcons {
    second: Option<Icon>,
    /// The turret's order tiles.
    turret: [Option<Icon>; 3],
    /// The turret's next step.
    step: Option<Icon>,
    /// The target, how many steps the gold covers, the last covered piece.
    covered: Option<(usize, usize, usize)>,
    /// The second tile shows what the gold covers (the sweep and glint).
    ready: bool,
}
impl HudUi {
    /// The purchase column's view and icons from the shop's data: the
    /// shop's queue with Manual shopping on, else the game's build list.
    /// Returns the target's icon, if there is a target.
    pub(super) fn column_view(&mut self) -> Option<Icon> {
        use crate::hud_draw::SecondTile;
        use crate::item_progress::{Piece, Second};
        let column = crate::shop::SHOP.view().and_then(|v| {
            let vanilla = !v.manual || crate::settings::option("shop_vanilla_order") == 1.;
            let orders = if v.manual {
                v.orders.clone()
            } else {
                crate::item_progress::build_orders(&v.live)
            };
            crate::item_progress::progress(&v.cat, &v.live, &orders, vanilla).map(|p| (p, v.cat))
        });
        let c = &mut self.view.column;
        let Some((p, cat)) = column else {
            // Nothing to buy, or no data: the plain tile (none while Manual
            // shopping has nothing queued).
            c.pieces = if self.purchase_blank {
                Vec::new()
            } else {
                vec![Piece::Waiting]
            };
            c.blocked = false;
            c.second = SecondTile::None;
            c.bypass = false;
            c.need.shown = false;
            c.turret.tiles = 0;
            c.turret.more.shown = false;
            c.turret.step = false;
            self.column = ColumnIcons::default();
            return None;
        };
        let (second, second_item) = match p.second {
            Second::None => (SecondTile::None, None),
            Second::Saving(i) => (SecondTile::Saving, Some(i)),
            Second::Ready(i) => (SecondTile::Ready, Some(i)),
            Second::Next(i) => (SecondTile::Next, Some(i)),
            Second::Paused(i) => (SecondTile::Paused, Some(i)),
        };
        c.pieces.clone_from(&p.pieces);
        c.blocked = p.blocked;
        c.second = second;
        c.bypass = p.bypass;
        c.need.shown = p.need.is_some() && !p.blocked;
        if let Some(need) = p.need {
            c.need.put(format_args!("{need}"));
            c.turret.need.put(format_args!("{need}"));
        }
        // Up to three order tiles; past three, two and "+N".
        let more = p.later.len() > 3;
        c.turret.tiles = if more { 2 } else { p.later.len() };
        c.turret.more.shown = more;
        if more {
            c.turret.more.put(format_args!("+{}", p.later.len() - 2));
        }
        c.turret.step = p.step.is_some();
        c.turret.need.shown = p.need.is_some();
        let tiles = c.turret.tiles;
        let covered = p.pieces.iter().filter(|x| **x == Piece::Covered).count();
        let last = p
            .pieces
            .iter()
            .rposition(|x| *x == Piece::Covered)
            .unwrap_or(0);
        let icon = |hud: &Self, item: usize| hud.item_icon(&cat[item].key);
        self.column = ColumnIcons {
            second: second_item.and_then(|i| icon(self, i)),
            turret: std::array::from_fn(|k| {
                p.later
                    .get(k)
                    .filter(|_| k < tiles)
                    .and_then(|i| icon(self, *i))
            }),
            step: p.step.and_then(|i| icon(self, i)),
            covered: Some((p.target, covered, last)),
            ready: second == SecondTile::Ready,
        };
        icon(self, p.target)
    }
    /// Each frame while you play: the column's motion (A5-A9), the side
    /// panel's hover and pin, and the icon nodes (the target's place, the
    /// panel's second tile, the turret's tiles).
    pub(super) fn purchase_motion(
        &mut self,
        ctx: &mut StableClient<'_>,
        n: &Nodes,
        (alive, cursor, pressed): (bool, Option<(f32, f32)>, bool),
        log: &Logger,
    ) {
        use crate::hud_draw::{self as draw, SecondTile};
        let (target, covered, last) = match self.column.covered {
            Some((t, c, l)) => (Some(t), c, l),
            None => (None, 0, 0),
        };
        let (ding, hop) = pass::a5_route_ding(&mut self.pass, target, covered, last);
        let ready = self.column.ready && self.view.column.shown;
        let sweep = pass::a6_ready_sweep(&mut self.pass, ready);
        let glint = pass::a7_coin_glint(&mut self.pass, ready);
        // Home: in base or recalling; while paused, as it was.
        if !self.paused {
            self.home = crate::shop::SHOP.in_base() || self.recalling;
        }
        let data = self.playing && self.view.column.shown && self.column.covered.is_some();
        // The turret: at home, or dead (until you respawn).
        let turret = data && (self.home || !alive);
        let (open, alpha) = pass::a8_turret(&mut self.pass, turret);
        // The side panel: out while the cursor is on the shop button (or on
        // the panel itself), or while the pin holds it.
        let columns = self.view.columns;
        let over = |r| cursor.is_some_and(|p| self.in_root(r, p));
        let content = self.view.column.second != SecondTile::None || self.view.column.need.shown;
        let hover = over(draw::shop_hit(columns))
            || (self.view.column.panel.open > 0. && over(draw::panel_bounds(columns)));
        // A click on the pin (press and release on it) toggles it.
        let on_pin = self.view.column.panel.alpha >= 1. && over(draw::pin_rect(columns));
        // Kept as a setting: across matches and restarts.
        if on_pin && self.pin_pressed && !pressed {
            let pinned = crate::settings::option(PINNED) == 1.;
            crate::settings::set_option(PINNED, if pinned { 0. } else { 1. });
            // The flat buttons' click, as in the shop.
            crate::ui_sound::window_click();
        }
        let pinned = crate::settings::option(PINNED) == 1.;
        self.pin_pressed = pressed && (on_pin || self.pin_pressed);
        let panel = data && content && (hover || pinned);
        let (panel_open, panel_alpha) = pass::a9_panel(&mut self.pass, panel);
        let c = &mut self.view.column;
        (c.ding, c.hop, c.sweep, c.glint) = (ding, hop, sweep, glint);
        (c.turret.open, c.turret.alpha) = (open, alpha);
        c.panel.open = panel_open;
        c.panel.alpha = panel_alpha;
        c.panel.pinned = pinned;
        let (tx, ty) = draw::next_tile(columns);
        self.pk(
            ctx,
            n.next.root,
            S1,
            (tx as isize, ty as isize),
            |(x, y)| format!("x: {x}px; y: {y}px;"),
            log,
        );
        let (sx, sy) = draw::panel_tile(columns);
        let second = self.view.column.second;
        let second_shown = panel_open >= 1. && second != SecondTile::None;
        let second_alpha = if second == SecondTile::Ready {
            1.
        } else {
            0.55
        };
        let second_alpha = (255. * second_alpha * panel_alpha).round() as u32;
        let up = open >= 1. && turret;
        let a = (255. * alpha).round() as u32;
        let ty = draw::turret_tile_y();
        let places = [
            (
                sx,
                sy,
                second_shown,
                self.column.second.clone(),
                second_alpha,
            ),
            (draw::TURRET_TILE, ty, up, self.column.turret[0].clone(), a),
            (
                draw::TURRET_TILE + 28.,
                ty,
                up,
                self.column.turret[1].clone(),
                a,
            ),
            (
                draw::TURRET_TILE + 56.,
                ty,
                up,
                self.column.turret[2].clone(),
                a,
            ),
            (draw::TURRET_STEP, ty, up, self.column.step.clone(), a),
        ];
        for ((node, _), (x, y, on, icon, alpha)) in COLUMN_NODES.iter().zip(places) {
            let on = on && icon.is_some();
            self.props(
                ctx,
                node,
                format!("visible: {on}; x: {x:.0}px; y: {y:.0}px;"),
                log,
            );
            if on {
                let id = self.cache.node(&format!("{PATH}.{node}.icon"));
                self.icon(ctx, (id, None), icon, log);
                self.props(
                    ctx,
                    &format!("{node}.icon"),
                    format!("color: #ffffff{alpha:02x};"),
                    log,
                );
            }
        }
    }
    /// Whether screen point `p` is in strip rectangle `r` (the root read
    /// this frame).
    fn in_root(&self, (x, y, w, h): (f32, f32, f32, f32), p: (f32, f32)) -> bool {
        self.root_rect.is_some_and(|(rx, ry, rw, rh)| {
            let (sx, sy) = (rw / WIDTH as f32, rh / HEIGHT as f32);
            Rect {
                x: rx + x * sx,
                y: ry + y * sy,
                w: w * sx,
                h: h * sy,
            }
            .contains(p)
        })
    }
    /// The column's icon nodes hidden (not playing).
    pub(super) fn hide_column(&mut self, ctx: &mut StableClient<'_>, log: &Logger) {
        for (node, _) in COLUMN_NODES {
            self.props(ctx, node, "visible: false;".into(), log);
        }
        let _ = pass::a8_turret(&mut self.pass, false);
        let _ = pass::a9_panel(&mut self.pass, false);
        self.pin_pressed = false;
        let c = &mut self.view.column;
        (c.turret.open, c.turret.alpha) = (0., 0.);
        (c.panel.open, c.panel.alpha) = (0., 0.);
    }
}
