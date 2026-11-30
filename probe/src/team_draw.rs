//! The Tab panel's draw list (1.6.1-dev1; the panel look since 1.7.7-dev7,
//! design `design/hud/hud-redesign-6.html`): `TeamView` holds what the
//! panel's drawn elements show, set by `team_status.rs`, and [`build`]
//! turns it into commands at z 1598-1607.
//!
//! One panel (`hud_look::slab`), two team halves (blue left, as the
//! current game has the sides). Each half: a band in the team's colour
//! with the logo (an image node, no tile behind it), the name as the game
//! writes it and the series squares (one per win needed, a won game
//! filled); then five rows: the portrait in a frame with the level badge on
//! its corner, K/D/A right-aligned, CS midway between it and the items, the
//! item tiles and gold. Your athlete's row: a yellow frame, a marker at its
//! left edge and a lighter fill. A dead athlete: a dark shade over the
//! portrait that lifts from the bottom as respawn nears, and the seconds.
//! What stays in the tree (`team_status::template`): the side and row
//! containers, the logos, the champion portraits and the item icons.
//!
//! The K/D/A is five single-colour texts (kills, a slash, deaths, a slash,
//! assists) side by side ([`KdaView::set`]), in the pixel digits' thin B
//! set, measured by their own advances (`pixel_font::width`, 1.7.11-dev9).
use crate::draw_list::{anchored, at, Align, DrawList, Rect, TextStyle};
use crate::hud_look;
use crate::team_status::{tile_at, BAND_H, CS, GOLD_W, KDA};
use std::fmt::Write;

/// The panel's root: centred in `ingame`, 80 px above its centre.
pub const ROOT_OFFSET: (f32, f32) = (0., -80.);
/// The K/D/A's digits and its runs' colours: kills, slash, deaths, slash,
/// assists.
pub const KDA_SET: crate::pixel_font::Set = crate::pixel_font::Set::ThinB;
pub const KDA_COLORS: [u32; 5] = [
    hud_look::PAPER,
    hud_look::MUTE,
    hud_look::DEATH,
    hud_look::MUTE,
    0xcbc9c7ff,
];
/// The light divider between the halves.
pub const DIVIDER: f32 = 4.;
/// The corners every panel cuts (`hud_look::slab`).
const CUT: f32 = 4.;

/// A number shown as text, formatted again only when it changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NumberView {
    value: Option<usize>,
    pub text: String,
}
impl NumberView {
    pub fn set(&mut self, value: usize) {
        if self.value != Some(value) {
            self.value = Some(value);
            self.text.clear();
            let _ = write!(self.text, "{value}");
        }
    }
    pub fn value(&self) -> Option<usize> {
        self.value
    }
}
/// The respawn count's text, kept until its key (alive, respawn) changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimerView {
    key: Option<(u8, usize)>,
    pub text: String,
}
impl TimerView {
    pub fn set(&mut self, key: (u8, usize), write: impl FnOnce(&mut String)) {
        if self.key != Some(key) {
            self.key = Some(key);
            self.text.clear();
            write(&mut self.text);
        }
    }
}
/// One run of the K/D/A: its bytes in the text, its left edge from the
/// K/D/A box's left edge and its width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Run {
    pub range: (usize, usize),
    pub x: f32,
    pub width: f32,
}
/// The K/D/A as five runs of one text ("12/3/24").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KdaView {
    key: Option<(usize, usize, usize)>,
    pub text: String,
    pub runs: [Run; 5],
}
impl KdaView {
    /// Lay out kills/deaths/assists right-aligned in the K/D/A box (so the
    /// gap to CS never changes, 1.7.7-dev7): each run's width from the
    /// font's advances, each run starting where the one before ends.
    pub fn set(&mut self, (k, d, a): (usize, usize, usize)) {
        if self.key == Some((k, d, a)) {
            return;
        }
        self.key = Some((k, d, a));
        self.text.clear();
        let mut ranges = [(0, 0); 5];
        for (i, range) in ranges.iter_mut().enumerate() {
            let start = self.text.len();
            let _ = match i {
                0 => write!(self.text, "{k}"),
                2 => write!(self.text, "{d}"),
                4 => write!(self.text, "{a}"),
                _ => write!(self.text, "/"),
            };
            *range = (start, self.text.len());
        }
        let widths = ranges.map(|(s, e)| crate::pixel_font::width(&self.text[s..e], KDA_SET));
        let total: f32 = widths.iter().sum();
        let mut x = KDA.1 as f32 - total;
        for ((run, range), width) in self.runs.iter_mut().zip(ranges).zip(widths) {
            *run = Run { range, x, width };
            x += width;
        }
    }
    pub fn run_text(&self, run: &Run) -> &str {
        &self.text[run.range.0..run.range.1]
    }
}
/// One item tile: shown (a slot of this athlete's inventory) and whether
/// it holds an item without an icon (the "?" mark).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TileView {
    pub shown: bool,
    pub unknown: bool,
}
/// One row: a player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowView {
    pub shown: bool,
    /// The athlete you control: the yellow frame, marker and lighter fill.
    pub mine: bool,
    /// The portrait frame's colour (the team's).
    pub frame: u32,
    /// The dark shade over the portrait while dead or unknown.
    pub shade: bool,
    /// While dead: how much of the respawn wait has passed (0..1), when its
    /// length is known; the shade lifts from the bottom by it.
    pub dead_fill: Option<f32>,
    pub timer: TimerView,
    pub level: NumberView,
    pub kda: KdaView,
    pub cs: NumberView,
    pub gold: NumberView,
    /// Every tile the panel has built, shown or not.
    pub tiles: Vec<TileView>,
}
/// One team's band.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BandView {
    /// The team's name as the game's header writes it ("Griffin #1").
    pub name: String,
    pub color: u32,
    /// Games won so far and the wins the series needs (0: no squares).
    pub wins: usize,
    pub need: usize,
}
/// The panel as its nodes held it.
#[derive(Debug, Default, PartialEq)]
pub struct TeamView {
    /// The root is shown this frame (Tab held, the panel built).
    pub shown: bool,
    /// The panel's width and height.
    pub size: (f32, f32),
    pub side_width: f32,
    pub row_height: f32,
    /// The gold column's left edge in a side.
    pub gold_x: f32,
    pub bands: [BandView; 2],
    pub rows: [[RowView; 5]; 2],
}
/// The panel's root corner on screen.
pub fn origin(view: &TeamView, ingame: Option<Rect>) -> (f32, f32) {
    anchored(ingame, view.size, (0.5, 0.5), (0.5, 0.5), ROOT_OFFSET)
}
/// A side's left edge in the panel.
pub fn side_x(side_width: f32, side: usize) -> f32 {
    side as f32 * (side_width + DIVIDER)
}
/// A rectangle whose outer corners on the panel's edge are cut like the
/// panel's (`left`, `right`: its left or right edge is the panel's; `top`,
/// `bottom`: likewise), as plain rectangles.
fn cut(list: &mut DrawList, (x, y, w, h): Rect, edges: (bool, bool, bool, bool), z: i32, c: u32) {
    let (left, right, top, bottom) = edges;
    let cut_top = top && (left || right);
    let cut_bottom = bottom && (left || right);
    // The middle, at full width.
    let (my, mh) = (
        y + if cut_top { CUT } else { 0. },
        h - if cut_top { CUT } else { 0. } - if cut_bottom { CUT } else { 0. },
    );
    list.rect((x, my, w, mh), z, 0., c);
    // The strips by the cut corners, short of the cut ends.
    let (sx, sw) = (
        x + if left { CUT } else { 0. },
        w - if left { CUT } else { 0. } - if right { CUT } else { 0. },
    );
    if cut_top {
        list.rect((sx, y, sw, CUT), z, 0., c);
    }
    if cut_bottom {
        list.rect((sx, y + h - CUT, sw, CUT), z, 0., c);
    }
}
/// The panel's commands (nothing while its root is hidden).
pub fn build(view: &TeamView, ingame: Option<Rect>, list: &mut DrawList) {
    if !view.shown {
        return;
    }
    let o = origin(view, ingame);
    let (w, h) = view.size;
    hud_look::slab(list, at(o, (0., 0., w, h)), 1598);
    list.rect(
        at(o, (view.side_width, 0., DIVIDER, h)),
        1601,
        0.,
        hud_look::INK,
    );
    for side in 0..2 {
        let s = (o.0 + side_x(view.side_width, side), o.1);
        band(view, side, s, list);
        for (lane, row) in view.rows[side].iter().enumerate() {
            if row.shown {
                let r = (s.0, s.1 + BAND_H as f32 + lane as f32 * view.row_height);
                self::row(view, side, lane, row, r, list);
            }
        }
    }
}
/// A team's band: its colour, the name (the logo is a node at its left)
/// and the series squares at its right.
fn band(view: &TeamView, side: usize, s: (f32, f32), list: &mut DrawList) {
    let b = &view.bands[side];
    let sw = view.side_width;
    cut(
        list,
        at(s, (0., 0., sw, BAND_H as f32)),
        (side == 0, side == 1, true, false),
        1601,
        b.color,
    );
    list.outlined_text(
        &b.name,
        at(
            s,
            (
                BAND_LOGO_END,
                0.,
                sw - BAND_LOGO_END - 16. - pips_width(b.need),
                BAND_H as f32,
            ),
        ),
        1604,
        TextStyle::medium(23., Align::Start),
        (0xffffffff, hud_look::INK),
    );
    for i in 0..b.need {
        let x = sw - 14. - (b.need - i) as f32 * PIP_STEP;
        let won = i < b.wins;
        list.rect(at(s, (x - 2., 12., 22., 22.)), 1602, 0., hud_look::INK);
        let fill = if won {
            hud_look::PAPER
        } else {
            (b.color & !255) | 0x59
        };
        list.rect(at(s, (x, 14., 18., 18.)), 1603, 0., fill);
    }
}
/// The logo's box at the band's left (its node, `team_status`), and where
/// the name starts after it.
pub const LOGO: Rect = (10., 4., 38., 38.);
const BAND_LOGO_END: f32 = 58.;
const PIP_STEP: f32 = 24.;
fn pips_width(need: usize) -> f32 {
    need as f32 * PIP_STEP
}
fn row(
    view: &TeamView,
    side: usize,
    lane: usize,
    row: &RowView,
    r: (f32, f32),
    list: &mut DrawList,
) {
    let (sw, rh) = (view.side_width, view.row_height);
    let last = lane == 4;
    list.rect(at(r, (0., 0., sw, 2.)), 1601, 0., hud_look::INK);
    if row.mine {
        let edges = (side == 0, side == 1, false, last);
        cut(
            list,
            at(r, (0., 2., sw, rh - 2.)),
            edges,
            1600,
            hud_look::EMPTY_TILE,
        );
        cut(
            list,
            at(r, (0., 2., 6., rh - 2.)),
            (side == 0, false, false, last),
            1602,
            hud_look::YELLOW,
        );
    }
    // The portrait's frame; the portrait (z 1605) is a node inside it.
    let p = at(r, PORTRAIT);
    let frame = if row.mine {
        hud_look::YELLOW
    } else {
        row.frame
    };
    list.rect(p, 1603, 0., frame);
    list.rect(
        (p.0 + 2., p.1 + 2., p.2 - 4., p.3 - 4.),
        1604,
        0.,
        crate::ui_theme::shade_rgba(5, 0xff),
    );
    if row.shade {
        let inner = (p.0 + 2., p.1 + 2., p.2 - 4., p.3 - 4.);
        let passed = row.dead_fill.unwrap_or(0.).clamp(0., 1.);
        let dark = (inner.3 * (1. - passed)).round();
        list.rect((inner.0, inner.1, inner.2, dark), 1606, 0., 0x0b0a09c7);
        if row.dead_fill.is_some() && dark > 0. {
            list.rect(
                (inner.0, inner.1 + dark - 1., inner.2, 2.),
                1606,
                0.,
                hud_look::DEATH,
            );
        }
    }
    list.outlined_text(
        &row.timer.text,
        p,
        1607,
        TextStyle::pixel(crate::pixel_font::Set::B, Align::Center),
        (0xffffffff, 0x000000ff),
    );
    // The level badge on the portrait's bottom right corner.
    if !row.level.text.is_empty() {
        let badge = (p.0 + p.2 - 18., p.1 + p.3 - 18., 20., 20.);
        list.rect(badge, 1606, 0., hud_look::INK);
        let inner = (badge.0 + 2., badge.1 + 2., 16., 16.);
        list.rect(inner, 1607, 0., hud_look::LEVEL);
        list.text(
            &row.level.text,
            (inner.0 - 2., inner.1, inner.2 + 4., inner.3),
            1607,
            TextStyle::pixel(crate::pixel_font::Set::Badge, Align::Center),
            0xffffffff,
        );
    }
    for (run, color) in row.kda.runs.iter().zip(KDA_COLORS) {
        // Left-aligned from the run's place; the box reaches the K/D/A
        // box's width so nothing could wrap.
        list.text(
            row.kda.run_text(run),
            at(r, (KDA.0 as f32 + run.x, 0., KDA.1 as f32, rh)),
            1604,
            TextStyle::pixel(KDA_SET, Align::Start),
            color,
        );
    }
    let cs = if row.cs.value() == Some(0) {
        hud_look::MUTE
    } else {
        hud_look::PAPER
    };
    list.text(
        &row.cs.text,
        at(r, (CS.0 as f32, 0., CS.1 as f32, rh)),
        1604,
        TextStyle::pixel(crate::pixel_font::Set::ThinB, Align::Center),
        cs,
    );
    list.text(
        &row.gold.text,
        at(r, (view.gold_x, 0., GOLD_W as f32, rh)),
        1604,
        TextStyle::pixel(crate::pixel_font::Set::ThinB, Align::End),
        hud_look::YELLOW,
    );
    for (i, tile) in row.tiles.iter().enumerate() {
        if !tile.shown {
            continue;
        }
        let (x, y) = tile_at(i, rh);
        let b = at(r, (x as f32, y as f32, 32., 32.));
        list.rect((b.0 - 1., b.1 - 1., 34., 34.), 1603, 0., hud_look::INK);
        list.rect(b, 1604, 0., hud_look::EMPTY_TILE);
        if tile.unknown {
            list.text(
                "?",
                b,
                1606,
                TextStyle::pixel(crate::pixel_font::Set::B, Align::Center),
                0xeeececff,
            );
        }
    }
}
/// A portrait's box on screen (pings.rs: the reply glyphs and targeting).
pub fn portrait_rect(view: &TeamView, ingame: Option<Rect>, side: usize, lane: usize) -> Rect {
    let o = origin(view, ingame);
    let row = (
        o.0 + side_x(view.side_width, side),
        o.1 + BAND_H as f32 + lane as f32 * view.row_height,
    );
    at(row, portrait(view.row_height))
}
/// The portrait's frame in a row (the image sits 2 px inside), centred in
/// the row's height.
pub const PORTRAIT: Rect = (14., 7., 48., 52.);
pub fn portrait(row_height: f32) -> Rect {
    let (x, _, w, h) = PORTRAIT;
    (x, ((row_height - h) / 2.).round(), w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw_list::Cmd;

    #[test]
    fn kda_runs_sit_side_by_side_ending_at_the_boxs_right_edge() {
        let mut kda = KdaView::default();
        for value in [(0, 0, 0), (12, 3, 24), (99, 99, 99), (1, 10, 100)] {
            kda.set(value);
            let pieces: Vec<_> = kda.runs.iter().map(|r| kda.run_text(r)).collect();
            let (k, d, a) = value;
            assert_eq!(
                pieces,
                [
                    k.to_string(),
                    "/".into(),
                    d.to_string(),
                    "/".into(),
                    a.to_string()
                ]
            );
            for pair in kda.runs.windows(2) {
                assert!((pair[0].x + pair[0].width - pair[1].x).abs() < 1e-3);
            }
            let last = kda.runs[4].x + kda.runs[4].width;
            assert!((last - KDA.1 as f32).abs() < 1e-3);
            if value != (99, 99, 99) && value != (1, 10, 100) {
                assert!(kda.runs[0].x >= 0., "{value:?} fits its box");
            }
        }
    }
    #[test]
    fn steady_values_keep_their_texts() {
        let mut kda = KdaView::default();
        kda.set((1, 2, 3));
        let (ptr, runs) = (kda.text.as_ptr(), kda.runs);
        kda.set((1, 2, 3));
        assert_eq!((kda.text.as_ptr(), kda.runs), (ptr, runs));
        let mut gold = NumberView::default();
        gold.set(999);
        let capacity = gold.text.capacity();
        gold.set(999);
        assert_eq!(gold.text, "999");
        assert_eq!(gold.text.capacity(), capacity);
    }
    fn view() -> TeamView {
        let mut v = TeamView {
            shown: true,
            size: (2. * 570. + DIVIDER, BAND_H as f32 + 5. * 66.),
            side_width: 570.,
            row_height: 66.,
            gold_x: 486.,
            ..Default::default()
        };
        for (side, band) in v.bands.iter_mut().enumerate() {
            band.name = ["NS RedForce #3", "Griffin #1"][side].into();
            band.color = [hud_look::BLUE, hud_look::RED][side];
            band.need = 2;
            band.wins = side;
        }
        for side in 0..2 {
            for row in &mut v.rows[side] {
                row.shown = true;
                row.level.set(9);
                row.kda.set((12, 3, 24));
                row.cs.set(0);
                row.gold.set(1240);
                row.tiles = vec![
                    TileView {
                        shown: true,
                        unknown: false
                    };
                    6
                ];
            }
        }
        v
    }
    fn rects(list: &DrawList) -> Vec<(Rect, i32, u32)> {
        list.commands()
            .iter()
            .filter_map(|c| match *c {
                Cmd::Rect { rect, z, color, .. } => Some((rect, z, color)),
                _ => None,
            })
            .collect()
    }
    #[test]
    fn nothing_coloured_crosses_the_panels_cut_corners() {
        let mut v = view();
        v.rows[0][4].mine = true;
        v.rows[1][4].mine = true;
        let mut list = DrawList::default();
        build(&v, None, &mut list);
        let o = origin(&v, None);
        let (w, h) = v.size;
        // The four corner squares the panel's fill leaves empty.
        let corners = [
            (o.0, o.1),
            (o.0 + w - CUT, o.1),
            (o.0, o.1 + h - CUT),
            (o.0 + w - CUT, o.1 + h - CUT),
        ];
        for ((x, y, rw, rh), z, _) in rects(&list) {
            if z < 1600 {
                continue; // The panel's own shadow, edge and fill.
            }
            for (cx, cy) in corners {
                let overlaps = x < cx + CUT && x + rw > cx && y < cy + CUT && y + rh > cy;
                assert!(
                    !overlaps,
                    "{:?} crosses the corner at {:?}",
                    (x, y, rw, rh),
                    (cx, cy)
                );
            }
        }
    }
    #[test]
    fn cs_sits_midway_between_the_kda_and_the_items_and_the_squares_show_the_series() {
        let gap_left = CS.0 - (KDA.0 + KDA.1);
        let gap_right = tile_at(0, 66.).0 - (CS.0 + CS.1);
        assert_eq!(gap_left, gap_right);
        let mut list = DrawList::default();
        build(&view(), None, &mut list);
        let squares: Vec<_> = rects(&list)
            .into_iter()
            .filter(|(r, z, _)| *z == 1603 && r.2 == 18.)
            .collect();
        assert_eq!(squares.len(), 4);
        // Blue has won none, red one: one light square on the right half.
        assert_eq!(
            squares
                .iter()
                .filter(|(_, _, c)| *c == hud_look::PAPER)
                .count(),
            1
        );
        // A portrait is centred in its row.
        assert_eq!(portrait(66.).1, 7.);
    }
    #[test]
    fn a_hidden_panel_draws_nothing() {
        let mut v = view();
        v.shown = false;
        let mut list = DrawList::default();
        build(&v, None, &mut list);
        assert!(list.is_empty());
    }
}
