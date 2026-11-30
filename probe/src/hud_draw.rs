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
use crate::drawn_glyphs::{asset, pixel};
use crate::hud_look;
use crate::key_cap::KeyText;
use crate::pixel_font::{self, Set};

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
                TextStyle::pixel(Set::S, Align::Center),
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
/// The purchase column's corner (1.7.11-dev7): the shop button's left
/// edge, 4 px above the tile row.
pub fn column_at(columns: usize) -> (f32, f32) {
    (NEXT_COLUMN + extra(columns) - 8., ITEMS.1 - 4.)
}
/// The target tile's corner for `columns` item columns: 48 px, centred in
/// the column (v2, 1.7.11-dev8).
pub fn next_tile(columns: usize) -> (f32, f32) {
    let (cx, cy) = column_at(columns);
    (cx + 13., cy + 4.)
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
/// The purchase column's second tile (`item_progress::Second`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SecondTile {
    #[default]
    None,
    Saving,
    Ready,
    Next,
    Paused,
}
/// The purchase column (1.7.11-dev7, design
/// `design/hud/item-progress-locked/LOCKED.md`, local): the target tile
/// whose border is its route, the second tile, the gold still needed and the
/// gold. The item icons stay tree nodes (`player_hud`).
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnView {
    /// Shown while you play with something to buy.
    pub shown: bool,
    /// The tiles' well, with the hover tint.
    pub background: u32,
    pub pieces: Vec<crate::item_progress::Piece>,
    /// A piece just covered flashes white (A5, its index).
    pub ding: Option<usize>,
    pub blocked: bool,
    pub second: SecondTile,
    pub bypass: bool,
    /// The gold still needed (hidden when blocked or covered).
    pub need: Label,
    /// The light sweep's band on the ready tile: its offset in px.
    pub sweep: Option<f32>,
    /// The coin's hop (px up) and its glint (0..3 along the rim).
    pub hop: f32,
    pub glint: Option<u8>,
    pub turret: TurretView,
    pub panel: PanelView,
}
/// The side panel with the second tile and the gold still needed (v2): out
/// while the cursor is over the shop button or the pin holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelView {
    /// How far it has grown out (0..1).
    pub open: f32,
    /// Its contents' opacity (0..1).
    pub alpha: f32,
    pub pinned: bool,
}
/// The turret over the inventory while recalling or in base.
#[derive(Clone, Debug, PartialEq)]
pub struct TurretView {
    /// How far it has risen (0..1).
    pub open: f32,
    /// Its contents' opacity (0..1).
    pub alpha: f32,
    /// Order tiles shown (0..3; their icons are tree nodes).
    pub tiles: usize,
    /// "+N" past three orders.
    pub more: Label,
    /// The next step's tile, empty coin and gold still needed.
    pub step: bool,
    pub need: Label,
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
    pub column: ColumnView,
    pub next_unavailable: bool,
    pub gold: Label,
    /// The shop button's hover tint: shown, colour.
    pub shop_hit: (bool, u32),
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
    /// A cheat changes this match: the cheat tab shows (1.7.11-dev6).
    pub cheat: bool,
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
/// The skill caps: 22 x 22 at Q, W and R, 14 px text.
pub const SKILL_CAP: (f32, f32) = (22., 14.);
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
            column: ColumnView {
                shown: true,
                background: WELL,
                pieces: Vec::new(),
                ding: None,
                blocked: false,
                second: SecondTile::None,
                bypass: false,
                need: Label::new(MUTED),
                sweep: None,
                hop: 0.,
                glint: None,
                turret: TurretView {
                    open: 0.,
                    alpha: 0.,
                    tiles: 0,
                    more: Label::new(hud_look::PAPER),
                    step: false,
                    need: Label::new(MUTED),
                },
                panel: PanelView::default(),
            },
            next_unavailable: true,
            gold: Label::new(hud_look::PAPER),
            shop_hit: (true, 0x00000000),
            purchase: Label::new(0xcbc9c7ff),
            recall_key: true,
            recall_icon: true,
            recall: (false, [702., 702.]),
            veils: [(false, 0); 3],
            hairline: None,
            chip: None,
            cheat: false,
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
        self.column.shown = playing && !blank;
        self.purchase.shown = playing && !blank;
        for skill in &mut self.skills {
            skill.shown = playing;
        }
        self.recall_key = playing;
        self.recall_icon = playing;
        self.shop_hit.0 = playing;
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
const fn pixel(set: Set, align: Align) -> TextStyle {
    TextStyle::pixel(set, align)
}
fn label(list: &mut DrawList, l: &Label, rect: Rect, z: i32, style: TextStyle) {
    if l.shown {
        list.text(&l.text, rect, z, style, l.color);
    }
}
/// A label with a 1-dot (2 px) ink outline on four sides (the health
/// number, design `design/hud/font-numbers/LOCKED.md`).
fn outlined(list: &mut DrawList, l: &Label, (x, y, w, h): Rect, style: TextStyle) {
    if l.shown && !l.text.is_empty() {
        for (dx, dy) in [(-2., 0.), (2., 0.), (0., -2.), (0., 2.)] {
            list.text(&l.text, (x + dx, y + dy, w, h), 1005, style, 0x0e0d0cff);
        }
        list.text(&l.text, (x, y, w, h), 1005, style, l.color);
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
        pixel(Set::L, Align::Center),
    );
    if s.comet.shown {
        list.rect(at(o, (0., s.comet.y, 80., 2.)), 1005, 0., s.comet.color);
    }
    label(
        list,
        &s.uses,
        at(o, (4., 61., 72., 18.)),
        1005,
        pixel(Set::S, Align::Center),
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
        list.sprite(pixel::LOCK, (o.0 + 29., o.1 + 28.), 1005, true);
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
// ---- The purchase column (1.7.11-dev7, v2 in dev8) -------------------------
// Designs `design/hud/item-progress-locked/LOCKED.md` and
// `design/hud/item-progress-v2/LOCKED.md` (local): the target's tile border
// is its route, one piece per step, clockwise from the top left; the second
// tile and the gold still needed are in a side panel out of the island.

/// The tiles' well and the column's colours.
const WELL: u32 = 0x141211ff;
const MUTED: u32 = 0xa8a39dff;
const OWNED: u32 = hud_look::PAPER;
const WAITING: u32 = 0x34302bff;
const FILLING: u32 = 0x8f8a83ff;
const BLOCKED: u32 = 0xef6471ff;
const SECOND_BORDER: u32 = 0x4b4a49ff;
const TURRET_DARK: u32 = 0x2b2825ff;
/// The target tile: 48 px, its route on a 4 px border with 4 px gaps; the
/// border's centre line is 4 x 44 px.
pub const RING: f32 = 48.;
const RING_W: f32 = 4.;
const RING_SIDE: f32 = RING - RING_W;
const RING_GAP: f32 = 4.;
/// The side panel's fill (out of the island's right edge, its top on the
/// island's) and its second tile's size.
pub const PANEL: (f32, f32) = (56., 68.);
pub const PANEL_TILE: f32 = 32.;

/// `len` px of the route border from `from` (along its centre line,
/// clockwise from the top left corner), in `color`.
fn ring_run(list: &mut DrawList, (x, y): (f32, f32), from: f32, len: f32, z: i32, color: u32) {
    let (s, w) = (RING_SIDE, RING_W);
    let (mut a, end) = (from.max(0.), (from + len).min(4. * s));
    while a < end {
        let side = (a / s).floor().min(3.);
        let t0 = a - side * s;
        let t1 = (end - side * s).min(s);
        let r = match side as u8 {
            0 => (x + t0, y, t1 - t0, w),
            1 => (x + s, y + t0, w, t1 - t0),
            2 => (x + RING - t1, y + s, t1 - t0, w),
            _ => (x, y + RING - t1, w, t1 - t0),
        };
        list.rect(r, z, 0., color);
        a = side * s + t1;
    }
}
/// The target tile: its well and its route.
fn route(list: &mut DrawList, at: (f32, f32), c: &ColumnView) {
    use crate::item_progress::Piece;
    list.rect((at.0, at.1, RING, RING), 1002, 0., c.background);
    let perimeter = 4. * RING_SIDE;
    let seg = perimeter / c.pieces.len().max(1) as f32;
    for (i, piece) in c.pieces.iter().enumerate() {
        let from = (i as f32 * seg).round();
        let len = if c.pieces.len() == 1 {
            perimeter
        } else {
            ((i + 1) as f32 * seg - RING_GAP).round() - from
        };
        let color = match piece {
            _ if c.blocked => BLOCKED,
            _ if c.ding == Some(i) => 0xffffffff,
            Piece::Owned => OWNED,
            Piece::Covered => hud_look::YELLOW,
            Piece::Filling(_) | Piece::Waiting => WAITING,
        };
        ring_run(list, at, from, len, 1003, color);
        if let (Piece::Filling(share), false) = (piece, c.blocked) {
            if *share > 0. {
                // Grey up to the share, with a 2 px white leading edge.
                let f = ((len * share / 2.).round() * 2.).max(2.);
                ring_run(list, at, from, f, 1004, FILLING);
                ring_run(list, at, from + f - 2., 2., 1005, 0xffffffff);
            }
        }
    }
}
/// The side panel's fill corner (x, y) in the root: the island's right
/// edge, the island's top.
pub fn panel_at(columns: usize) -> (f32, f32) {
    let (x, y, w, _) = island(columns);
    (x + w, y)
}
/// The panel's second tile's corner (its icon is a tree node 2 px inside).
pub fn panel_tile(columns: usize) -> (f32, f32) {
    let (l, t) = panel_at(columns);
    (l + ((PANEL.0 - PANEL_TILE) / 2.).round(), t + 8.)
}
/// The pin's place: stuck in the panel's top right corner, over its edge.
pub fn pin_rect(columns: usize) -> Rect {
    let (l, t) = panel_at(columns);
    (l + PANEL.0 - 8., t - 12., 14., 18.)
}
/// The panel's footprint with its edge, shadow and pin (clicks and hover).
pub fn panel_bounds(columns: usize) -> Rect {
    let (l, t) = panel_at(columns);
    (l, t - 12., PANEL.0 + 8., PANEL.1 + 16.)
}
/// The second tile: the part the gold goes to, what you would hold now,
/// the next order or the waiting first order (its icon is a tree node).
fn second(list: &mut DrawList, (x, y): (f32, f32), c: &ColumnView, marks: bool) {
    let size = PANEL_TILE;
    let ready = c.second == SecondTile::Ready;
    let border = if ready {
        hud_look::YELLOW
    } else {
        SECOND_BORDER
    };
    list.rect((x, y, size, size), 1002, 0., border);
    list.rect((x + 2., y + 2., size - 4., size - 4.), 1002, 0., WELL);
    if ready {
        if let Some(offset) = c.sweep {
            sweep(list, (x, y), size, offset);
        }
        // The islands' cut corners.
        for (dx, dy) in [
            (0., 0.),
            (size - 2., 0.),
            (0., size - 2.),
            (size - 2., size - 2.),
        ] {
            list.rect((x + dx, y + dy, 2., 2.), 1006, 0., hud_look::panel());
        }
    }
    if !marks {
        return;
    }
    match c.second {
        SecondTile::Next => {
            list.rect((x + 20., y - 4., 14., 10.), 1006, 0., hud_look::INK);
            list.sprite(pixel::NEXT_ORDER, (x + 22., y - 2.), 1007, true);
        }
        SecondTile::Paused => {
            list.rect((x + 22., y + 22., 10., 10.), 1006, 0., hud_look::INK);
            list.sprite(pixel::WAIT, (x + 24., y + 24.), 1007, true);
        }
        _ => {}
    }
}
/// The light sweep: a 45 degree band on the 2 px grid (each row 2 px
/// further right going down), a white 4 px core between pale yellow 2 px
/// edges, clipped to the tile.
fn sweep(list: &mut DrawList, (x, y): (f32, f32), size: f32, offset: f32) {
    for j in 0..(size / 2.) as usize {
        let x0 = offset + 8. + 2. * j as f32;
        for (dx, w, color) in [
            (0., 2., 0xfff6a6ff),
            (2., 4., 0xffffffff),
            (6., 2., 0xfff6a6ff),
        ] {
            let (a, b) = ((x0 + dx).max(0.), (x0 + dx + w).min(size));
            if a < b {
                list.rect((x + a, y + 2. * j as f32, b - a, 2.), 1005, 0., color);
            }
        }
    }
}
/// The left edge of a row `width` px wide, centred in the column.
fn centred(columns: usize, width: f32) -> f32 {
    column_at(columns).0 + ((74. - width) / 2.).round()
}
/// The purchase column: the target tile and its marks, and the gold; the
/// side panel and the turret out of the island.
fn column(list: &mut DrawList, o: (f32, f32), v: &HudView) {
    let c = &v.column;
    let (_, cy) = column_at(v.columns);
    if c.shown && !c.pieces.is_empty() {
        let (tx, ty) = next_tile(v.columns);
        let tile = (o.0 + tx, o.1 + ty);
        route(list, tile, c);
        if c.bypass {
            list.rect(
                (tile.0 + 2., tile.1 + 34., 16., 12.),
                1006,
                0.,
                hud_look::INK,
            );
            list.sprite(pixel::BYPASS, (tile.0 + 3., tile.1 + 35.), 1007, true);
        }
        if c.blocked {
            list.sprite(
                pixel::PROGRESS_LOCK,
                (tile.0 + 15., tile.1 + 14.),
                1006,
                true,
            );
        }
    }
    if v.gold.shown {
        let set = gold_set(&v.gold.text);
        let w = pixel_font::width(&v.gold.text, set);
        let (x, y) = (centred(v.columns, 20. + 3. + w), cy + 58.);
        let coin = (o.0 + x, o.1 + y + 1. - c.hop);
        list.sprite(pixel::COIN_TOKEN, coin, 1004, true);
        if let Some(step) = c.glint {
            // A 2 px spark along the rim's light side.
            let (dx, dy) = [(4., 4.), (6., 2.), (8., 2.)][usize::from(step.min(2))];
            list.rect((coin.0 + dx, coin.1 + dy, 2., 2.), 1005, 0., 0xffffffff);
        }
        list.text(
            &v.gold.text,
            at(o, (x + 23., y, w + 4., 22.)),
            1005,
            pixel(set, Align::Start),
            v.gold.color,
        );
    }
    if !v.combat {
        return;
    }
    if c.turret.open > 0. {
        turret(list, o, v.columns, &c.turret);
    }
    if c.panel.open > 0. {
        panel(list, o, v.columns, c);
    }
}
/// The side panel (v2): out of the island's right edge at its top, its top
/// edge continuing the island's; the island's edge runs round it (2 px
/// paper, 4 px stepped corners, 2 px hard shadow right) with no line where
/// they meet. It grows out (`open`, cut on the 2 px grid); its contents
/// fade in once it is out (`alpha`). The pin is stuck in its corner.
fn panel(list: &mut DrawList, o: (f32, f32), columns: usize, c: &ColumnView) {
    let p = &c.panel;
    let (l, t) = panel_at(columns);
    let (w, h) = PANEL;
    let (r, b) = (l + w, t + h);
    // Growing out: everything right of `cut` is still inside the island.
    let cut = l + 2. * ((w + 6.) * p.open.clamp(0., 1.) / 2.).round();
    let mut part = |rx: f32, ry: f32, rw: f32, rh: f32, z: i32, color: u32| {
        let x1 = (rx + rw).min(cut);
        if x1 > rx && rh > 0. {
            list.rect(at(o, (rx, ry, x1 - rx, rh)), z, 0., color);
        }
    };
    let (paper, fill) = (hud_look::PAPER, hud_look::panel());
    part(l - 4., t, w + 4., h, 1000, fill);
    // The island's stepped top right corner becomes a straight edge (the
    // turret, when up, meets the panel there with its own wall).
    if c.turret.open <= 0. {
        part(l - 6., t, 6., 6., 1000, fill);
        part(l - 6., t - 2., 8., 2., 1000, paper);
    }
    part(l, t - 2., w - 4., 2., 1000, paper);
    part(r - 4., t - 2., 2., 6., 1000, paper);
    part(r - 4., t + 2., 6., 2., 1000, paper);
    part(r, t + 2., 2., h - 4., 1000, paper);
    part(r - 4., b - 2., 6., 2., 1000, paper);
    part(r - 4., b - 2., 2., 4., 1000, paper);
    part(l, b, w - 4., 2., 1000, paper);
    part(r + 2., t + 6., 2., h - 2., 999, 0x00000073);
    if p.open < 1. || p.alpha <= 0. {
        return;
    }
    // The pixel marks show once the contents are in (sprites cannot fade).
    let marks = p.alpha >= 1.;
    if c.second != SecondTile::None {
        let (x, y) = panel_tile(columns);
        second(list, (o.0 + x, o.1 + y), c, marks);
    }
    if c.need.shown && !c.blocked {
        let tw = pixel_font::width(&c.need.text, Set::S);
        let x = l + ((w - (12. + 3. + tw)) / 2.).round();
        let y = t + 49.;
        if marks {
            list.sprite(pixel::COIN_NEED, (o.0 + x, o.1 + y), 1004, true);
        }
        let a = (c.need.color & !255) | ((c.need.color & 255) as f32 * p.alpha).round() as u32;
        list.text(
            &c.need.text,
            at(o, (x + 15., y - 1., tw + 4., 14.)),
            1005,
            pixel(Set::S, Align::Start),
            a,
        );
    }
    if marks {
        let (px, py, _, _) = pin_rect(columns);
        let pin = if p.pinned {
            pixel::PIN_SET
        } else {
            pixel::PIN_LOOSE
        };
        list.sprite(pin, (o.0 + px, o.1 + py), 1008, true);
    }
}
/// The turret's left wall (over the inventory) and its height above the
/// island's top edge.
pub const TURRET_LEFT: f32 = 997.;
const TURRET_H: f32 = 36.;
/// The turret's first order tile (x; the next ones 28 px apart) and the
/// next step's tile (x).
pub const TURRET_TILE: f32 = 1017.;
pub const TURRET_STEP: f32 = 1115.;
/// The island's top edge (2 px above its fill) and the turret's top.
pub fn turret_top() -> (f32, f32) {
    let edge = ISLAND.1 - 2.;
    (edge, edge - TURRET_H)
}
/// The turret's tiles' top (their icons are tree nodes 2 px inside).
pub fn turret_tile_y() -> f32 {
    turret_top().1 + 7.
}
/// A low row out of the island's top over the inventory, continuing the
/// island's edge (2 px paper, 4 px stepped corners, 2 px hard shadow right).
/// It rises out of the island (`open`, cut on the 2 px grid); its contents
/// fade in once it is up (`alpha`). The order and step icons are tree nodes.
fn turret(list: &mut DrawList, o: (f32, f32), columns: usize, t: &TurretView) {
    let (x0, _, w, _) = island(columns);
    let (l, r) = (TURRET_LEFT, x0 + w);
    let (edge, top) = turret_top();
    // Rising: everything above `cut` is still inside the island.
    let height = edge + 8. - top;
    let cut = top + 2. * (height * (1. - t.open.clamp(0., 1.)) / 2.).round();
    let mut part = |rx: f32, ry: f32, rw: f32, rh: f32, z: i32, color: u32| {
        let y0 = ry.max(cut);
        if y0 < ry + rh && rw > 0. {
            list.rect(at(o, (rx, y0, rw, ry + rh - y0)), z, 0., color);
        }
    };
    let (paper, fill) = (hud_look::PAPER, hud_look::panel());
    part(l + 2., top + 2., r - l - 2., edge - top + 6., 1000, fill);
    part(r - 6., edge, 6., 6., 1000, fill);
    part(l + 4., top, r - l - 6., 2., 1000, paper);
    part(l + 4., top, 2., 6., 1000, paper);
    part(l, top + 4., 6., 2., 1000, paper);
    part(l, top + 4., 2., edge - top - 2., 1000, paper);
    part(r - 4., top, 2., 6., 1000, paper);
    part(r - 4., top + 4., 6., 2., 1000, paper);
    part(r, top + 4., 2., edge - top + 2., 1000, paper);
    part(r + 2., top + 6., 2., edge - top, 999, 0x00000073);
    if t.open < 1. || t.alpha <= 0. {
        return;
    }
    let a = |c: u32| (c & !255) | ((c & 255) as f32 * t.alpha.clamp(0., 1.)).round() as u32;
    let y = turret_tile_y();
    // The pixel marks show once the contents are in (sprites cannot fade).
    let marks = t.alpha >= 1.;
    if marks && (t.tiles > 0 || t.more.shown) {
        list.sprite(
            pixel::NEXT_ORDER,
            (o.0 + l + 6., o.1 + top + 16.),
            1003,
            true,
        );
    }
    for i in 0..t.tiles {
        let x = TURRET_TILE + 28. * i as f32;
        list.rect(at(o, (x, y, 24., 24.)), 1001, 0., a(SECOND_BORDER));
        list.rect(at(o, (x + 2., y + 2., 20., 20.)), 1002, 0., a(WELL));
    }
    if t.more.shown {
        let x = TURRET_TILE + 28. * t.tiles as f32;
        list.rect(at(o, (x, y, 24., 24.)), 1001, 0., a(TURRET_DARK));
        list.text(
            &t.more.text,
            at(o, (x, y, 24., 24.)),
            1004,
            pixel(Set::S, Align::Center),
            a(t.more.color),
        );
    }
    if t.step {
        list.rect(
            at(o, (TURRET_STEP - 10., top + 9., 2., 20.)),
            1001,
            0.,
            a(TURRET_DARK),
        );
        list.rect(
            at(o, (TURRET_STEP, y, 24., 24.)),
            1001,
            0.,
            a(SECOND_BORDER),
        );
        list.rect(
            at(o, (TURRET_STEP + 2., y + 2., 20., 20.)),
            1002,
            0.,
            a(WELL),
        );
        if t.need.shown {
            if marks {
                // 3 px before the number, as in the side panel.
                list.sprite(
                    pixel::COIN_NEED,
                    (o.0 + TURRET_STEP + 28., o.1 + top + 13.),
                    1003,
                    true,
                );
            }
            list.text(
                &t.need.text,
                at(
                    o,
                    (TURRET_STEP + 43., top + 12., r - TURRET_STEP - 45., 14.),
                ),
                1004,
                pixel(Set::S, Align::Start),
                a(t.need.color),
            );
        }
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
        pixel(Set::M, Align::Center),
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
        pixel(Set::M, Align::End),
    );
    outlined(
        list,
        &v.hp_max,
        at(o, (middle + 6., y + 1., w / 2. - 6., hh - 1.)),
        pixel(Set::S, Align::Start),
    );
    // The respawn count's skull: the state plate's (1.7.11-dev6).
    if v.hourglass {
        let at = (o.0 + middle - 30., o.1 + y);
        list.sprite(pixel::SKULL_OUTLINE, at, 1005, true);
        list.sprite(pixel::SKULL_FILL, at, 1006, true);
    }
    label(
        list,
        &v.respawn,
        at(o, (middle, y, 40., 24.)),
        1005,
        pixel(Set::B, Align::Center),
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
    // The pixel icons are centred on the digits' 16 px (1.7.11-dev6).
    list.sprite(
        pixel::FIGHTS,
        (top.0 + px + 12., top.1 + py + 6.),
        1003,
        true,
    );
    let row = |x: f32, w: f32| at(top, (x, py, w, ph));
    let style = pixel(Set::B, Align::Start);
    label(list, &v.kills, row(px + 42., 26.), 1005, style);
    label(list, &v.slash[0], row(px + 68., 10.), 1005, style);
    label(list, &v.deaths, row(px + 78., 26.), 1005, style);
    label(list, &v.slash[1], row(px + 104., 10.), 1005, style);
    label(list, &v.assists, row(px + 114., 26.), 1005, style);
    if v.cs_icon {
        list.sprite(
            pixel::FARM,
            (top.0 + px + 148., top.1 + py + 7.),
            1003,
            true,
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
/// The cheat tab's fill (in the root): a small panel grown out of the
/// island's right edge at the bottom, its bottom on the island's.
pub fn cheat_tab_rect(columns: usize) -> Rect {
    let (x, y, w, h) = island(columns);
    (x + w, y + h - 24., 26., 24.)
}
/// A cheat is on (1.7.11-dev6, design `design/hud/hud-icons-locked`): the
/// asterisk on the cheat tab. The island's edge runs around the tab with
/// no line where they meet: the tab is a panel of its own (`hud_look::slab`)
/// whose seam is covered by fill, with the edge's two gaps closed.
fn cheat_tab(list: &mut DrawList, o: (f32, f32), columns: usize) {
    let (x, y, w, h) = at(o, cheat_tab_rect(columns));
    hud_look::slab(list, (x, y, w, h), 998);
    // The seam: the island's right edge and corner, the tab's left edge and
    // corners, all under fill.
    list.rect((x - 4., y, 8., h), 1000, 0., hud_look::panel());
    // The edge's gaps the cut corners leave: the bottom line, the top joint.
    list.rect((x - 4., y + h, 8., 2.), 999, 0., hud_look::PAPER);
    list.rect((x, y - 2., 4., 2.), 999, 0., hud_look::PAPER);
    list.sprite(pixel::CHEAT, (x + 4., y + 6.), 1003, true);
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
        if v.cheat {
            cheat_tab(list, o, v.columns);
        }
    }
    health_row(list, o, v);
    for (i, (s, key)) in v.skills.iter().zip(&v.keys.skills).enumerate() {
        let slot = (o.0 + SKILL_X + SKILL_STEP * i as f32, o.1 + SKILL_Y);
        skill(list, slot, key, s);
    }
    for t in &v.items {
        item(list, o, t);
    }
    if v.shop_hit.0 {
        list.rect(at(o, shop_hit(v.columns)), 1000, 0., v.shop_hit.1);
    }
    column(list, o, v);
    if v.next_unavailable {
        let (nx, ny) = next_tile(v.columns);
        glyph(
            list,
            o,
            "ef_unavailable",
            (nx + 14., ny + 14., 20),
            1004,
            0xeeececff,
        );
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
/// The gold's digits: the B set, M from five characters (the design).
pub fn gold_set(text: &str) -> Set {
    if text.chars().count() >= 5 {
        Set::M
    } else {
        Set::B
    }
}
/// The gold's size: 21, smaller for a number too wide for its box.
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
            assert!(inside((nx, ny, RING, RING), island));
            assert!(nx >= item_slot(count, 2).0 + 36. + 8.);
            let (hx, hw) = health_bar(columns);
            assert!(inside((hx - 2., HEALTH_Y - 2., hw + 4., 28.), island));
        }
        // Eight items: four columns, the island one column wider.
        assert_eq!(item_columns(8), 4);
        assert_eq!(island(4).2, island(3).2 + 40.);
        assert_eq!(item_slot(8, 4), (ITEMS.0, ITEMS.1 + ITEM_STEP.1));
        assert!(inside(
            (next_tile(4).0, next_tile(4).1, RING, RING),
            island(4)
        ));
    }
    #[test]
    fn the_purchase_column_draws_the_route_and_the_side_panel_the_second_tile() {
        use crate::item_progress::Piece;
        let mut v = shown();
        let (nx, ny) = next_tile(3);
        v.column.pieces = vec![
            Piece::Owned,
            Piece::Covered,
            Piece::Filling(0.5),
            Piece::Waiting,
        ];
        v.column.second = SecondTile::Ready;
        v.column.need.shown = true;
        v.column.need.set("300");
        // The route: the target's 48 px well, then one piece per step on its
        // 4 px border (44 px of centre line each, 4 px gaps), clockwise.
        let well = (nx, TOP + ny, RING, RING);
        assert!(rects(&v, 1002).contains(&(well, WELL)));
        let border = rects(&v, 1003);
        assert!(border.contains(&((nx, TOP + ny, 40., 4.), OWNED)));
        assert!(border.contains(&((nx + 44., TOP + ny, 4., 40.), hud_look::YELLOW)));
        assert!(border.iter().any(|(_, c)| *c == WAITING));
        // The filling piece: half lit, with a white 2 px leading edge.
        assert!(rects(&v, 1004).iter().any(|(_, c)| *c == FILLING));
        assert!(rects(&v, 1005).iter().any(|(_, c)| *c == 0xffffffff));
        // The side panel closed: no second tile, no number.
        let (sx, sy) = panel_tile(3);
        let second = (sx, TOP + sy, PANEL_TILE, PANEL_TILE);
        assert!(!rects(&v, 1002).contains(&(second, hud_look::YELLOW)));
        assert!(!texts(&v, 1005).iter().any(|(t, _)| t == "300"));
        // Out: the ready tile (yellow, its corners cut) and the gold still
        // needed.
        v.column.panel.open = 1.;
        v.column.panel.alpha = 1.;
        assert!(rects(&v, 1002).contains(&(second, hud_look::YELLOW)));
        assert_eq!(rects(&v, 1006).len(), 4);
        assert!(texts(&v, 1005).iter().any(|(t, _)| t == "300"));
        // Its top edge continues the island's (one straight line).
        let (l, t) = panel_at(3);
        assert!(rects(&v, 1000).contains(&((l - 6., TOP + t - 2., 8., 2.), hud_look::PAPER)));
        // Blocked: every piece red, no gold still needed.
        v.column.blocked = true;
        assert!(rects(&v, 1003).iter().all(|(_, c)| *c == BLOCKED));
        assert!(!texts(&v, 1005).iter().any(|(t, _)| t == "300"));
        // Nothing while Manual shopping has nothing queued.
        v.column.blocked = false;
        v.column.shown = false;
        assert!(rects(&v, 1003).is_empty());
    }
    #[test]
    fn the_turret_rises_out_of_the_island_and_shows_its_tiles_once_up() {
        let mut v = shown();
        let (edge, top) = turret_top();
        v.column.turret.tiles = 2;
        v.column.turret.step = true;
        v.column.turret.open = 0.5;
        // Half up: only its lower half shows, no tiles yet.
        let walls = rects(&v, 1000);
        let paper = walls.iter().filter(|(_, c)| *c == hud_look::PAPER);
        assert!(paper.clone().all(|(r, _)| r.1 >= TOP + top + 20.));
        let y = TOP + turret_tile_y();
        assert!(!rects(&v, 1001).iter().any(|(r, _)| r.1 == y));
        assert!(y < TOP + edge);
        // Up, contents in: two order tiles and the step's tile.
        v.column.turret.open = 1.;
        v.column.turret.alpha = 1.;
        let tiles = rects(&v, 1001);
        assert!(tiles.contains(&((TURRET_TILE, y, 24., 24.), SECOND_BORDER)));
        assert!(tiles.contains(&((TURRET_TILE + 28., y, 24., 24.), SECOND_BORDER)));
        assert!(tiles.contains(&((TURRET_STEP, y, 24., 24.), SECOND_BORDER)));
        assert!(rects(&v, 1000)
            .iter()
            .any(|(r, c)| *c == hud_look::PAPER && r.1 == TOP + top));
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
        // The gold: 21 px, 18 from five characters (the design).
        assert_eq!(gold_set("104"), Set::B);
        assert_eq!(gold_set("12345"), Set::M);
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
