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

mod panels;
use panels::{cheat_tab, column, health_row, top_right, MUTED, WELL};
pub(crate) use panels::{
    cheat_tab_rect, panel_bounds, panel_tile, pin_rect, turret_tile_y, RING, TURRET_STEP,
    TURRET_TILE,
};
#[cfg(test)]
use panels::{panel_at, turret_top, BLOCKED, FILLING, OWNED, PANEL_TILE, SECOND_BORDER, WAITING};

#[cfg(test)]
mod tests;
