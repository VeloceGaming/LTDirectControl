//! The HUD strip's draw list (1.6.0-perf-dev3).
//!
//! `HudView` holds what the strip's drawn elements show, field by field as
//! their nodes held it: `player_hud.rs` sets a field exactly where it used
//! to write the node, and a field it does not set this frame keeps its last
//! value, as a node kept its last write (the defaults are the old
//! template's). [`build`] turns the view into commands, in the old
//! template's node order, at the old nodes' z values.
//!
//! What stays in the tree under the strip's root: the skill icons and their
//! PNG twins, the item icons, the next purchase's icon (all sprite-sheet
//! images), their containers (`skill{i}`, `item{i}`, `next`: same place and
//! visibility, nothing drawn), the purchase coin and check (their tint
//! breathes, A1) and the tooltip (wrapped, scrolled, rich text).
use crate::draw_list::{anchored, at, Align, DrawList, Rect, TextStyle};
use crate::drawn_glyphs::asset;
use crate::hud_look;
use crate::key_cap::KeyText;

/// The strip's root: 1920 x 146, bottom-centred in `ingame`. Since
/// 1.7.7-dev3 nothing fills it: the HUD is panels ("islands", `hud_look`)
/// placed in it, and everything between them is battlefield.
pub const ROOT: (f32, f32) = (1920., 146.);
/// The root's top in the 1080-high screen: the top right panel is placed
/// from it.
const ROOT_TOP: f32 = 1080. - ROOT.1;
/// The bottom-centre island at three item columns (it grows right by a
/// column for every two items past six): skills, items and the next
/// purchase over the level and health row.
pub const ISLAND: Rect = (722., 4., 476., 132.);
pub const SKILL_X: f32 = 734.;
pub const SKILL_Y: f32 = 14.;
pub const SKILL_STEP: f32 = 88.;
/// The first item tile; tiles are 36 px, 40 px apart across, 42 down.
pub const ITEMS: (f32, f32) = (1002., 14.);
pub const ITEM_STEP: (f32, f32) = (40., 42.);
/// The next purchase's column (56 px wide) at three item columns: its tile
/// centred at the top, the coin and gold under it.
const NEXT_COLUMN: f32 = 1130.;
/// The level block and the health bar's row.
pub const HEALTH_Y: f32 = 102.;
const LEVEL_X: f32 = 734.;
const HEALTH_X: f32 = 762.;
/// Why a skill did not cast, shown as a small chip in its tile's top
/// right corner for 1.4 s (1.7.9-dev9; it replaced the grey banner above
/// the island; design `design/hud/plates-locked/LOCKED.md`, local). None
/// while cooling down: the tile already counts down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chip {
    pub slot: usize,
    pub kind: ChipKind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipKind {
    /// Not learned yet: the level it needs (1, 3 or 5).
    Level(u8),
    /// The game's data for the skill is not ready (rare).
    NotReady,
    /// It needs an ally under crowd control (rare).
    NeedsAlly,
}
/// The chip's width.
pub fn chip_width(kind: ChipKind) -> f32 {
    match kind {
        ChipKind::Level(_) => 6. + 12. + 4. + 14. + 6.,
        ChipKind::NotReady => 6. + 14. + 6.,
        ChipKind::NeedsAlly => 6. + 12. + 6. + 12. + 6.,
    }
}
/// The chip on its tile, in the strip's units.
pub fn chip_rect(c: Chip) -> Rect {
    let w = chip_width(c.kind);
    (
        SKILL_X + SKILL_STEP * c.slot as f32 + 80. - w - 4.,
        SKILL_Y + 4.,
        w,
        22.,
    )
}
const CHIP_Z: i32 = 1010;
fn chip(list: &mut DrawList, o: (f32, f32), c: Chip) {
    let (x, y, w, h) = at(o, chip_rect(c));
    list.rect((x + 2., y + 2., w, h), CHIP_Z, 0., crate::hud_look::INK);
    list.rect((x, y, w, h), CHIP_Z + 1, 0., 0x1c1a18ff);
    list.rect((x, y, w, 2.), CHIP_Z + 2, 0., 0xdc3c28ff);
    let sprite = |list: &mut DrawList, name: &'static str, at: (f32, f32)| {
        list.sprite(name, at, CHIP_Z + 2, true);
    };
    match c.kind {
        ChipKind::Level(level) => {
            sprite(
                list,
                "asset/lt_direct_control/ui/chip_lock",
                (x + 6., y + 6.),
            );
            // The level badge, the purple of the level block.
            let (bx, by) = (x + 22., y + 4.);
            list.rect((bx, by, 14., 14.), CHIP_Z + 2, 0., 0xb66bffff);
            list.rect((bx, by, 14., 2.), CHIP_Z + 3, 0., 0xd6a6ffff);
            list.rect((bx, by + 12., 14., 2.), CHIP_Z + 3, 0., 0x7a3eb8ff);
            list.text_fmt(
                format_args!("{level}"),
                (bx, by, 14., 14.),
                CHIP_Z + 4,
                TextStyle::numeric(11., Align::Center),
                crate::hud_look::PAPER,
            );
        }
        ChipKind::NotReady => {
            sprite(
                list,
                "asset/lt_direct_control/ui/chip_hourglass",
                (x + 6., y + 4.),
            );
        }
        ChipKind::NeedsAlly => {
            sprite(
                list,
                "asset/lt_direct_control/ui/chip_ally",
                (x + 6., y + 5.),
            );
            list.rect((x + 20., y + 10., 2., 2.), CHIP_Z + 2, 0., 0xa8a49eff);
            sprite(
                list,
                "asset/lt_direct_control/ui/chip_shackle",
                (x + 24., y + 5.),
            );
        }
    }
}
/// The top right panel: K/D/A and minions, above the input delay.
pub const TOP_RIGHT: Rect = (1700., 12., 212., 38.);
/// How far the panels travel when the HUD slides in or out.
const SLIDE_DOWN: f32 = 160.;
const SLIDE_RIGHT: f32 = 240.;
/// Item columns for `count` tiles: three, more past six items.
pub fn item_columns(count: usize) -> usize {
    count.div_ceil(2).max(3)
}
/// The island's width past three item columns.
fn extra(columns: usize) -> f32 {
    40. * columns.saturating_sub(3) as f32
}
/// The island for `columns` item columns.
pub fn island(columns: usize) -> Rect {
    let (x, y, w, h) = ISLAND;
    (x, y, w + extra(columns), h)
}
/// Item tile `index` of `count` (its corner in the root).
pub fn item_slot(count: usize, index: usize) -> (f32, f32) {
    let columns = item_columns(count);
    (
        ITEMS.0 + ITEM_STEP.0 * (index % columns) as f32,
        ITEMS.1 + ITEM_STEP.1 * (index / columns) as f32,
    )
}
/// The next purchase's tile corner for `columns` item columns.
pub fn next_tile(columns: usize) -> (f32, f32) {
    (NEXT_COLUMN + extra(columns) + 10., ITEMS.1)
}
/// The shop button: the next purchase's column, tile and gold.
pub fn shop_hit(columns: usize) -> Rect {
    // With a few px of room around the coin and the gold (1.7.7-dev7).
    (NEXT_COLUMN + extra(columns) - 8., 6., 74., 88.)
}
/// The health bar (x, width) for `columns` item columns.
pub fn health_bar(columns: usize) -> (f32, f32) {
    let (x, _, w, _) = island(columns);
    (HEALTH_X, x + w - 12. - HEALTH_X)
}
pub const DENIED_BANDS: usize = 10;
pub const CHARGE_MARKS: usize = 6;
pub const HEALTH_TICKS: usize = 32;
pub const CHARGE_MARK: (f32, f32, f32) = (64., 10., 8.);

/// A label: shown, its text and its colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub shown: bool,
    pub text: String,
    pub color: u32,
}
impl Label {
    fn new(color: u32) -> Self {
        Self {
            shown: true,
            text: String::new(),
            color,
        }
    }
    /// Set the text without allocating once the label has held as much.
    pub fn set(&mut self, text: &str) {
        if self.text != text {
            self.text.clear();
            self.text.push_str(text);
        }
    }
    /// Set the text from a format (`label.put(format_args!(...))`).
    pub fn put(&mut self, args: std::fmt::Arguments<'_>) {
        use std::fmt::Write;
        self.text.clear();
        let _ = self.text.write_fmt(args);
    }
}
/// A box that moves or recolours: shown, y and colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub shown: bool,
    pub y: f32,
    pub color: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChargeMark {
    pub shown: bool,
    pub x: f32,
    pub fill: u32,
}
/// One skill slot's drawn parts (its icon images stay in the tree).
#[derive(Clone, Debug, PartialEq)]
pub struct SkillView {
    /// The slot's box, shown while you play (`skill{i}` stays in the tree
    /// as the icons' container with this visibility).
    pub shown: bool,
    pub border: u32,
    /// The inset of the dark background (2 px inside a yellow border).
    pub inset: f32,
    /// The cooldown shade: shown, height, colour.
    pub shade: (bool, f32, u32),
    pub drain_edge: Bar,
    /// A3: the drain edge's comet.
    pub comet: Bar,
    pub keycap: u32,
    pub cooldown: Label,
    pub uses: Label,
    /// The denied or ready rings: shown, then each band's colour.
    pub glow: (bool, [u32; DENIED_BANDS]),
    pub charges: [ChargeMark; CHARGE_MARKS],
    pub lock: bool,
}
impl Default for SkillView {
    fn default() -> Self {
        Self {
            shown: true,
            border: crate::ui_theme::tone(0x4b4a49ff),
            inset: 1.,
            shade: (false, 78., 0x0a0908cc),
            drain_edge: Bar {
                shown: false,
                y: 1.,
                color: 0xffffffff,
            },
            comet: Bar {
                shown: false,
                y: 1.,
                color: 0xffffff99,
            },
            keycap: 0xeeececff,
            cooldown: Label::new(0xffffffff),
            uses: Label::new(0xfdee00ff),
            glow: (false, [0x8f162400; DENIED_BANDS]),
            charges: [ChargeMark {
                shown: false,
                x: 0.,
                fill: 0x141311ff,
            }; CHARGE_MARKS],
            lock: true,
        }
    }
}
/// An inventory tile's drawn parts (its container and icon stay).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemView {
    pub shown: bool,
    pub x: f32,
    pub y: f32,
    pub border: u32,
    pub background: u32,
    pub unknown: bool,
}
impl Default for ItemView {
    fn default() -> Self {
        Self {
            shown: false,
            x: 0.,
            y: 100.,
            border: crate::ui_theme::tone(0x4b4a49ff),
            background: crate::ui_theme::shade_rgba(5, 0xff),
            unknown: false,
        }
    }
}
/// The next purchase tile's drawn parts (its container and icon stay).
#[derive(Clone, Debug, PartialEq)]
pub struct NextView {
    pub shown: bool,
    pub border: u32,
    pub background: u32,
    /// The progress bar's fill, in percent.
    pub progress: f32,
    /// The 16 gap strips that dash the border while not affordable.
    pub gaps: bool,
}
/// Everything the strip draws, as its nodes held it.
#[derive(Clone, Debug, PartialEq)]
pub struct HudView {
    /// The strip's root is shown (nothing draws otherwise).
    pub shown: bool,
    /// `combat` (no look; its rectangle blocks battlefield clicks).
    pub combat: bool,
    /// Item columns (`item_columns`), as the inventory has them.
    pub columns: usize,
    /// How far in the panels are (0 away, 1 in place: `hud_look::Presence`).
    pub slide: f32,
    pub kda_icon: bool,
    pub cs_icon: bool,
    pub kills: Label,
    pub slash: [Label; 2],
    pub deaths: Label,
    pub assists: Label,
    pub cs: Label,
    pub level: Label,
    /// The health bar: shown, then the trail and fill (width %, colour).
    pub health: (bool, (f32, u32), (f32, u32)),
    /// How far into the level the athlete is (0..1), when known: the
    /// experience strip under the health (`hud_exp`).
    pub exp: Option<f32>,
    /// Each tick's x and whether it marks a thousand, when shown.
    pub ticks: [Option<(f32, bool)>; HEALTH_TICKS],
    pub hp_current: Label,
    pub hp_max: Label,
    pub hourglass: bool,
    pub respawn: Label,
    pub skills: [SkillView; 3],
    pub items: Vec<ItemView>,
    pub next: NextView,
    pub next_unavailable: bool,
    /// The coin beside the gold: shown, tint.
    pub coin: (bool, u32),
    pub gold: Label,
    /// The shop button's hover tint: shown, colour.
    pub shop_hit: (bool, u32),
    pub shop_key: bool,
    pub purchase: Label,
    pub recall_key: bool,
    pub recall_icon: bool,
    /// A2: the recall line shown, and its two notches' x.
    pub recall: (bool, [f32; 2]),
    /// B6: each skill slot's death veil (shown, colour).
    pub veils: [(bool, u32); 3],
    /// D1: the stats hairline's width, when shown.
    pub hairline: Option<f32>,
    /// Why the last skill press did not cast (1.7.9-dev9).
    pub chip: Option<Chip>,
    /// The keys the caps name, as bound now (1.6.0-dev4).
    pub keys: HudKeys,
}
/// The strip's key caps: shop, recall and the three skills.
#[derive(Clone, Debug, PartialEq)]
pub struct HudKeys {
    pub shop: KeyText,
    pub recall: KeyText,
    pub skills: [KeyText; 3],
}
impl Default for HudKeys {
    fn default() -> Self {
        Self {
            shop: KeyText::new("shop"),
            recall: KeyText::new("recall"),
            skills: ["q", "w", "r"].map(KeyText::new),
        }
    }
}
impl HudKeys {
    /// Follow the bindings in `values` (every frame; text rebuilt on a change).
    pub fn follow(&mut self, values: &crate::settings::Values) {
        self.shop.follow(values, "shop");
        self.recall.follow(values, "recall");
        for (k, key) in self.skills.iter_mut().zip(["q", "w", "r"]) {
            k.follow(values, key);
        }
    }
}
/// The shop and recall caps: 18 x 20 at P and B, 12 px text.
pub const SMALL_CAP: (f32, f32) = (18., 12.);
/// The skill caps: 22 x 22 at Q, W and R, 14 px text.
pub const SKILL_CAP: (f32, f32) = (22., 14.);
/// A shop or recall cap's width for its key (wider keys grow it).
pub fn small_cap(key: &KeyText) -> f32 {
    crate::key_cap::width(key.text(), SMALL_CAP.0, SMALL_CAP.1, "B")
}
/// The shop cap's x and width: on the next purchase's top right corner
/// (shown once its price is covered), a wider key growing left.
pub fn shop_cap(key: &KeyText, columns: usize) -> (f32, f32) {
    let w = small_cap(key);
    let (x, _) = next_tile(columns);
    (x + 36. + 6. - w, w)
}
/// The widest a skill cap gets: its 80 px slot less the cap's 3 px inset
/// on both sides (1.6.0-dev5); a wider text overflows the cap.
const SKILL_CAP_MAX: f32 = 80. - 2. * 3.;
/// A skill cap's width for its key (W is the widest default letter); it
/// grows right inside its slot.
pub fn skill_cap(key: &KeyText) -> f32 {
    crate::key_cap::width(key.text(), SKILL_CAP.0, SKILL_CAP.1, "W").min(SKILL_CAP_MAX)
}
impl Default for HudView {
    fn default() -> Self {
        let white = 0xffffffff;
        Self {
            shown: false,
            combat: true,
            columns: 3,
            slide: 1.,
            exp: None,
            kda_icon: true,
            cs_icon: true,
            kills: Label::new(white),
            slash: [Label::new(0x989694ff), Label::new(0x989694ff)],
            deaths: Label::new(0xff642eff),
            assists: Label::new(white),
            cs: Label::new(white),
            level: Label::new(white),
            health: (true, (0., 0xefe6cfff), (0., 0x2e7d46ff)),
            ticks: [None; HEALTH_TICKS],
            hp_current: Label::new(white),
            hp_max: Label::new(white),
            hourglass: true,
            respawn: Label::new(white),
            skills: Default::default(),
            items: Vec::new(),
            next: NextView {
                shown: true,
                border: 0x989694ff,
                background: 0x141311ff,
                progress: 0.,
                gaps: true,
            },
            next_unavailable: true,
            coin: (true, 0xeeececff),
            gold: Label::new(0xfdee00ff),
            shop_hit: (true, 0x00000000),
            shop_key: true,
            purchase: Label::new(0xcbc9c7ff),
            recall_key: true,
            recall_icon: true,
            recall: (false, [702., 702.]),
            veils: [(false, 0); 3],
            hairline: None,
            chip: None,
            keys: HudKeys::default(),
        }
    }
}
impl HudView {
    /// A new build of the strip: every element as the template made it,
    /// with `items` tiles.
    pub fn reset(&mut self, items: usize) {
        *self = Self {
            items: vec![ItemView::default(); items],
            ..Self::default()
        };
    }
    /// The elements shown with the strip while you play (the old
    /// `SHOWN_WHILE_PLAYING` nodes); the purchase line and the next tile
    /// not while Manual shopping has nothing queued (`blank`).
    pub fn shown_while_playing(&mut self, playing: bool, blank: bool) {
        self.combat = playing;
        self.kda_icon = playing;
        self.cs_icon = playing;
        let [slash1, slash2] = &mut self.slash;
        for label in [
            &mut self.kills,
            &mut self.deaths,
            &mut self.assists,
            slash1,
            slash2,
            &mut self.cs,
            &mut self.level,
            &mut self.gold,
        ] {
            label.shown = playing;
        }
        self.health.0 = playing;
        self.coin.0 = playing;
        self.next.shown = playing && !blank;
        self.purchase.shown = playing && !blank;
        for skill in &mut self.skills {
            skill.shown = playing;
        }
        self.recall_key = playing;
        self.recall_icon = playing;
        self.shop_hit.0 = playing;
        self.shop_key = playing;
    }
    /// The elements hidden while the strip shows without your athlete (the
    /// old `HIDDEN_WHILE_WATCHING` nodes).
    pub fn hidden_while_watching(&mut self) {
        self.chip = None;
        self.respawn.shown = false;
        self.hourglass = false;
        self.hp_current.shown = false;
        self.hp_max.shown = false;
        self.next_unavailable = false;
    }
    /// Inventory tiles `0..count` exist (new ones as the template makes them).
    pub fn grow_items(&mut self, count: usize) {
        if self.items.len() < count {
            self.items.resize(count, ItemView::default());
        }
    }
}
/// The strip root's corner on screen.
pub fn origin(ingame: Option<Rect>) -> (f32, f32) {
    anchored(ingame, ROOT, (0.5, 1.), (0.5, 1.), (0., 0.))
}
/// A strip rectangle on screen.
pub fn screen(ingame: Option<Rect>, r: Rect) -> Rect {
    at(origin(ingame), r)
}
const fn numeric(size: f32, align: Align) -> TextStyle {
    TextStyle::numeric(size, align)
}
fn label(list: &mut DrawList, l: &Label, rect: Rect, z: i32, style: TextStyle) {
    if l.shown {
        list.text(&l.text, rect, z, style, l.color);
    }
}
fn outlined(list: &mut DrawList, l: &Label, rect: Rect, style: TextStyle) {
    if l.shown && !l.text.is_empty() {
        list.outlined_text(&l.text, rect, 1005, style, (l.color, 0x0e0d0cff));
    }
}
/// A glyph image at its node's place, size and tint.
fn glyph(
    list: &mut DrawList,
    o: (f32, f32),
    name: &str,
    (x, y, size): (f32, f32, u32),
    z: i32,
    tint: u32,
) {
    match asset(name, size, tint) {
        Some(a) => list.sprite(a, (o.0 + x, o.1 + y), z, false),
        None => debug_assert!(false, "no baked glyph {name} {size} {tint:08x}"),
    }
}
/// A key cap with its key (shop, recall) at `x` and width `w` (from
/// `shop_cap` or `recall_cap`); none while the action is unbound.
/// At z `z` (its text one above).
fn key_cap(list: &mut DrawList, o: (f32, f32), (x, w, y): (f32, f32, f32), key: &KeyText, z: i32) {
    if key.text().is_empty() {
        return;
    }
    let rect = at(o, (x, y, w, 20.));
    list.rect(rect, z, 2., 0xeeececff);
    list.text(
        key.text(),
        rect,
        z + 1,
        numeric(SMALL_CAP.1, Align::Center),
        0x393939ff,
    );
}
/// One skill slot (its icons are tree nodes at z 1003): an ink frame, or
/// a light one while ready (`player_hud` sets `border`).
fn skill(list: &mut DrawList, o: (f32, f32), key: &KeyText, s: &SkillView) {
    if !s.shown {
        return;
    }
    let bg = crate::ui_theme::shade_rgba(5, 0xff);
    list.rect(at(o, (-2., -2., 84., 84.)), 1001, 0., s.border);
    let inset = s.inset - 1.;
    list.rect(
        at(o, (inset, inset, 80. - 2. * inset, 80. - 2. * inset)),
        1002,
        0.,
        bg,
    );
    let (shade, height, shade_color) = s.shade;
    if shade {
        list.rect(at(o, (0., 0., 80., height)), 1004, 0., shade_color);
    }
    if s.drain_edge.shown {
        list.rect(
            at(o, (0., s.drain_edge.y, 80., 2.)),
            1005,
            0.,
            s.drain_edge.color,
        );
    }
    // The cap grows right for a key wider than its default letter, up to
    // its slot's inset (`skill_cap`).
    let cap = at(o, (3., 3., skill_cap(key), 22.));
    if !key.text().is_empty() {
        list.rect(cap, 1005, 0., s.keycap);
    }
    label(
        list,
        &s.cooldown,
        at(o, (2., 25., 76., 34.)),
        1005,
        numeric(30., Align::Center),
    );
    if s.comet.shown {
        list.rect(at(o, (0., s.comet.y, 80., 2.)), 1005, 0., s.comet.color);
    }
    label(
        list,
        &s.uses,
        at(o, (4., 61., 72., 18.)),
        1005,
        numeric(15., Align::Center),
    );
    if s.glow.0 {
        for (band, color) in s.glow.1.iter().enumerate() {
            let inset = 1. + band as f32;
            let size = 78. - 2. * band as f32;
            for r in [
                (inset, inset, size, 1.),
                (inset, inset + size - 1., size, 1.),
                (inset, inset + 1., 1., size - 2.),
                (inset + size - 1., inset + 1., 1., size - 2.),
            ] {
                list.rect(at(o, r), 1007, 0., *color);
            }
        }
    }
    let (y, w, h) = CHARGE_MARK;
    for mark in &s.charges {
        if mark.shown {
            list.rect(at(o, (mark.x, y, w, h)), 1008, 0., hud_look::INK);
            list.rect(
                at(o, (mark.x + 1., y + 1., w - 2., h - 2.)),
                1009,
                0.,
                mark.fill,
            );
        }
    }
    if s.lock {
        glyph(list, o, "lock", (28., 28., 24), 1005, 0xffffffff);
    }
    list.text(
        key.text(),
        cap,
        1006,
        numeric(SKILL_CAP.1, Align::Center),
        hud_look::INK,
    );
}
/// An inventory tile (its icon is a tree node at z 1003) in its ink frame.
fn item(list: &mut DrawList, o: (f32, f32), t: &ItemView) {
    if !t.shown {
        return;
    }
    let o = (o.0 + t.x, o.1 + t.y);
    list.rect(at(o, (0., 0., 36., 36.)), 1001, 0., t.border);
    list.rect(at(o, (2., 2., 32., 32.)), 1002, 0., t.background);
    if t.unknown {
        list.text(
            "?",
            at(o, (0., 0., 36., 36.)),
            1005,
            TextStyle::medium(16., Align::Center),
            0xffffffff,
        );
    }
}
/// The next purchase: dark until its price is covered, the covered share
/// lit from the bottom up (the skills' "fills from the bottom" rule), and
/// a yellow frame once it is affordable.
fn next(list: &mut DrawList, o: (f32, f32), columns: usize, n: &NextView) {
    if !n.shown {
        return;
    }
    let (nx, ny) = next_tile(columns);
    let o = (o.0 + nx, o.1 + ny);
    list.rect(at(o, (0., 0., 36., 36.)), 1001, 0., n.border);
    list.rect(at(o, (2., 2., 32., 32.)), 1002, 0., n.background);
    let covered = (n.progress / 100.).clamp(0., 1.);
    if covered < 1. {
        let dark = (32. * (1. - covered)).round();
        list.rect(at(o, (2., 2., 32., dark)), 1004, 0., 0x0b0a099e);
        list.rect(
            at(o, (2., 2. + dark - 1., 32., 2.)),
            1005,
            0.,
            hud_look::YELLOW,
        );
    }
}
/// The health row: the level block, then health in two tones over the
/// lost part, a tick each 100 (thicker each 1,000), and the numbers.
fn health_row(list: &mut DrawList, o: (f32, f32), v: &HudView) {
    let (x, w) = health_bar(v.columns);
    let y = HEALTH_Y;
    if !v.health.0 {
        return;
    }
    list.rect(
        at(o, (LEVEL_X - 2., y - 2., 28., 28.)),
        1001,
        0.,
        hud_look::INK,
    );
    list.rect(at(o, (LEVEL_X, y, 24., 24.)), 1002, 0., hud_look::LEVEL);
    label(
        list,
        &v.level,
        at(o, (LEVEL_X, y, 24., 24.)),
        1005,
        numeric(20., Align::Center),
    );
    let (_, (trail, trail_color), (fill, _)) = v.health;
    list.rect(
        at(o, (x - 2., y - 2., w + 4., 28.)),
        1001,
        0.,
        hud_look::INK,
    );
    // With the experience strip: health 18 px, a 2 px gap, the strip 4 px.
    let hh = if v.exp.is_some() { 18. } else { 24. };
    list.rect(at(o, (x, y, w, hh)), 1002, 0., hud_look::HURT);
    list.rect(at(o, (x, y, w * trail / 100., hh)), 1002, 0., trail_color);
    let (top, bottom) = if fill <= 30. {
        hud_look::HEALTH_LOW
    } else {
        hud_look::HEALTH
    };
    list.rect(at(o, (x, y, w * fill / 100., hh / 2.)), 1003, 0., top);
    list.rect(
        at(o, (x, y + hh / 2., w * fill / 100., hh / 2.)),
        1003,
        0.,
        bottom,
    );
    for (tx, thousand) in v.ticks.iter().flatten() {
        let (tx, tw, th) = if *thousand {
            (x + tx - 1., 3., hh)
        } else {
            (x + tx - 0.5, 2., (hh * 0.7).round())
        };
        list.rect(at(o, (tx, y, tw, th)), 1004, 0., 0x0b0a09bf);
    }
    if let Some(exp) = v.exp {
        list.rect(at(o, (x, y + 20., w, 4.)), 1002, 0., hud_look::EXP_TRACK);
        list.rect(
            at(o, (x, y + 20., w * exp.clamp(0., 1.), 4.)),
            1003,
            0.,
            hud_look::LEVEL,
        );
    }
    let middle = x + w / 2.;
    outlined(
        list,
        &v.hp_current,
        at(o, (x, y, w / 2. + 4., hh)),
        numeric(19., Align::End),
    );
    outlined(
        list,
        &v.hp_max,
        at(o, (middle + 6., y + 1., w / 2. - 6., hh - 1.)),
        numeric(13., Align::Start),
    );
    if v.hourglass {
        glyph(
            list,
            o,
            "ef_skull",
            (middle - 26., y + 1., 22),
            1005,
            0xeeececff,
        );
    }
    label(
        list,
        &v.respawn,
        at(o, (middle, y, 40., 24.)),
        1005,
        numeric(22., Align::Center),
    );
}
/// The top right panel: K/D/A, then minions.
fn top_right(list: &mut DrawList, o: (f32, f32), v: &HudView) {
    if !v.kda_icon {
        return;
    }
    let (px, py, pw, ph) = TOP_RIGHT;
    let top = (o.0, o.1 - ROOT_TOP);
    hud_look::slab(list, at(top, TOP_RIGHT), 1000);
    glyph(
        list,
        top,
        "ef_swords",
        (px + 10., py + 6., 26),
        1003,
        0xeeececff,
    );
    let row = |x: f32, w: f32| at(top, (x, py, w, ph));
    let style = numeric(22., Align::Start);
    label(list, &v.kills, row(px + 42., 26.), 1005, style);
    label(list, &v.slash[0], row(px + 68., 10.), 1005, style);
    label(list, &v.deaths, row(px + 78., 26.), 1005, style);
    label(list, &v.slash[1], row(px + 104., 10.), 1005, style);
    label(list, &v.assists, row(px + 114., 26.), 1005, style);
    if v.cs_icon {
        glyph(
            list,
            top,
            "hud_minion",
            (px + 144., py + 6., 26),
            1003,
            0xffffffff,
        );
    }
    label(list, &v.cs, row(px + 172., pw - 174.), 1005, style);
    if let Some(width) = v.hairline {
        list.rect(
            at(top, (px, py + ph - 3., width.min(pw), 2.)),
            1004,
            0.,
            hud_look::YELLOW,
        );
    }
}
/// The strip's commands for one frame (none while its root is hidden).
pub fn build(v: &HudView, ingame: Option<Rect>, list: &mut DrawList) {
    list.clear();
    if !v.shown {
        return;
    }
    let o = origin(ingame);
    if v.combat {
        hud_look::slab(list, at(o, island(v.columns)), 998);
    }
    health_row(list, o, v);
    for (i, (s, key)) in v.skills.iter().zip(&v.keys.skills).enumerate() {
        let slot = (o.0 + SKILL_X + SKILL_STEP * i as f32, o.1 + SKILL_Y);
        skill(list, slot, key, s);
    }
    for t in &v.items {
        item(list, o, t);
    }
    next(list, o, v.columns, &v.next);
    let (nx, ny) = next_tile(v.columns);
    if v.next_unavailable {
        glyph(
            list,
            o,
            "ef_unavailable",
            (nx + 8., ny + 8., 20),
            1004,
            0xeeececff,
        );
    }
    if v.coin.0 {
        glyph(list, o, "ef_coin", (nx - 12., ny + 47., 17), 1003, v.coin.1);
    }
    // The gold never wraps: a wide number gets a smaller size (1.7.7-dev6).
    if v.gold.shown {
        let size = gold_size(&v.gold.text);
        list.text(
            &v.gold.text,
            at(o, (nx + 7., ny + 40., GOLD_W, 30.)),
            1005,
            numeric(size, Align::Start),
            v.gold.color,
        );
    }
    if v.shop_hit.0 {
        list.rect(at(o, shop_hit(v.columns)), 1000, 0., v.shop_hit.1);
    }
    if v.shop_key && v.next.shown && v.next.progress >= 100. {
        let (x, w) = shop_cap(&v.keys.shop, v.columns);
        key_cap(list, o, (x, w, ny - 8.), &v.keys.shop, 1006);
    }
    // Recall is not drawn since 1.7.7-dev6 (its key still works).
    for (i, (shown, color)) in v.veils.iter().enumerate() {
        if *shown {
            let x = SKILL_X + SKILL_STEP * i as f32;
            list.rect(
                at(o, (x, SKILL_Y, 80., 80.)),
                crate::hud_motion_pass::B6_Z,
                0.,
                *color,
            );
        }
    }
    if let Some(c) = v.chip {
        chip(list, o, c);
    }
    let away = 1. - v.slide.clamp(0., 1.);
    list.shift_from(0, (0., slide_offset(v.slide)));
    let start = list.len();
    top_right(list, o, v);
    list.shift_from(start, ((SLIDE_RIGHT * away).round(), 0.));
}
/// The gold number's box, from the coin to the island's right edge.
const GOLD_W: f32 = 50.;
/// The gold's size: 21, smaller for a number too wide for its box.
pub fn gold_size(text: &str) -> f32 {
    let mut size: f32 = 21.;
    while size > 14. && crate::hud_style::width(text, size) > GOLD_W - 2. {
        size -= 1.;
    }
    size
}
/// How far down the bottom panels are this frame (the strip root's y,
/// which carries the tree's icons with the drawn tiles).
pub fn slide_offset(slide: f32) -> f32 {
    (SLIDE_DOWN * (1. - slide.clamp(0., 1.))).round()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw_list::Cmd;
    const TOP: f32 = 934.;
    fn rects(v: &HudView, z: i32) -> Vec<(Rect, u32)> {
        let mut list = DrawList::default();
        build(v, None, &mut list);
        list.commands()
            .iter()
            .filter_map(|c| match *c {
                Cmd::Rect {
                    rect, z: cz, color, ..
                } if cz == z => Some((rect, color)),
                _ => None,
            })
            .collect()
    }
    /// The texts drawn at z `z`, with their boxes.
    fn texts(v: &HudView, z: i32) -> Vec<(String, Rect)> {
        let mut list = DrawList::default();
        build(v, None, &mut list);
        list.commands()
            .iter()
            .filter_map(|c| match *c {
                Cmd::Text {
                    rect, z: cz, text, ..
                } if cz == z => Some((list.text_of(text).to_owned(), rect)),
                _ => None,
            })
            .collect()
    }
    fn shown() -> HudView {
        HudView {
            shown: true,
            ..Default::default()
        }
    }
    fn inside((x, y, w, h): Rect, (ix, iy, iw, ih): Rect) -> bool {
        x >= ix && y >= iy && x + w <= ix + iw && y + h <= iy + ih
    }
    #[test]
    fn the_island_holds_skills_items_next_purchase_and_health() {
        for count in [4, 6] {
            let columns = item_columns(count);
            assert_eq!(columns, 3);
            let island = island(columns);
            // Centred under the battlefield, clear of the screen's bottom.
            assert_eq!(island.0 + island.2 / 2., 960.);
            assert!(island.1 + island.3 + 6. <= ROOT.1);
            for i in 0..3 {
                let x = SKILL_X + SKILL_STEP * i as f32;
                assert!(inside((x - 2., SKILL_Y - 2., 84., 84.), island));
            }
            for i in 0..count {
                let (x, y) = item_slot(count, i);
                assert!(inside((x, y, 36., 36.), island), "item {i} of {count}");
                assert!(x >= SKILL_X + 2. * SKILL_STEP + 82., "items right of R");
            }
            let (nx, ny) = next_tile(columns);
            assert!(inside((nx, ny, 36., 36.), island));
            assert!(nx >= item_slot(count, 2).0 + 36. + 8.);
            let (hx, hw) = health_bar(columns);
            assert!(inside((hx - 2., HEALTH_Y - 2., hw + 4., 28.), island));
        }
        // Eight items: four columns, the island one column wider.
        assert_eq!(item_columns(8), 4);
        assert_eq!(island(4).2, island(3).2 + 40.);
        assert_eq!(item_slot(8, 4), (ITEMS.0, ITEMS.1 + ITEM_STEP.1));
        assert!(inside(
            (next_tile(4).0, next_tile(4).1, 36., 36.),
            island(4)
        ));
    }
    #[test]
    fn the_next_purchase_lights_from_the_bottom_and_turns_yellow_when_affordable() {
        let mut v = shown();
        let (nx, ny) = next_tile(3);
        let tile = (nx, TOP + ny, 36., 36.);
        let dark = |v: &HudView| {
            rects(v, 1004)
                .iter()
                .find(|(r, _)| r.0 == nx + 2. && r.1 == TOP + ny + 2.)
                .map(|(r, _)| r.3)
        };
        v.next.progress = 25.;
        assert!(rects(&v, 1001).contains(&(tile, v.next.border)));
        assert_eq!(dark(&v), Some(24.));
        // No shop cap until the price is covered.
        assert!(!rects(&v, 1002).iter().any(|(r, _)| r.1 == TOP + ny - 8.));
        v.next.progress = 100.;
        v.next.border = 0xfdee00ff;
        assert_eq!(dark(&v), None);
        assert!(rects(&v, 1001).contains(&(tile, 0xfdee00ff)));
        let (cx, cw) = shop_cap(&v.keys.shop, 3);
        // Over the next purchase's icon (a tree node at z 1003).
        assert!(rects(&v, 1006).contains(&((cx, TOP + ny - 8., cw, 20.), 0xeeececff)));
        // Hidden while Manual shopping has nothing queued.
        v.next.shown = false;
        assert!(!rects(&v, 1001).iter().any(|(r, _)| r.0 == nx));
    }
    #[test]
    fn caps_name_the_bound_keys_grow_clear_of_their_neighbours_and_hide_when_unbound() {
        use crate::settings::Chord;
        let mut v = shown();
        // Q on its slot; no recall cap or house any more (1.7.7-dev6).
        assert!(texts(&v, 1006)
            .iter()
            .any(|(t, r)| t == "Q" && *r == (SKILL_X + 3., TOP + SKILL_Y + 3., 22., 22.)));
        assert!(!rects(&v, 1002)
            .iter()
            .any(|(r, _)| r.1 == TOP + 108. && r.3 == 20.));
        // A wide gold number shrinks to fit its box instead of wrapping.
        assert_eq!(gold_size("104"), 21.);
        let wide = gold_size("88888");
        assert!(wide < 21. && crate::hud_style::width("88888", wide) <= GOLD_W - 2.);
        // The shop cap grows left from the next tile's corner.
        v.keys.shop.set(Some(Chord {
            code: 0x42,
            mods: 1,
        }));
        let (sx, sw) = shop_cap(&v.keys.shop, 3);
        assert_eq!(sx + sw, next_tile(3).0 + 42.);
        // Q on Mouse4: M4, the cap wider to the right; R unbound: no cap.
        v.keys.skills[0].set(Some(Chord { code: 5, mods: 0 }));
        v.keys.skills[2].set(None);
        let m4 = skill_cap(&v.keys.skills[0]);
        assert!(m4 > 22.);
        assert!(
            rects(&v, 1005).contains(&((SKILL_X + 3., TOP + SKILL_Y + 3., m4, 22.), 0xeeececff))
        );
        let letters = texts(&v, 1006);
        assert!(letters.iter().any(|(t, _)| t == "M4"));
        assert!(letters.iter().any(|(t, _)| t == "W"));
        assert_eq!(letters.len(), 2);
        // The widest chord is clamped to its slot: 3 px inset each side.
        v.keys.skills[1].set(Some(Chord {
            code: 0x7b,
            mods: 7,
        }));
        assert_eq!(skill_cap(&v.keys.skills[1]), 74.);
        assert!(crate::key_cap::width("C+S+A+F12", 22., 14., "W") > 74.);
    }
    #[test]
    fn the_panels_slide_down_and_right_while_away() {
        let mut v = shown();
        v.kills.set("3");
        let find = |v: &HudView| {
            let t = texts(v, 1005);
            let kills = t.iter().find(|(s, _)| s == "3").map(|(_, r)| *r);
            let island = rects(v, 1000).first().map(|(r, _)| *r);
            (kills, island)
        };
        let (kills, island) = find(&v);
        let (k, i) = (kills.unwrap(), island.unwrap());
        // The K/D/A sits in the top right panel, above the input delay (y 56).
        assert!(k.1 >= TOP_RIGHT.1 && k.1 + k.3 <= 56.);
        v.slide = 0.;
        let (k0, i0) = find(&v);
        assert_eq!(k0.unwrap(), (k.0 + 240., k.1, k.2, k.3));
        assert_eq!(i0.unwrap(), (i.0, i.1 + 160., i.2, i.3));
        assert_eq!(slide_offset(0.), 160.);
        assert_eq!(slide_offset(1.), 0.);
    }
}
