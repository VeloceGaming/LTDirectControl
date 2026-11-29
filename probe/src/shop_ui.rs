//! Native shop window (P or the strip's shop button). Layout follows the
//! approved HTML preview (kept outside git) in 1920x1080 coordinates;
//! positions below are relative to the window (`WINDOW`).
//! Buying only queues for crate::shop; the simulation performs purchases.
//!
//! 1.7.8-dev3 (design/hud/shop-redesign-6.html): a compact window in the
//! HUD's look (cut corners, light edge, hard shadow). Tabs run across the
//! top of the item list; the stat filters are an icon column down the
//! left edge in four groups (attack, magic, tank, other), named on hover;
//! the right panel is narrower so the grid shows nine items a row.
use crate::lang::{tr, trf};
use crate::stat_icons::{self, StatIcon};
use crate::{camera::Rect, hud_motion, platform_input::Keys, player_hud::HudUi, shop, Logger};
use mod_api_stable::{StableClient, UiEventKindV1};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicI32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

mod band;
mod my_builds;
mod template;
use band::{Drag, Undo, BAND_Y, QTILES, UNDO_FOR};
use my_builds::Tab;
use template::*;

type OfferKey = (usize, Option<Vec<usize>>);
type OfferCache = (
    Option<(Arc<Vec<shop::Item>>, shop::Live, Vec<shop::Order>)>,
    HashMap<OfferKey, shop::Offer>,
);
thread_local! {
    /// `shop::offer` results for the current catalogue, inventory and queue.
    /// The window asks for the same items several times per frame (dimming,
    /// price, tree, detail) and every frame; inputs change rarely.
    static OFFERS: std::cell::RefCell<OfferCache> = std::cell::RefCell::default();
}
fn offer(view: &shop::View, item: usize) -> shop::Offer {
    offer_path(view, item, None)
}
fn offer_path(view: &shop::View, item: usize, path: Option<&[usize]>) -> shop::Offer {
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
fn recipe_cost(view: &shop::View, path: &[usize]) -> (usize, bool) {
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

type Projection = Option<(
    (Arc<Vec<shop::Item>>, shop::Live, Vec<shop::Order>, bool),
    (shop::Live, Vec<usize>),
)>;
thread_local! {
    static PROJECTION: std::cell::RefCell<Projection> = const { std::cell::RefCell::new(None) };
}
/// `shop::project` for the real inventory and queue, recomputed on change.
/// Reads "Vanilla order" directly, so toggling it while paused shows at once.
fn projected(view: &shop::View) -> (shop::Live, Vec<usize>) {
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

pub(crate) const PATH: &str = "ingame.lt_shop";
pub static SCROLL: AtomicI32 = AtomicI32::new(0);
/// Open shop window rectangle, for wheel routing; None when closed.
pub static AREA: Mutex<Option<Rect>> = Mutex::new(None);
const WINDOW: (f32, f32, f32, f32) = (440., 100., 1040., 768.);
/// Header height, the tab row below it, and the filter column's width.
const TOP_H: i32 = 52;
const TABS_Y: i32 = TOP_H + 1;
const TABS_H: i32 = 44;
const TAB_W: i32 = 216;
const RAIL_W: i32 = 52;
/// The list's width (filter column included) and the right panel's left edge.
const LIST_W: i32 = 650;
/// Right panel content: left edge and width.
const SIDE_X: i32 = 668;
const SIDE_W: i32 = 356;
// Item grid viewport (window coordinates).
const VIEW_TOP: f32 = 106.;
const VIEW_BOTTOM: f32 = band::BAND_Y as f32 - 11.;
const GRID_X: i32 = 64;
/// The grid's (and Recommended's) width.
const GRID_W: i32 = 576;
const COLS: usize = 9;
const TILE_W: i32 = 64;
const TILE_H: f32 = 80.;
const STEP_X: i32 = 64;
const STEP_Y: f32 = 88.;
const HEAD_H: f32 = 30.;
const NOTCH: f32 = 88.;
const TILES: usize = 72;
const HEADS: usize = 6;
const RECS: usize = 8;
/// Recommended rows: height and spacing.
const REC_H: i32 = 60;
const REC_STEP: i32 = 64;
const REC_Y: i32 = 142;
const FILTERS: usize = 13;
/// Filter column: first button's top, spacing, and the gap between groups.
const FILTER_Y: i32 = 106;
const FILTER_STEP: i32 = 40;
const FILTER_GAP: i32 = 10;
/// The stat filters in the column, in League's four groups (attack, magic,
/// tank, other), as `STAT_FILTERS` indices.
const FILTER_GROUPS: [&[usize]; 4] = [&[0, 2, 3, 10], &[1, 11], &[8, 6, 7], &[4, 9, 5]];
const RECIPE_COLS: usize = 6;
// Branching recipes reserve the right-hand space for the path choice button.
const RECIPE_CHOICE_COLS: usize = 5;
const RECIPE_ROWS: usize = 2;
const RECIPE: usize = RECIPE_COLS * RECIPE_ROWS;
const RECIPE_STEP: i32 = 58;
const RECIPE_ROW_H: f32 = 84.;
const RECIPE_MODE_H: f32 = 48.;
const INTO: usize = 7;
const INTO_STEP: i32 = 50;
const SLOTS: usize = 6;
const BODY_SIZE: f32 = 16.;
const BODY_W: f32 = SIDE_W as f32;
const BODY_TEXT_W: f32 = BODY_W - 12.;
/// Native label line spacing is in pixels.
const LINE_H: f32 = 23.;
const BUY_Y: f32 = 256.;
const BUY_H: i32 = 46;
const RECIPE_Y: f32 = 188.;
const DETAIL_Y: f32 = 344.;
const BODY_Y: f32 = DETAIL_Y + TAGS_DY + 40.;
const BODY_BOTTOM: f32 = VIEW_BOTTOM;
const TIP_W: i32 = 420;
/// The detail's stat tags, below the picture.
const TAGS_DY: f32 = 72.;
/// Use this path's button, and the recipe step counter left of its arrows.
const USE_X: i32 = SIDE_X + SIDE_W - 48;
const STEPS_W: i32 = 110;
const STEPS_X: i32 = SIDE_X + SIDE_W - 56 - STEPS_W;
/// The message plate over the right panel.
const TOAST_X: i32 = SIDE_X - 10;
const TOAST_W: i32 = SIDE_W + 16;
/// The header's state text: its width and largest size.
const PILL_TEXT_W: f32 = 336.;
const PILL_SIZE: f32 = 15.;
/// Selected item frame (RGB 16, 162, 217), in the list and the recipe tree.
const SELECTED: &str = "10a2d9ff";
/// Message tones: bought, informational, refused.
const GOOD: &str = "fdee00ff";
const INFO: &str = "cbc9c7ff";
const BAD: &str = "ff642eff";

/// Stat filters, from the live item data's stat fields: works for vanilla,
/// the Riot pack and any item mod. Ticked filters combine (AND).
pub(crate) const STAT_FILTERS: [(&str, &[&str]); 12] = [
    ("Attack Damage", &["attack"]),
    ("Ability Power", &["magic_power"]),
    ("Attack Speed", &["attack_speed_mult"]),
    ("Critical Strike", &["crit_chance"]),
    ("Ability Haste", &["skill_cooldown_mult"]),
    ("Life Steal", &["vamp"]),
    ("Armor", &["defence"]),
    ("Magic Resist", &["magic_resistance"]),
    ("Health", &["hp", "hp_mult", "hp_regen"]),
    ("Move Speed", &["move_speed_mult"]),
    ("Armor Pen", &["defence_penetration"]),
    ("Magic Pen", &["magic_resistance_penetration"]),
];
/// Each stat filter's icon (crate::stat_icons), in STAT_FILTERS order.
const STAT_ICONS: [StatIcon; 12] = [
    stat_icons::AD,
    stat_icons::AP,
    stat_icons::ATTACK_SPEED,
    stat_icons::CRIT,
    stat_icons::HASTE,
    stat_icons::LIFESTEAL,
    stat_icons::ARMOR,
    stat_icons::MAGIC_RESIST,
    stat_icons::HEALTH,
    stat_icons::MOVE_SPEED,
    stat_icons::ARMOR_PEN,
    stat_icons::MAGIC_PEN,
];
fn has(item: &shop::Item, filter: usize) -> bool {
    STAT_FILTERS[filter]
        .1
        .iter()
        .any(|k| item.stats.iter().any(|s| s == k))
        || PASSIVE_STATS.with(|p| {
            p.borrow()
                .1
                .get(&item.key)
                .is_some_and(|f| f.contains(&filter))
        })
}

/// The game's stat icons (`champion_stat_icon` tags) and the filter each
/// belongs to.
const STAT_ICON_FILTERS: [(&str, usize); 13] = [
    ("ad_0", 0),
    ("ap_0", 1),
    ("attack_speed_0", 2),
    ("crit_chance_0", 3),
    ("cdr_0", 4),
    ("vamp_0", 5),
    ("armor_0", 6),
    ("magic resistance_0", 7),
    ("hp_0", 8),
    ("hp_regen_0", 8),
    ("speed_0", 9),
    ("armor_pen_0", 10),
    ("magic_pen_0", 11),
];
type PassiveStats = (Option<Arc<Vec<shop::Item>>>, HashMap<String, Vec<usize>>);
thread_local! {
    /// Filters an item gets from its effect text (`passive_filters`), by
    /// item key, for the catalogue held.
    static PASSIVE_STATS: std::cell::RefCell<PassiveStats> = std::cell::RefCell::default();
}
/// Filters from an item's effect text (1.7.8-dev3): a stat an item mod
/// grants in its effect instead of its stats, such as the Riot pack's
/// "Gain 12 Lethality". Only the effect's first paragraph counts, and only
/// when it is not a named passive ("<#colour>Name<>: …"), which may just
/// mention a stat. Each game stat icon in it gives its filter.
fn passive_filters(option: &str) -> Vec<usize> {
    let first = option.trim_start().split("\n\n").next().unwrap_or("");
    if named_passive(first) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for tag in first.split("<i#").skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let Some(name) = tag
            .strip_prefix("asset/base/ui/banpick/champion_stat_icon:")
            .map(str::trim)
        else {
            continue;
        };
        for (icon, filter) in STAT_ICON_FILTERS {
            if icon == name && !out.contains(&filter) {
                out.push(filter);
            }
        }
    }
    out
}
/// Read every item's effect text once per catalogue (`passive_filters`).
fn refresh_passive_stats(ctx: &StableClient<'_>, hud: &HudUi, view: &shop::View, log: &Logger) {
    PASSIVE_STATS.with(|p| {
        let mut p = p.borrow_mut();
        if p.0.as_ref().is_some_and(|cat| Arc::ptr_eq(cat, &view.cat)) {
            return;
        }
        p.1 = view
            .cat
            .iter()
            .filter(|item| item.enabled)
            .filter_map(|item| {
                let filters = passive_filters(&hud.item_option(ctx, &item.key)?);
                (!filters.is_empty()).then(|| (item.key.clone(), filters))
            })
            .collect();
        p.0 = Some(view.cat.clone());
        log.write(&format!("SHOP UI effect-text filters: {} items", p.1.len()));
    });
}
/// "<#rrggbbaa>Name<>:" (or a full-width colon) at the start.
fn named_passive(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("<#") else {
        return false;
    };
    let Some((colour, rest)) = rest.split_once('>') else {
        return false;
    };
    if colour.len() != 8 || !colour.chars().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    let Some((name, rest)) = rest.split_once("<>") else {
        return false;
    };
    !name.contains('<')
        && (rest.trim_start().starts_with(':') || rest.trim_start().starts_with('：'))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Head(usize),
    Tile(usize),
}
/// Grid content as (entry, x, top) in scroll coordinates, plus content height.
fn layout(cat: &[shop::Item], active: &[usize]) -> (Vec<(Entry, i32, f32)>, f32) {
    let mut out = Vec::new();
    let mut y = 0.;
    let max_tier = cat.iter().map(|i| i.tier).max().unwrap_or(0);
    for tier in 0..=max_tier {
        let mut items: Vec<usize> = (0..cat.len())
            .filter(|i| cat[*i].enabled)
            .filter(|i| cat[*i].tier == tier && active.iter().all(|f| has(&cat[*i], *f)))
            .collect();
        if items.is_empty() {
            continue;
        }
        shop::sort_tier(cat, &mut items);
        if !out.is_empty() {
            y += 6.;
        }
        out.push((Entry::Head(tier), GRID_X, y));
        y += HEAD_H;
        for (n, item) in items.iter().enumerate() {
            let row = (n / COLS) as f32;
            out.push((
                Entry::Tile(*item),
                GRID_X + (n % COLS) as i32 * STEP_X,
                y + row * STEP_Y,
            ));
        }
        y += items.len().div_ceil(COLS) as f32 * STEP_Y;
    }
    (out, y)
}
fn max_scroll(height: f32) -> f32 {
    (height + 16. - (VIEW_BOTTOM - VIEW_TOP)).max(0.)
}

/// Virtual text viewport: whole lines avoid drawing over the fixed heading
/// or inventory. Each line carries its own color state when scrolled into view.
#[derive(Default)]
struct Description {
    source: Option<(String, String)>,
    lines: Vec<String>,
    first: usize,
    page: usize,
}
impl Description {
    fn prepare(&mut self, key: &str, body: &str, height: f32) {
        if self
            .source
            .as_ref()
            .is_none_or(|(k, b)| k != key || b != body)
        {
            self.source = Some((key.into(), body.into()));
            self.first = 0;
            let (wrapped, _) = crate::hud_style::wrap(body, BODY_SIZE, BODY_TEXT_W);
            let mut color = String::new();
            self.lines = wrapped
                .split('\n')
                .map(|line| {
                    let mut text = format!("{color}{line}");
                    let mut rest = line;
                    while let Some(start) = rest.find('<') {
                        rest = &rest[start..];
                        let Some(end) = rest.find('>') else {
                            break;
                        };
                        let tag = &rest[..=end];
                        if tag == "<>" {
                            color.clear();
                        } else if tag.starts_with("<#") {
                            color = tag.into();
                        }
                        rest = &rest[end + 1..];
                    }
                    if !color.is_empty() {
                        text.push_str("<>");
                    }
                    text
                })
                .collect();
        }
        self.page = (height / LINE_H).floor().max(1.) as usize;
        self.first = self.first.min(self.max());
    }
    fn max(&self) -> usize {
        self.lines.len().saturating_sub(self.page)
    }
    fn scroll(&mut self, notches: i32) {
        let steps = (notches.unsigned_abs() as usize).saturating_mul(3);
        self.first = if notches > 0 {
            self.first.saturating_sub(steps)
        } else {
            self.first.saturating_add(steps).min(self.max())
        };
    }
    fn text(&self) -> String {
        self.lines
            .iter()
            .skip(self.first)
            .take(self.page)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Clone, Copy, Debug)]
enum Event {
    Close,
    Tab(Tab),
    /// My builds and its Save button in the band.
    Build(my_builds::Click),
    Filter(usize),
    Tile(usize),
    Rec(usize),
    Recipe(usize),
    RecipePage(bool),
    RecipeColumns(bool),
    RecipeAuto,
    RecipeUse(usize),
    Into(usize),
    Slot(usize),
    /// Build plan band: a tile (by its place), the hovered tile's ×,
    /// scrolling, Clear and the message's Undo.
    QTile(usize),
    QRemove,
    QPrev,
    QNext,
    Clear,
    Undo,
    Buy,
    Pause,
    Vanilla,
    QueueBuild,
}

#[cfg(test)]
pub(crate) fn template_for_test() -> String {
    template()
}

/// Only the visible paths are materialized. Ownership changes the automatic
/// route marker, never the structural graph or the branch the user browsed.
#[derive(Default)]
struct RecipeBrowser {
    cached: Option<(Arc<Vec<shop::Item>>, usize, crate::shop_recipe::Tree)>,
    paths: Vec<Vec<usize>>,
    browsed: Vec<usize>,
    page: usize,
    column: usize,
    auto: Option<usize>,
}

impl RecipeBrowser {
    fn follow(&mut self, focus: usize, target: usize) {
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

    fn prepare(&mut self, view: &shop::View, root: usize, chosen: Option<&[usize]>) -> Vec<usize> {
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

    fn total(&self) -> usize {
        self.cached.as_ref().map_or(0, |(_, _, tree)| tree.len())
    }

    fn max_column(&self) -> usize {
        self.paths
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .saturating_sub(1)
            / self.columns()
    }

    fn columns(&self) -> usize {
        if self.branched() {
            RECIPE_CHOICE_COLS
        } else {
            RECIPE_COLS
        }
    }

    fn branched(&self) -> bool {
        self.total() > 1
    }

    fn detailed(&self) -> bool {
        self.branched() || self.max_column() > 0
    }

    fn paths_y(&self) -> f32 {
        RECIPE_Y + if self.branched() { RECIPE_MODE_H } else { 0. }
    }

    fn buy_y(&self) -> f32 {
        if self.detailed() {
            self.paths_y() + self.paths.len().max(1) as f32 * RECIPE_ROW_H + 10.
        } else {
            BUY_Y
        }
    }

    fn item_y(&self, slot: usize) -> f32 {
        self.paths_y()
            + if self.detailed() { 20. } else { 0. }
            + (slot / RECIPE_COLS) as f32 * RECIPE_ROW_H
    }

    fn cells(&self) -> Vec<Option<usize>> {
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

#[derive(Default)]
pub struct ShopUi {
    open: bool,
    tab: Tab,
    builds: my_builds::Builds,
    /// Ticked stat filters (STAT_FILTERS indices); empty shows everything.
    active: Vec<usize>,
    scroll: f32,
    description: Description,
    /// The shop paused this match (bound to its session); only then resume.
    paused_by_me: Option<(crate::native_timing::MatchKey, u64)>,
    /// In-base state at the last running frame, held while paused.
    last_in_base: bool,
    /// Whether the window was open when its click last played (1.7.10-dev7):
    /// opening or closing it sounds the key press however the player did it
    /// (dev8: the author's own open/close sounds "doesn't sit well"); a
    /// match ending, control returning to the AI or a failed spawn close it
    /// silently.
    sounded_open: bool,
    /// Recipe-tree root: the item last picked from the list (grid,
    /// Recommended, slots). Clicks inside the tree never change it.
    root: Option<usize>,
    /// Focused item: Builds into, Buy and detail follow it.
    focus: Option<usize>,
    /// Hover tooltip item and when it appeared.
    tip: Option<(usize, Instant)>,
    /// Real inventory/gold before the projected purchases.
    real: shop::Live,
    /// Items the projection buys that the game has not bought yet.
    pending: Vec<usize>,
    paused: bool,
    events: Arc<Mutex<Vec<Event>>>,
    tiles: Vec<Option<usize>>,
    recs: Vec<usize>,
    recipe: Vec<Option<usize>>,
    recipes: RecipeBrowser,
    /// Per-item choices for this match. Queued orders hold their own copy.
    /// No preference is manufactured for a catalogue's single linear path.
    choices: HashMap<usize, Vec<usize>>,
    into: Vec<usize>,
    /// Queue position shown in each band tile this frame.
    band: Vec<Option<usize>>,
    /// First queue position the band shows (it scrolls by whole tiles).
    band_first: usize,
    /// Queue position the × on the hovered tile removes.
    band_x: Option<usize>,
    drag: Option<Drag>,
    /// When the last drag that moved ended: its release is not a click.
    drag_ended: Option<Instant>,
    /// Left edge of the first queue tile this frame (`lane`).
    lane_x: i32,
    previous_left: bool,
    /// Orders the last removal took, for Undo: this match, a few seconds.
    undo: Option<Undo>,
    /// Filter button slots: None = "All", Some(i) = STAT_FILTERS[i].
    filters: Vec<Option<usize>>,
    /// The hovered filter's name and count, for the text tooltip.
    filter_hint: Option<String>,
    /// The hovered Use this path button's name, for the text tooltip.
    use_hint: Option<&'static str>,
    /// How far the list and band sit left of their All items place while
    /// the filter column slides out (0 on All items, -RAIL_W elsewhere).
    rail: i32,
    cache: crate::ui_writes::PropCache,
    names: HashMap<String, String>,
    bodies: HashMap<String, String>,
    /// `native_tooltips::item_revision` when names and bodies were stored.
    item_revision: u64,
    spawn: Option<Instant>,
    registered: bool,
    previous_shop: bool,
    previous_escape: bool,
    previous_right: bool,
    toast: Option<(String, Instant, &'static str)>,
    motion: hud_motion::Motion,
    match_key: Option<crate::native_timing::MatchKey>,
    /// Every clickable node's full path, for the hover sound.
    // motion: pass
    /// The HUD motion pass (hud_motion_pass.rs); S6 keeps the window's
    /// shown flag and hide time in it (the window had no show moment).
    pass: crate::hud_motion_pass::Pass,
}

impl ShopUi {
    /// The strip's shop button.
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }
    /// The preview tool's scenes (ui_identity): a tab (0 Recommended, 1 All
    /// items, 2 My builds) and an item picked from the list.
    #[cfg(test)]
    pub(crate) fn preview_show(&mut self, tab: u8, item: Option<usize>) {
        self.tab = match tab {
            0 => Tab::Recommended,
            1 => Tab::All,
            _ => Tab::Builds,
        };
        self.pick(item);
    }
    fn props(&mut self, ctx: &mut StableClient<'_>, node: &str, text: String) {
        let path = if node.is_empty() {
            PATH.to_owned()
        } else {
            format!("{PATH}.{node}")
        };
        hud_motion::properties(ctx, &mut self.cache, &path, &text);
    }
    fn text(&mut self, ctx: &mut StableClient<'_>, node: &str, text: &str) {
        self.cache.text_at(ctx, &format!("{PATH}.{node}"), text);
    }
    fn visible(&mut self, ctx: &mut StableClient<'_>, node: &str, on: bool) {
        self.props(ctx, node, format!("visible: {on};"));
    }
    fn hovered(ctx: &StableClient<'_>, node: &str, cursor: Option<(f32, f32)>) -> bool {
        cursor.is_some_and(|p| {
            ctx.ui_node_rect(&format!("{PATH}.{node}"))
                .is_some_and(|(x, y, w, h)| Rect { x, y, w, h }.contains(p))
        })
    }
    fn icon(&mut self, ctx: &mut StableClient<'_>, node: &str, hud: &HudUi, key: Option<&str>) {
        match key.and_then(|k| hud.item_icon(k)) {
            Some(icon) => self.props(ctx, node, format!("visible: true; {}", icon.properties())),
            None => self.visible(ctx, node, false),
        }
    }
    fn name(&mut self, ctx: &StableClient<'_>, hud: &HudUi, key: &str) -> String {
        // A game item text arrived since these were stored: build them again.
        let revision = crate::native_tooltips::item_revision();
        if self.item_revision != revision {
            self.item_revision = revision;
            self.names.clear();
            self.bodies.clear();
        }
        if !self.bodies.contains_key(key) {
            let text = hud.item_text(ctx, key);
            let (title, body) = text.split_once('\n').unwrap_or((&text, ""));
            self.names.insert(key.into(), crate::tooltips::plain(title));
            self.bodies.insert(key.into(), body.trim().to_owned());
        }
        self.names[key].clone()
    }
    fn pick(&mut self, item: Option<usize>) {
        if let Some(item) = item {
            self.root = Some(item);
            self.focus = Some(item);
            self.recipes = RecipeBrowser::default();
        }
    }
    /// The item under the cursor in the grid, Recommended, recipe tree,
    /// Builds into, inventory slots or build plan band.
    fn hovered_item(
        &self,
        ctx: &StableClient<'_>,
        view: &shop::View,
        cursor: Option<(f32, f32)>,
    ) -> Option<usize> {
        cursor?;
        let over = |node: String| Self::hovered(ctx, &node, cursor);
        (0..TILES)
            .find_map(|i| {
                self.tiles
                    .get(i)
                    .copied()
                    .flatten()
                    .filter(|_| over(format!("tile{i}")))
            })
            .or_else(|| {
                (0..self.recs.len()).find_map(|i| over(format!("rec{i}")).then(|| self.recs[i]))
            })
            .or_else(|| {
                (0..self.recipe.len())
                    .find_map(|i| self.recipe[i].filter(|_| over(format!("recipe{i}"))))
            })
            .or_else(|| {
                (0..self.into.len()).find_map(|i| over(format!("into{i}")).then(|| self.into[i]))
            })
            .or_else(|| {
                (0..view.live.owned.len().min(SLOTS))
                    .find_map(|i| over(format!("slot{i}")).then(|| view.live.owned[i]))
            })
            .or_else(|| {
                (0..self.band.len()).find_map(|k| {
                    self.band[k]
                        .filter(|_| over(format!("qtile{k}")))
                        .and_then(|o| view.orders.get(o))
                        .map(|o| o.item)
                })
            })
            .or_else(|| self.card_item(ctx, cursor))
    }
    fn say(&mut self, text: impl Into<String>) {
        self.say_tone(text, INFO);
    }
    /// Message on a solid plate above the Buy button, with a tone marker.
    fn say_tone(&mut self, text: impl Into<String>, tone: &'static str) {
        self.toast = Some((text.into(), Instant::now(), tone));
        self.undo = None;
    }
    fn register(&mut self, ctx: &mut StableClient<'_>) {
        let mut items: Vec<(String, Event)> = vec![
            ("close".into(), Event::Close),
            ("tab_rec".into(), Event::Tab(Tab::Recommended)),
            ("tab_all".into(), Event::Tab(Tab::All)),
            ("buy".into(), Event::Buy),
            ("pause".into(), Event::Pause),
            ("vanilla".into(), Event::Vanilla),
            ("queue_build".into(), Event::QueueBuild),
            ("recipe_prev".into(), Event::RecipePage(false)),
            ("recipe_next".into(), Event::RecipePage(true)),
            ("recipe_left".into(), Event::RecipeColumns(false)),
            ("recipe_right".into(), Event::RecipeColumns(true)),
            ("recipe_auto".into(), Event::RecipeAuto),
        ];
        items.extend((0..FILTERS).map(|i| (format!("filter{i}"), Event::Filter(i))));
        items.extend((0..TILES).map(|i| (format!("tile{i}"), Event::Tile(i))));
        items.extend((0..RECS).map(|i| (format!("rec{i}"), Event::Rec(i))));
        items.extend((0..RECIPE).map(|i| (format!("recipe{i}"), Event::Recipe(i))));
        items.extend((0..RECIPE_ROWS).map(|i| (format!("recipe_use{i}"), Event::RecipeUse(i))));
        items.extend((0..INTO).map(|i| (format!("into{i}"), Event::Into(i))));
        items.extend((0..SLOTS).map(|i| (format!("slot{i}"), Event::Slot(i))));
        items.extend((0..QTILES).map(|i| (format!("qtile{i}"), Event::QTile(i))));
        items.extend(my_builds::events());
        items.extend([
            ("qx".into(), Event::QRemove),
            ("qprev".into(), Event::QPrev),
            ("qnext".into(), Event::QNext),
            ("clear".into(), Event::Clear),
            ("toast_undo".into(), Event::Undo),
        ]);
        for (node, event) in items {
            let queue = self.events.clone();
            let click_path = format!("{PATH}.{node}");
            ctx.ui_register_path_events(&click_path.clone(), move |ctx| {
                if ctx
                    .ui_current_event()
                    .is_some_and(|e| e.kind == Some(UiEventKindV1::Click))
                    && crate::ui_click::once(&click_path)
                {
                    if let Ok(mut q) = queue.lock() {
                        q.push(event);
                    }
                }
            });
        }
    }
    fn buy(&mut self, view: &shop::View, item: usize, log: &Logger) {
        let name = view.cat[item].key.clone();
        if !view.manual {
            crate::ui_sound::denied();
            self.say(tr(
                "Manual shopping is off: turn it on in Settings › Combat & casting",
            ));
            return;
        }
        match self.purchase_offer(view, item) {
            shop::Offer::Owned => {
                crate::ui_sound::denied();
                self.say_tone(tr("This item cannot be bought"), BAD);
                return;
            }
            shop::Offer::Blocked => {
                crate::ui_sound::denied();
                self.say_tone(tr("No free slot: upgrade an item you own instead"), BAD);
                return;
            }
            shop::Offer::Plan(_) => {}
        }
        let affordable = self.buyable(view, item);
        let mut order = shop::new_order(&view.live, item);
        order.path = self.chosen_path(item);
        let path_keys = order.path.as_ref().map(|path| {
            path.iter()
                .map(|i| view.cat[*i].key.clone())
                .collect::<Vec<_>>()
        });
        shop::SHOP.buy(order);
        // Taken. At base with the gold the next tick buys it: the purchase
        // sounds now (later still while the shop pauses the match).
        // Queued orders (away from base, gold short) sound when bought.
        if view.in_base && affordable {
            crate::ui_sound::bought_at_click();
        } else {
            crate::ui_sound::window_click();
        }
        log.write(&format!(
            "SHOP UI buy {name} in_base={} paused={} path={path_keys:?}",
            view.in_base, self.paused
        ));
        if !view.in_base {
            self.say_tone(tr("Queued · buys at your next base visit"), INFO);
        } else if !affordable {
            self.say_tone(tr("Queued · not enough gold yet"), INFO);
        } else if self.paused {
            self.say_tone(tr("Bought · applies when the match resumes"), GOOD);
        } else {
            self.say_tone(tr("Bought"), GOOD);
        }
    }

    /// Optional pause while the shop is shown, using the Settings window's
    /// pause request. Only a pause this shop made is ever resumed, and
    /// nothing changes while the (modal) Settings window is open.
    fn update_pause(
        &mut self,
        timing: &crate::native_timing::NativeTiming,
        want: bool,
        modal: bool,
        log: &Logger,
    ) {
        use crate::native_timing::Phase;
        if modal {
            return;
        }
        let session = timing.match_key().map(|k| (k, timing.generation()));
        if want && self.paused_by_me.is_none() && timing.phase() == Some(Phase::Running) {
            timing.request_action(true);
            if let Some(action) = timing.take_action() {
                timing.apply_action(action, log);
            }
            if timing.phase() == Some(Phase::Paused) {
                self.paused_by_me = session;
                log.write("SHOP UI paused the match");
            }
        } else if !want {
            if let Some(bound) = self.paused_by_me.take() {
                if Some(bound) == session && timing.phase() == Some(Phase::Paused) {
                    timing.request_action(true);
                    log.write("SHOP UI resumed the match");
                }
            }
        }
    }

    /// After a panic inside `apply`: close the window, hand back the pause it
    /// made and free the input it was blocking.
    pub fn recover(
        &mut self,
        ctx: &mut StableClient<'_>,
        timing: &crate::native_timing::NativeTiming,
        log: &Logger,
    ) {
        self.open = false;
        crate::ui_state::SHOP_OPEN.store(false, Ordering::Relaxed);
        AREA.clear_poison();
        if let Ok(mut area) = AREA.lock() {
            *area = None;
        }
        shop::SHOP.recover();
        if ctx.ui_exists(PATH) {
            ctx.ui_set_visible(PATH, false);
        }
        self.update_pause(timing, false, false, log);
        static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !LOGGED.swap(true, Ordering::Relaxed) {
            log.write(
                "SHOP UI closed after a panic in its own code; see the PANIC lines (logged once)",
            );
        }
    }

    /// Per client frame. `active`: battlefield under direct control.
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        ctx: &mut StableClient<'_>,
        keys: Keys,
        active: bool,
        timing: &crate::native_timing::NativeTiming,
        hud: &HudUi,
        log: &Logger,
    ) -> Vec<Rect> {
        let match_key = timing.match_key();
        let shop_edge = keys.shop && !self.previous_shop && keys.focused;
        let escape_edge = keys.raw.0[0x1b] && !self.previous_escape;
        let right_edge = keys.raw.0[2] && !self.previous_right && keys.focused;
        self.previous_shop = keys.shop;
        self.previous_escape = keys.raw.0[0x1b];
        self.previous_right = keys.raw.0[2];
        if match_key != self.match_key {
            self.match_key = match_key;
            self.open = false;
            self.sounded_open = false;
            self.root = None;
            self.focus = None;
            self.recipes = RecipeBrowser::default();
            self.choices.clear();
            self.recipe.clear();
            self.into.clear();
            self.names.clear();
            self.bodies.clear();
            self.description = Description::default();
            self.band_first = 0;
            self.drag = None;
            self.undo = None;
        }
        let modal = crate::ui_state::SETTINGS_OPEN.load(Ordering::Relaxed);
        // A left-click on empty ground (movement input decides).
        let click_outside = crate::ui_state::SHOP_CLOSE.swap(false, Ordering::Relaxed);
        if !active {
            self.open = false;
            self.sounded_open = false;
        } else if shop_edge && !modal {
            self.open = !self.open;
        } else if escape_edge && self.open {
            self.open = false;
        } else if click_outside && self.open && !modal {
            self.open = false;
            log.write("SHOP UI closed by a left-click outside it");
        }
        let mut view = shop::SHOP.view();
        // The session owns this startup-only claim. Spectator start/Watch/AI
        // handoff discard it, so a late build plan cannot open the shop at the
        // first recall/death after takeover. P remains independent of the claim.
        if active
            && view.as_ref().is_some_and(|v| v.manual && v.planned)
            && timing.claim_startup_shop()
        {
            self.open = true;
            self.tab = Tab::Recommended;
            log.write("SHOP UI opened by itself: build plan complete");
        }
        let shown = self.open && !modal && view.is_some();
        // Opened or closed by the player (P, the button row, Esc, a click
        // outside, the close button or the build plan's first opening),
        // this frame or by a window event last frame.
        if self.open != self.sounded_open {
            self.sounded_open = self.open;
            crate::ui_sound::click();
        }
        // motion: pass
        self.pass.frame();
        // motion: S6
        let s6 = crate::hud_motion_pass::s6_shop_entrance(&mut self.pass, shown);
        self.update_pause(
            timing,
            shown && crate::settings::option("shop_pause") == 1.,
            modal,
            log,
        );
        // The buyer only asks while the simulation runs: hold the last
        // in-base answer while the match is paused.
        if let Some(v) = view.as_mut() {
            if timing.phase() == Some(crate::native_timing::Phase::Paused) {
                v.in_base = self.last_in_base;
            } else {
                self.last_in_base = v.in_base;
            }
        }
        crate::ui_state::SHOP_OPEN.store(shown, Ordering::Relaxed);
        if let Ok(mut area) = AREA.lock() {
            *area = shown.then_some(Rect {
                x: WINDOW.0,
                y: WINDOW.1,
                w: WINDOW.2,
                h: WINDOW.3,
            });
        }
        let Some(mut view) = view.filter(|_| shown) else {
            // Write only on a change (this runs every frame).
            crate::ui_root::hide(ctx, PATH);
            SCROLL.store(0, Ordering::Relaxed);
            return Vec::new();
        };
        // Show the result of queued purchases right away: in base the game
        // makes them one per frame (and only after resuming when paused), so
        // prices, dimming and Buy all use the projected inventory and gold.
        self.paused = timing.phase() == Some(crate::native_timing::Phase::Paused);
        self.real = view.live.clone();
        self.pending.clear();
        if view.manual && view.in_base {
            let (projected, bought) = projected(&view);
            view.live = projected;
            self.pending = bought;
        }
        if !ctx.ui_exists(PATH) {
            if self
                .spawn
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            {
                return Vec::new();
            }
            self.spawn = Some(Instant::now());
            if !self.spawn_window(ctx, log) {
                self.open = false;
                log.write("SHOP UI spawn failed");
                return Vec::new();
            }
            log.write("SHOP UI window spawned");
        }
        if !self.registered {
            self.registered = true;
            self.register(ctx);
        }
        crate::ui_root::show(ctx, PATH);
        crate::hud_motion_pass::write(ctx, &mut self.cache, PATH, s6); // motion: S6
        let cursor = keys.cursor.filter(|_| keys.focused);
        refresh_passive_stats(ctx, hud, &view, log);
        let (entries, height) = layout(&view.cat, &self.active);
        let events = self
            .events
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        // A drag's release can land on a button (Buy, a checkbox, a tile):
        // drop clicks while a tile moves and just after it is let go.
        let dragging = self.drag.is_some_and(|d| d.moving)
            || self
                .drag_ended
                .is_some_and(|t| t.elapsed() < Duration::from_millis(150));
        for event in events.into_iter().filter(|_| !dragging) {
            match event {
                Event::Close => self.open = false,
                Event::Tab(tab) => {
                    if self.tab != tab {
                        self.tab = tab;
                        self.scroll = 0.;
                    }
                }
                Event::Build(click) => self.build_click(click, &view, log),
                Event::Filter(i) => {
                    match self.filters.get(i).copied() {
                        Some(None) => self.active.clear(),
                        Some(Some(f)) => {
                            if let Some(at) = self.active.iter().position(|a| *a == f) {
                                self.active.remove(at);
                            } else {
                                self.active.push(f);
                            }
                        }
                        None => {}
                    }
                    self.scroll = 0.;
                }
                Event::Vanilla => {
                    let on = crate::settings::option("shop_vanilla_order") == 1.;
                    crate::settings::set_option("shop_vanilla_order", if on { 0. } else { 1. });
                }
                Event::Pause => {
                    let on = crate::settings::option("shop_pause") == 1.;
                    crate::settings::set_option("shop_pause", if on { 0. } else { 1. });
                }
                Event::QueueBuild => {
                    if !view.manual {
                        self.say(tr(
                            "Manual shopping is off: turn it on in Settings › Combat & casting",
                        ));
                    } else {
                        let added = shop::SHOP.enqueue_back(&view.live.build, |item| {
                            self.choices.get(&item).cloned()
                        });
                        log.write(&format!("SHOP UI queue whole build added={added}"));
                        self.say(if added == 0 {
                            tr("The whole build is already queued or owned").to_owned()
                        } else if added == 1 {
                            tr("Queued 1 item from the build").to_owned()
                        } else {
                            trf("Queued {count} items from the build", &[("count", &added)])
                        });
                    }
                }
                // Picking from the list or Builds into sets the tree root and
                // focus; clicks inside the tree only move the focus (League).
                Event::Tile(i) => self.pick(self.tiles.get(i).copied().flatten()),
                Event::Rec(i) => self.pick(self.recs.get(i).copied()),
                Event::Slot(i) => self.pick(view.live.owned.get(i).copied()),
                Event::Recipe(i) => {
                    if let Some(item) = self.recipe.get(i).copied().flatten() {
                        self.focus = Some(item);
                        if let Some(path) = self.recipes.paths.get(i / RECIPE_COLS) {
                            self.recipes.browsed = path.clone();
                        }
                    }
                }
                Event::RecipePage(next) => {
                    self.recipes.page = if next {
                        self.recipes.page.saturating_add(1)
                    } else {
                        self.recipes.page.saturating_sub(1)
                    };
                    self.recipes.column = 0;
                }
                Event::RecipeColumns(next) => {
                    self.recipes.column = if next {
                        self.recipes.column.saturating_add(1)
                    } else {
                        self.recipes.column.saturating_sub(1)
                    };
                }
                Event::RecipeAuto => {
                    if let Some(root) = self.root {
                        self.choices.remove(&root);
                        self.recipes.browsed.clear();
                        self.recipes.cached = None;
                        self.focus = Some(root);
                        self.say(tr("Automatic cheapest path · applies to new purchases"));
                    }
                }
                Event::RecipeUse(row) => {
                    if let (Some(root), Some(path)) =
                        (self.root, self.recipes.paths.get(row).cloned())
                    {
                        if self.recipes.total() > 1 {
                            self.choices.insert(root, path);
                            self.focus = Some(root);
                            self.say(tr("Chosen path · applies to new purchases"));
                        }
                    }
                }
                // Builds into moves up the tree: the clicked item becomes the root.
                Event::Into(i) => {
                    if let (Some(focus), Some(target)) = (self.focus, self.into.get(i).copied()) {
                        self.recipes.follow(focus, target);
                        self.root = Some(target);
                        self.focus = Some(target);
                    }
                }
                Event::QTile(k) => {
                    let item = self
                        .band
                        .get(k)
                        .copied()
                        .flatten()
                        .and_then(|o| view.orders.get(o));
                    self.pick(item.map(|o| o.item));
                }
                Event::QRemove => {
                    if let Some(o) = self.band_x.take() {
                        self.remove_orders(ctx, hud, &view, &[o], log);
                    }
                }
                Event::QPrev => self.band_first = self.band_first.saturating_sub(QTILES - 1),
                Event::QNext => self.band_first += QTILES - 1,
                Event::Clear => {
                    let all: Vec<usize> = (0..view.orders.len()).collect();
                    self.remove_orders(ctx, hud, &view, &all, log);
                }
                Event::Undo => self.undo_last(log),
                Event::Buy => {
                    if let Some(item) = self.focus {
                        self.buy(&view, item, log);
                    }
                }
            }
        }
        if !self.open {
            ctx.ui_set_visible(PATH, false);
            return Vec::new();
        }
        let notches = SCROLL.swap(0, Ordering::Relaxed);
        // The wheel over the band scrolls it a tile a notch.
        if notches != 0 && Self::hovered(ctx, "bottom", cursor) {
            let n = notches.unsigned_abs() as usize;
            self.band_first = if notches > 0 {
                self.band_first.saturating_sub(n)
            } else {
                self.band_first + n
            };
        }
        if self.tab == Tab::All {
            let grid_notches = if Self::hovered(ctx, "grid_view", cursor) {
                notches
            } else {
                0
            };
            self.scroll = (self.scroll - grid_notches as f32 * NOTCH).clamp(0., max_scroll(height));
        }
        self.update_drag(ctx, hud, &view, keys.raw.0[1], cursor, log);
        // Hover shows a tooltip at the cursor; right-click buys the hovered
        // item, or takes a band tile out of the queue.
        let dragging = self.drag.is_some_and(|d| d.moving);
        let hovered = self.hovered_item(ctx, &view, cursor).filter(|_| !dragging);
        if right_edge && !dragging {
            if let Some(o) = self.band_tile(ctx, cursor).and_then(|k| self.band[k]) {
                self.remove_orders(ctx, hud, &view, &[o], log);
            } else if let Some(item) = hovered {
                self.focus = Some(item);
                self.buy(&view, item, log);
            }
        }
        if self.root.is_none() {
            let first = view
                .live
                .build
                .iter()
                .copied()
                .find(|t| !view.live.owned.contains(t))
                .or(view.live.build.first().copied());
            self.pick(first);
        }
        // The filter column slides out on Recommended and My builds (and
        // back in on All items) over 167 ms; the list and the build plan
        // band move with it (1.7.8-dev4).
        let column = self.motion.value(
            "rail",
            if self.tab == Tab::All {
                RAIL_W as f32
            } else {
                0.
            },
            0.167,
        );
        self.rail = column.round() as i32 - RAIL_W;
        self.render_top(ctx, &view, cursor);
        self.render_rail(ctx, &view, cursor);
        if self.tab != Tab::All {
            self.hide_grid(ctx);
        }
        if self.tab == Tab::Recommended {
            self.render_recommended(ctx, &view, hud, cursor);
        } else {
            self.hide_recommended(ctx);
        }
        if self.tab == Tab::All {
            self.render_grid(ctx, &view, hud, &entries, height, cursor);
        }
        self.use_hint = None;
        if let (Some(root), Some(focus)) = (self.root, self.focus) {
            self.render_detail(ctx, &view, hud, root, focus, cursor, notches);
        }
        // After the detail: its text tooltip includes Use this path.
        self.render_builds(ctx, &view, hud, cursor, log);
        self.render_bottom(ctx, &view, hud, cursor);
        let note = self.tip_note(ctx, &view, cursor);
        self.render_tip(ctx, &view, hud, hovered, cursor, note);
        // Message: fades in over 117 ms, shows for 2.5 s (with Undo, 4 s),
        // disappears at once.
        let undo = self
            .undo
            .as_ref()
            .is_some_and(|u| u.at.elapsed() < UNDO_FOR && u.key == self.match_key);
        let shown_for = if undo {
            UNDO_FOR
        } else {
            Duration::from_millis(2500)
        };
        let toast = self
            .toast
            .as_ref()
            .filter(|(_, at, _)| at.elapsed() < shown_for)
            .cloned();
        self.visible(ctx, "toast", toast.is_some());
        let undo = undo && toast.is_some();
        // A removal's message sits just above the band, with Undo at its end;
        // other messages stay under the Buy button.
        let y = if undo { BAND_Y - 44 } else { BUY_Y as i32 + 54 };
        self.props(ctx, "toast", format!("y: {y}px;"));
        self.props(
            ctx,
            "toast.text",
            format!(
                "width: {}px;",
                if undo { TOAST_W - 126 } else { TOAST_W - 26 }
            ),
        );
        self.props(
            ctx,
            "toast_undo",
            format!("visible: {undo}; y: {y}px; text: {{ color: #fdee00ff; }}"),
        );
        self.visible(ctx, "buy_hint", toast.is_none());
        if let Some((t, at, tone)) = toast {
            let fade = hud_motion::easing((at.elapsed().as_secs_f32() / 0.117).min(1.), true);
            let alpha = (242. * fade).round() as u8;
            self.props(ctx, "toast", format!("color: #~1e1e1d{alpha:02x};"));
            self.props(ctx, "toast.bar", format!("color: #{tone};"));
            self.text(ctx, "toast.text", &t);
        }
        vec![Rect {
            x: WINDOW.0,
            y: WINDOW.1,
            w: WINDOW.2,
            h: WINDOW.3,
        }]
    }

    fn render_top(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        cursor: Option<(f32, f32)>,
    ) {
        let steps = self.pending.len();
        let (text, color, icon) = if !view.manual {
            (
                tr("Manual shopping off · the game auto-buys").to_owned(),
                "ff642eff",
                "ef_unavailable",
            )
        } else if view.in_base && steps > 0 && self.paused {
            (
                if steps == 1 {
                    tr("Paused · 1 purchase applies when the match resumes").to_owned()
                } else {
                    trf(
                        "Paused · {count} purchases apply when the match resumes",
                        &[("count", &steps)],
                    )
                },
                "fdee00ff",
                "ef_clock",
            )
        } else if view.in_base && steps > 0 {
            (
                if steps == 1 {
                    tr("In base · buying 1 step…").to_owned()
                } else {
                    trf("In base · buying {count} steps…", &[("count", &steps)])
                },
                "7fd36bff",
                "ef_recall",
            )
        } else if view.in_base {
            (
                tr("In base · purchases happen now").to_owned(),
                "7fd36bff",
                "ef_recall",
            )
        } else {
            (
                tr("Away · purchases wait for your next base visit").to_owned(),
                "cbc9c7ff",
                "ef_clock",
            )
        };
        // Shrunk to fit its pill in a long language.
        let mut size = PILL_SIZE;
        while size > 11. && crate::hud_style::label_width(&text, size) * 1.06 > PILL_TEXT_W - 4. {
            size -= 1.;
        }
        self.text(ctx, "pill_text", &text);
        self.props(ctx, "pill_text", format!("color: #{color}; size: {size};"));
        self.props(
            ctx,
            "pill_icon",
            format!("color: #{color}; source: \"asset/lt_direct_control/ui/{icon}\";"),
        );
        // Gold left after the projected purchases.
        let gold = if steps > 0 {
            format!("{} → {}", number(self.real.gold), number(view.live.gold))
        } else {
            number(view.live.gold)
        };
        self.props(
            ctx,
            "gold",
            format!("size: {};", if steps > 0 { 19 } else { 24 }),
        );
        self.text(ctx, "gold", &gold);
        // The two options: an outlined icon button, its icon yellow when on;
        // hover lightens the outline. Close is outlined the same way.
        for (node, option) in [("pause", "shop_pause"), ("vanilla", "shop_vanilla_order")] {
            let on = crate::settings::option(option) == 1.;
            self.outlined(ctx, node, cursor);
            self.props(
                ctx,
                &format!("{node}.icon"),
                format!("color: #{};", if on { "fdee00ff" } else { "6f6d6bff" }),
            );
        }
        self.outlined(ctx, "close", cursor);
    }
    /// Names for the window's icon-only buttons (header options, filters,
    /// Use this path), shown in the text tooltip.
    fn window_hint(&self, ctx: &StableClient<'_>, cursor: Option<(f32, f32)>) -> Option<String> {
        if Self::hovered(ctx, "pause", cursor) {
            return Some(tr("Pause while open").to_owned());
        }
        if Self::hovered(ctx, "vanilla", cursor) {
            return Some(tr("Vanilla order").to_owned());
        }
        self.filter_hint
            .clone()
            .or_else(|| self.use_hint.map(str::to_owned))
    }
    /// A small outlined button (header): the outline lightens on hover.
    fn outlined(&mut self, ctx: &mut StableClient<'_>, node: &str, cursor: Option<(f32, f32)>) {
        let hover = Self::hovered(ctx, node, cursor);
        let back = self.tone(node, hover);
        self.props(
            ctx,
            node,
            format!(
                "btn: {{ back_color: #{back:08x}; color: #{}; stroke: 1; }}",
                if hover { "989694ff" } else { "~4b4a49ff" }
            ),
        );
    }

    fn render_rail(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        cursor: Option<(f32, f32)>,
    ) {
        // The open tab's block and yellow bar slide over 167 ms (ease-move).
        let at = self.motion.value("tab", self.tab as u8 as f32, 0.167);
        let x = at * TAB_W as f32;
        let width = tab_x(self.tab as usize + 1) - tab_x(self.tab as usize);
        for node in ["tab_fill", "tab_indicator"] {
            self.props(ctx, node, format!("x: {x:.1}px; width: {width}px;"));
        }
        for (i, (node, tab)) in [
            ("tab_rec", Tab::Recommended),
            ("tab_all", Tab::All),
            ("tab_builds", Tab::Builds),
        ]
        .into_iter()
        .enumerate()
        {
            let on = self.tab == tab;
            let color = if on { "eeececff" } else { "6f6c68ff" };
            // Icon and name centred in the tab.
            let text = match tab {
                Tab::Recommended => tr("Recommended"),
                Tab::All => tr("All items"),
                Tab::Builds => tr("My builds"),
            };
            let tab_w = tab_x(i + 1) - tab_x(i);
            // Centred by the label's width as the game draws it; the label
            // box runs to the tab's end so the name never wraps.
            let text_w = (crate::hud_style::label_width(text, 16.).ceil() as i32).min(tab_w - 40);
            let left = ((tab_w - 26 - text_w) / 2).max(4);
            self.props(
                ctx,
                &format!("{node}.label"),
                format!(
                    "x: {}px; width: {}px; color: #{color};",
                    left + 26,
                    tab_w - left - 28
                ),
            );
            self.props(
                ctx,
                &format!("{node}.icon"),
                format!("x: {left}px; color: #{color};"),
            );
        }
        // Stat filters present in this item set, in their groups. Counts
        // (in the hover name) show how many items would remain if that
        // filter were added to the ticked ones.
        let matching = |extra: Option<usize>, active: &[usize]| {
            view.cat
                .iter()
                .filter(|item| item.enabled)
                .filter(|item| active.iter().chain(extra.iter()).all(|f| has(item, *f)))
                .count()
        };
        let present = |f: usize| view.cat.iter().any(|item| item.enabled && has(item, f));
        let groups: Vec<Vec<usize>> = FILTER_GROUPS
            .iter()
            .map(|g| {
                g.iter()
                    .copied()
                    .filter(|f| present(*f))
                    .collect::<Vec<_>>()
            })
            .filter(|g| !g.is_empty())
            .collect();
        self.filters = std::iter::once(None)
            .chain(groups.iter().flatten().copied().map(Some))
            .take(FILTERS)
            .collect();
        // Shown while it slides out, fading to nothing before the icons
        // would cross the window's left edge (the window does not clip).
        let fade = ((self.rail + 12) as f32 / 12.).clamp(0., 1.);
        let show = fade > 0.;
        let dx = self.rail;
        self.props(
            ctx,
            "rail_rule",
            format!("visible: {show}; x: {}px;", RAIL_W + dx),
        );
        // Each button's top, and a short line before each group.
        let mut tops = vec![FILTER_Y];
        let mut seps = Vec::new();
        let mut y = FILTER_Y + FILTER_STEP;
        for g in &groups {
            seps.push(y + (FILTER_GAP - 2) / 2);
            y += FILTER_GAP;
            for _ in g {
                tops.push(y);
                y += FILTER_STEP;
            }
        }
        for i in 0..FILTER_GROUPS.len() {
            match seps.get(i).filter(|_| show) {
                Some(y) => self.props(
                    ctx,
                    &format!("fsep{i}"),
                    format!("visible: true; x: {}px; y: {y}px;", 14 + dx),
                ),
                None => self.visible(ctx, &format!("fsep{i}"), false),
            }
        }
        let active = self.active.clone();
        self.filter_hint = None;
        for i in 0..FILTERS {
            let node = format!("filter{i}");
            match self.filters.get(i).copied().filter(|_| show) {
                Some(f) => {
                    let top = tops.get(i).copied().unwrap_or(FILTER_Y);
                    let (name, count, on) = match f {
                        None => (tr("All"), matching(None, &[]), active.is_empty()),
                        Some(f) => (
                            tr(STAT_FILTERS[f].0),
                            matching(Some(f), &active),
                            active.contains(&f),
                        ),
                    };
                    // Ticked: a light square behind the icon at full
                    // brightness. Others dimmed; dimmer when none would remain.
                    let alpha = if on {
                        255.
                    } else if count == 0 {
                        51.
                    } else {
                        140.
                    };
                    let alpha = format!("{:02x}", (alpha * fade).round() as u8);
                    for j in 0..STAT_ICONS.len() {
                        let shown = f == Some(j);
                        self.props(
                            ctx,
                            &format!("ficon{i}_{j}"),
                            format!(
                                "visible: {shown}; x: {}px; y: {}px; color: #ffffff{alpha};",
                                16 + dx,
                                top + 8
                            ),
                        );
                    }
                    self.props(
                        ctx,
                        &format!("{node}.all"),
                        format!("visible: {}; color: #eeecec{alpha};", f.is_none()),
                    );
                    let hover = Self::hovered(ctx, &node, cursor);
                    let t = self.motion.tonal(&format!("f{i}"), f32::from(on), 0.083);
                    let peak = (61. * fade).round() as u32;
                    let back = hud_motion::color(0xeeec_ec00, 0xeeec_ec00 | peak, t);
                    let back = if hover && !on {
                        "eeecec1f".to_owned()
                    } else {
                        back
                    };
                    self.props(
                        ctx,
                        &node,
                        format!(
                            "visible: true; x: {}px; y: {top}px; btn: {{ back_color: #{back}; }}",
                            6 + dx
                        ),
                    );
                    if hover {
                        self.filter_hint = Some(format!("{name} · {count}"));
                    }
                }
                None => {
                    self.visible(ctx, &node, false);
                    for j in 0..STAT_ICONS.len() {
                        self.props(ctx, &format!("ficon{i}_{j}"), "visible: false;".into());
                    }
                }
            }
        }
    }

    /// Tile badge: a queue position, or nothing.
    fn badge(view: &shop::View, item: usize) -> String {
        view.queue
            .iter()
            .position(|q| *q == item)
            .map_or(String::new(), |n| (n + 1).to_string())
    }

    fn render_grid(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        entries: &[(Entry, i32, f32)],
        height: f32,
        cursor: Option<(f32, f32)>,
    ) {
        let scroll = self.scroll;
        let visible = entries.iter().filter(|(e, _, top)| {
            let h = if matches!(e, Entry::Head(_)) {
                HEAD_H
            } else {
                TILE_H
            };
            let y = VIEW_TOP + top - scroll;
            y + h > VIEW_TOP && y < VIEW_BOTTOM
        });
        let mut tiles = vec![None; TILES];
        let (mut t, mut h) = (0, 0);
        for (entry, x, top) in visible {
            let y = VIEW_TOP + top - self.scroll;
            match *entry {
                Entry::Head(tier) if h < HEADS => {
                    let node = format!("head{h}");
                    self.props(
                        ctx,
                        &node,
                        format!("visible: true; x: {}px; y: {y:.1}px;", GRID_X + self.rail),
                    );
                    let name = match tier {
                        0 => tr("LEVEL 1 · BASE PARTS").to_owned(),
                        t => trf("LEVEL {level}", &[("level", &(t + 1))]),
                    };
                    self.text(ctx, &format!("{node}.text"), &name);
                    h += 1;
                }
                Entry::Tile(item) if t < TILES => {
                    let node = format!("tile{t}");
                    let key = view.cat[item].key.clone();
                    let hover = Self::hovered(ctx, &node, cursor);
                    let back = self.tone(&format!("tile{item}"), hover);
                    let selected = self.root == Some(item);
                    let x = x + self.rail;
                    self.props(ctx, &node, format!("visible: true; x: {x}px; y: {y:.1}px; btn: {{ back_color: #{back:08x}; color: #{}; stroke: {}; }}", if selected { SELECTED } else if hover { "ffffffff" } else { "00000000" }, if selected { 2 } else { u32::from(hover) }));
                    self.icon(ctx, &format!("{node}.icon"), hud, Some(&key));
                    let badge = Self::badge(view, item);
                    // Item list: items you cannot buy right now (gold or a
                    // full inventory) are dimmed, owned or not: another copy
                    // can be bought.
                    let dim = !self.buyable(view, item);
                    self.tint(ctx, &format!("{node}.icon"), dim);
                    // League price: gold still needed; red when not affordable now.
                    self.price_label(ctx, &format!("{node}.price"), view, item);
                    // Only a queue position is badged; owned items look normal.
                    self.visible(ctx, &format!("{node}.badge"), !badge.is_empty());
                    self.visible(ctx, &format!("{node}.badge_text"), !badge.is_empty());
                    self.visible(ctx, &format!("{node}.badge_check"), false);
                    self.text(ctx, &format!("{node}.badge_text"), &badge);
                    tiles[t] = Some(item);
                    t += 1;
                }
                _ => {}
            }
        }
        for i in h..HEADS {
            self.visible(ctx, &format!("head{i}"), false);
        }
        for i in t..TILES {
            self.visible(ctx, &format!("tile{i}"), false);
        }
        self.tiles = tiles;
        let max = max_scroll(height);
        let view_h = VIEW_BOTTOM - VIEW_TOP;
        let thumb = if max > 0. {
            (view_h * view_h / (height + 16.)).max(40.)
        } else {
            view_h
        };
        let y = VIEW_TOP
            + if max > 0. {
                (view_h - thumb) * self.scroll / max
            } else {
                0.
            };
        self.props(
            ctx,
            "scroll_thumb",
            format!("visible: {}; y: {y:.1}px; height: {thumb:.1}px;", max > 0.),
        );
        self.visible(ctx, "scroll_track", max > 0.);
    }
    fn hide_grid(&mut self, ctx: &mut StableClient<'_>) {
        for i in 0..HEADS {
            self.visible(ctx, &format!("head{i}"), false);
        }
        for i in 0..TILES {
            self.visible(ctx, &format!("tile{i}"), false);
        }
        self.tiles = vec![None; TILES];
        self.visible(ctx, "scroll_thumb", false);
        self.visible(ctx, "scroll_track", false);
    }
    fn tone(&mut self, key: &str, hover: bool) -> u32 {
        // Hover tint over 100 ms (tonal).
        let h = self
            .motion
            .tonal(&format!("h_{key}"), f32::from(hover), 0.1);
        u32::from_str_radix(
            &hud_motion::color(0x0000_0000, crate::ui_theme::tone(0x3a38_37ff), h),
            16,
        )
        .unwrap_or(0)
    }

    fn render_recommended(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        cursor: Option<(f32, f32)>,
    ) {
        // Without the filter column the list starts at the window's edge.
        let (x, w) = (GRID_X + self.rail, GRID_W - self.rail);
        self.props(ctx, "rec_head", format!("visible: true; x: {x}px;"));
        self.text(ctx, "rec_note", tr("The game's build list for your champion. Click a row for details; Buy or right-click to buy it, or queue the whole build in order."));
        // A thin grey outline (1.7.8-dev4: Buy stays the one yellow
        // action); hover lightens it.
        let hover = Self::hovered(ctx, "queue_build", cursor);
        let back = self.tone("queue_build", hover);
        self.props(
            ctx,
            "queue_build",
            format!("visible: true; btn: {{ back_color: #{back:08x}; color: #{}; stroke: 1; }} text: {{ color: #eeececff; }}", if hover { "989694ff" } else { "6f6d6bff" }),
        );
        self.recs = view.live.build.iter().copied().take(RECS).collect();
        // The note under the last row, when it fits above the band.
        let note_y = REC_Y + self.recs.len() as i32 * REC_STEP + 6;
        self.props(
            ctx,
            "rec_note",
            format!(
                "visible: {}; x: {x}px; y: {note_y}px; width: {w}px;",
                note_y as f32 + 40. <= VIEW_BOTTOM
            ),
        );
        for i in 0..RECS {
            let node = format!("rec{i}");
            let Some(item) = self.recs.get(i).copied() else {
                self.visible(ctx, &node, false);
                continue;
            };
            let key = view.cat[item].key.clone();
            let name = self.name(ctx, hud, &key);
            self.props(
                ctx,
                &node,
                format!("visible: true; x: {x}px; width: {w}px;"),
            );
            self.props(ctx, &format!("{node}.plate"), format!("width: {w}px;"));
            self.props(
                ctx,
                &format!("{node}.state"),
                format!("x: {}px; width: {}px;", w - 276, GRID_W - 312),
            );
            self.icon(ctx, &format!("{node}.icon"), hud, Some(&key));
            self.text(ctx, &format!("{node}.name"), &format!("{}. {name}", i + 1));
            // The build wants one copy: owned means complete.
            let plan = if view.live.owned.contains(&item) {
                None
            } else {
                match self.purchase_offer(view, item) {
                    shop::Offer::Plan(steps) => Some(steps),
                    _ => None,
                }
            };
            let (sub, state) = match &plan {
                None if view.live.owned.contains(&item) => {
                    (tr("Complete").to_owned(), tr("Owned").to_owned())
                }
                None => (tr("No free slot").to_owned(), String::new()),
                Some(steps) => {
                    let total: usize = steps.iter().map(|s| view.cat[s.item()].price).sum();
                    let next = view.cat[steps[0].item()].key.clone();
                    let next_name = self.name(ctx, hud, &next);
                    (
                        {
                            let gold = format!(
                                "<#{}>{}<>",
                                if view.live.gold >= total {
                                    "fdee00ff"
                                } else {
                                    "ff642eff"
                                },
                                number(total)
                            );
                            if steps.len() == 1 {
                                trf("Need {gold} · 1 step", &[("gold", &gold)])
                            } else {
                                trf(
                                    "Need {gold} · {count} steps",
                                    &[("gold", &gold), ("count", &steps.len())],
                                )
                            }
                        },
                        trf(
                            "Next: {item} · {price}",
                            &[
                                ("item", &next_name),
                                ("price", &number(view.cat[steps[0].item()].price)),
                            ],
                        ),
                    )
                }
            };
            self.text(ctx, &format!("{node}.sub"), &sub);
            self.text(ctx, &format!("{node}.state"), &state);
            let hover = Self::hovered(ctx, &node, cursor);
            let selected = self.root == Some(item);
            self.props(
                ctx,
                &node,
                format!(
                    "btn: {{ color: #{}; stroke: {}; }}",
                    if selected {
                        SELECTED
                    } else if hover {
                        "ffffffff"
                    } else {
                        "00000000"
                    },
                    if selected { 2 } else { u32::from(hover) }
                ),
            );
        }
    }
    fn hide_recommended(&mut self, ctx: &mut StableClient<'_>) {
        self.visible(ctx, "queue_build", false);
        self.visible(ctx, "rec_head", false);
        self.visible(ctx, "rec_note", false);
        for i in 0..RECS {
            self.visible(ctx, &format!("rec{i}"), false);
        }
        self.recs.clear();
    }

    /// Explicit item choice first; focused components can use its prefix.
    fn chosen_path(&self, item: usize) -> Option<Vec<usize>> {
        self.choices.get(&item).cloned().or_else(|| {
            let path = self.choices.get(&self.root?)?;
            let at = path.iter().position(|i| *i == item)?;
            Some(path[..=at].to_vec())
        })
    }

    fn purchase_offer(&self, view: &shop::View, item: usize) -> shop::Offer {
        match self.chosen_path(item) {
            Some(path) => offer_path(view, item, Some(&path)),
            None => offer(view, item),
        }
    }

    /// Enough gold for the complete remaining purchase and a usable slot.
    fn buyable(&self, view: &shop::View, item: usize) -> bool {
        self.remaining(view, item)
            .is_some_and(|t| view.live.gold >= t)
    }
    /// Dim an item icon (35%) or show it normally.
    fn tint(&mut self, ctx: &mut StableClient<'_>, node: &str, dim: bool) {
        self.props(
            ctx,
            node,
            format!("color: #{};", if dim { "ffffff59" } else { "ffffffff" }),
        );
    }
    /// Gold one more Buy of `item` still needs from what the champion owns
    /// (League's shop price), after the orders already queued. None when
    /// unreachable or blocked. Existing copies do not block another Buy.
    fn remaining(&self, view: &shop::View, item: usize) -> Option<usize> {
        match self.purchase_offer(view, item) {
            shop::Offer::Plan(steps) => Some(steps.iter().map(|s| view.cat[s.item()].price).sum()),
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_detail(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        root: usize,
        focus: usize,
        cursor: Option<(f32, f32)>,
        notches: i32,
    ) {
        // Builds into: what the focused item can become.
        self.into = view.cat[focus].next.iter().copied().take(INTO).collect();
        self.visible(ctx, "into_none", self.into.is_empty());
        for i in 0..INTO {
            let node = format!("into{i}");
            let Some(next) = self.into.get(i).copied() else {
                self.visible(ctx, &node, false);
                continue;
            };
            self.visible(ctx, &node, true);
            let k = view.cat[next].key.clone();
            self.icon(ctx, &format!("{node}.icon"), hud, Some(&k));
            let have = view.live.owned.contains(&next);
            let dim = have || !self.buyable(view, next);
            self.tint(ctx, &format!("{node}.icon"), dim);
            self.visible(ctx, &format!("{node}.check"), have);
            self.price_label(ctx, &format!("{node}.price"), view, next);
            let hover = Self::hovered(ctx, &node, cursor);
            let back = self.tone(&format!("i{i}"), hover);
            self.props(ctx, &node, format!("btn: {{ back_color: #{back:08x}; }}"));
        }
        // Full structural chains, including ancestors of owned items. Separate
        // rows are alternatives (OR), not components to combine. Purchases
        // use the chosen chain, or automatic cheapest planning by default.
        let chosen = self.choices.get(&root).cloned();
        let auto = self.recipes.prepare(view, root, chosen.as_deref());
        self.recipe = self.recipes.cells();
        let total = self.recipes.total();
        let branched = self.recipes.branched();
        self.text(
            ctx,
            "recipe_head",
            if branched {
                tr("UPGRADE PATHS")
            } else {
                tr("RECIPE")
            },
        );
        let first = self.recipes.page * RECIPE_ROWS;
        self.text(
            ctx,
            "recipe_pages",
            &format!(
                "{}–{}/{}",
                first + 1,
                first + self.recipes.paths.len(),
                total
            ),
        );
        self.visible(ctx, "recipe_pages", total > RECIPE_ROWS);
        self.recipe_control(
            ctx,
            "recipe_prev",
            "<",
            total > RECIPE_ROWS,
            self.recipes.page > 0,
            cursor,
        );
        self.recipe_control(
            ctx,
            "recipe_next",
            ">",
            total > RECIPE_ROWS,
            first.saturating_add(RECIPE_ROWS) < total,
            cursor,
        );
        self.recipe_choice(
            ctx,
            "recipe_auto",
            tr("Automatic (cheapest)"),
            branched,
            chosen.is_none(),
            cursor,
        );
        let max_len = self.recipes.paths.iter().map(Vec::len).max().unwrap_or(0);
        let detailed = self.recipes.detailed();
        let columns = self.recipes.columns();
        let column = self.recipes.column * columns;
        let steps_y = if branched { RECIPE_Y + 8. } else { RECIPE_Y };
        self.props(
            ctx,
            "recipe_steps",
            format!("x: {STEPS_X}px; y: {steps_y:.0}px; width: {STEPS_W}px; height: 24px;"),
        );
        for node in ["recipe_left", "recipe_right"] {
            self.props(ctx, node, format!("y: {steps_y:.0}px; height: 24px;"));
        }
        self.text(
            ctx,
            "recipe_steps",
            &trf(
                "Steps {first}–{last} / {total}",
                &[
                    ("first", &(column + 1)),
                    ("last", &(column + columns).min(max_len)),
                    ("total", &max_len),
                ],
            ),
        );
        self.visible(ctx, "recipe_steps", max_len > columns);
        self.recipe_control(
            ctx,
            "recipe_left",
            "<",
            max_len > columns,
            self.recipes.column > 0,
            cursor,
        );
        self.recipe_control(
            ctx,
            "recipe_right",
            ">",
            max_len > columns,
            self.recipes.column < self.recipes.max_column(),
            cursor,
        );
        for row in 0..RECIPE_ROWS {
            let path = self.recipes.paths.get(row);
            let automatic = path.is_some_and(|p| !auto.is_empty() && p.ends_with(&auto));
            let browsed = path.is_some_and(|p| {
                !self.recipes.browsed.is_empty() && p.ends_with(&self.recipes.browsed)
            });
            let mut label = if row == 0 {
                trf("Path {n}", &[("n", &(first + row + 1))])
            } else {
                trf("OR · Path {n}", &[("n", &(first + row + 1))])
            };
            if let Some(path) = path {
                let (cost, _) = recipe_cost(view, path);
                label.push_str(" · ");
                label.push_str(&trf("Need {gold}", &[("gold", &number(cost))]));
            }
            for (on, note) in [
                (automatic, tr("Auto-buy")),
                (browsed && max_len <= columns, tr("Browsed")),
                (column >= path.map_or(0, Vec::len), tr("Earlier steps")),
            ] {
                if on {
                    label.push_str(" · ");
                    label.push_str(note);
                }
            }
            let selected = path.is_some_and(|p| chosen.as_ref() == Some(p));
            let show = branched && path.is_some();
            self.visible(
                ctx,
                &format!("recipe_path{row}"),
                detailed && path.is_some(),
            );
            self.text(ctx, &format!("recipe_path{row}"), &label);
            self.props(
                ctx,
                &format!("recipe_path{row}"),
                format!("color: #{};", if automatic { GOOD } else { INFO }),
            );
            self.props(
                ctx,
                &format!("recipe_path{row}"),
                format!(
                    "y: {:.0}px; width: {}px;",
                    self.recipes.paths_y() + row as f32 * RECIPE_ROW_H,
                    if !branched && max_len > columns {
                        STEPS_X - SIDE_X - 4
                    } else if branched {
                        USE_X - SIDE_X - 8
                    } else {
                        SIDE_W
                    }
                ),
            );
            // Use this path: a tick button, named on hover.
            let node = format!("recipe_use{row}");
            self.recipe_choice(ctx, &node, "", show, selected, cursor);
            self.props(
                ctx,
                &format!("{node}.check"),
                format!(
                    "color: #{};",
                    if selected { "1c1a18ff" } else { "eeececff" }
                ),
            );
            if show && Self::hovered(ctx, &node, cursor) {
                self.use_hint = Some(if selected {
                    tr("Selected path")
                } else {
                    tr("Use this path")
                });
            }
            let y = self.recipes.item_y(row * RECIPE_COLS) + 8.;
            self.props(ctx, &node, format!("x: {USE_X}px; y: {y:.0}px;"));
        }
        // Give alternate paths room while retaining the existing detail area.
        let buy_y = self.recipes.buy_y();
        let shift = buy_y - BUY_Y;
        for (node, y) in [
            ("buy", buy_y),
            ("buy_hint", buy_y + 56.),
            ("toast", buy_y + 54.),
            ("d_rule", DETAIL_Y + shift - 12.),
            ("d_frame", DETAIL_Y + shift),
            ("d_icon", DETAIL_Y + shift + 1.),
            ("d_name", DETAIL_Y + shift - 2.),
            ("d_cost", DETAIL_Y + shift + 30.),
            ("d_tags", DETAIL_Y + shift + TAGS_DY),
        ] {
            self.props(ctx, node, format!("y: {y:.0}px;"));
        }
        for i in 0..RECIPE {
            let node = format!("recipe{i}");
            let col = i % RECIPE_COLS;
            let y = self.recipes.item_y(i);
            self.props(ctx, &node, format!("y: {y:.0}px;"));
            if col + 1 < RECIPE_COLS {
                self.props(
                    ctx,
                    &format!("recipe_link{i}"),
                    format!("y: {:.0}px;", y + 20.),
                );
                let linked = self.recipe.get(i).copied().flatten().is_some()
                    && self.recipe.get(i + 1).copied().flatten().is_some();
                self.visible(ctx, &format!("recipe_link{i}"), linked);
                if linked {
                    let from = self.recipe[i].unwrap();
                    let to = self.recipe[i + 1].unwrap();
                    let automatic = branched && auto.windows(2).any(|edge| edge == [from, to]);
                    self.props(
                        ctx,
                        &format!("recipe_link{i}"),
                        format!("color: #{};", if automatic { GOOD } else { "~4b4a49ff" }),
                    );
                }
            }
            let Some(step) = self.recipe.get(i).copied().flatten() else {
                self.visible(ctx, &node, false);
                continue;
            };
            self.visible(ctx, &node, true);
            let k = view.cat[step].key.clone();
            self.icon(ctx, &format!("{node}.icon"), hud, Some(&k));
            let have = view.live.owned.contains(&step);
            // Each part shows the remaining cost along THIS row's prefix.
            let path = &self.recipes.paths[i / RECIPE_COLS];
            let at = column + col;
            let (cost, affordable) = recipe_cost(view, &path[..=at]);
            let shown = if have { view.cat[step].price } else { cost };
            self.text(ctx, &format!("{node}.price"), &number(shown));
            let color = if have {
                "989694ff"
            } else if affordable {
                INFO
            } else {
                BAD
            };
            self.props(ctx, &format!("{node}.price"), format!("color: #{color};"));
            let frame = if step == focus { SELECTED } else { "~4b4a49ff" };
            self.props(ctx, &format!("{node}.frame"), format!("color: #{frame};"));
            // Owned: dimmed with a tick. Not buyable now: dimmed, no tick.
            let dim = have || !affordable;
            self.tint(ctx, &format!("{node}.icon"), dim);
            self.visible(ctx, &format!("{node}.check"), have);
            let hover = Self::hovered(ctx, &node, cursor);
            let back = self.tone(&format!("r{i}"), hover);
            self.props(ctx, &node, format!("btn: {{ back_color: #{back:08x}; }}"));
        }
        // The focused item's name is already shown in the detail heading.
        let key = view.cat[focus].key.clone();
        let name = self.name(ctx, hud, &key);
        // Orders of this item still waiting (duplicates of parts are allowed).
        let queued = view.queue.iter().filter(|q| **q == focus).count();
        let offer = self.purchase_offer(view, focus);
        let buying = matches!(offer, shop::Offer::Owned)
            && !self.real.owned.contains(&focus)
            && self.pending.contains(&focus);
        let (label, enabled, back, hint) = if !view.manual {
            (
                tr("Manual shopping off").to_owned(),
                false,
                "~3a3837ff",
                tr("The game is auto-buying for this champion.").to_owned(),
            )
        } else if buying {
            (
                tr("Purchasing").to_owned(),
                false,
                "~3a3837ff",
                if self.paused {
                    tr("Applies when the match resumes.").to_owned()
                } else {
                    tr("Arrives within a moment.").to_owned()
                },
            )
        } else {
            match &offer {
                shop::Offer::Owned => (
                    tr("Unavailable").to_owned(),
                    false,
                    "~3a3837ff",
                    String::new(),
                ),
                shop::Offer::Blocked => (
                    trf(
                        "No free slot · {used}/{slots}",
                        &[("used", &view.live.owned.len()), ("slots", &view.capacity)],
                    ),
                    false,
                    "~3a3837ff",
                    if chosen.is_some() {
                        tr("Chosen path needs a free slot; other components stay in your bag.")
                            .into()
                    } else {
                        String::new()
                    },
                ),
                shop::Offer::Plan(steps) => {
                    let total: usize = steps.iter().map(|s| view.cat[s.item()].price).sum();
                    let first = view.cat[steps[0].item()].price;
                    let again = queued > 0 || view.live.owned.contains(&focus);
                    let price = number(total);
                    let label = if view.in_base && view.live.gold >= first {
                        trf("Purchase · {price}", &[("price", &price)])
                    } else if again {
                        trf("Queue another · {price}", &[("price", &price)])
                    } else {
                        trf("Queue · {price}", &[("price", &price)])
                    };
                    let back = GOOD;
                    let hint = if branched && queued > 0 {
                        tr("Queued purchases keep their path. Remove and requeue to change it.")
                    } else if chosen.is_some() && view.in_base {
                        tr("Chosen path · purchases follow it through completion.")
                    } else if chosen.is_some() {
                        tr("Chosen path · completes at your next base visit.")
                    } else if view.in_base {
                        tr("Right-click any item to buy it. Purchases are final.")
                    } else {
                        tr("Completes automatically at your next base visit.")
                    };
                    (label, true, back, hint.to_owned())
                }
            }
        };
        let size = if crate::hud_style::width(&label, 18.) <= (SIDE_W - 24) as f32 {
            18
        } else {
            15
        };
        // Outlined (1.7.8-dev3): yellow when it acts, grey when it cannot;
        // hover tints the inside.
        let hover = enabled && Self::hovered(ctx, "buy", cursor);
        let accent = if enabled { back } else { "6f6d6bff" };
        let tint = hud_motion::color(
            0xfdee_0000,
            0xfdee_0026,
            self.motion.tonal("buy", f32::from(hover), 0.1),
        );
        self.props(ctx, "buy", format!("ignore_event: {}; btn: {{ back_color: #{tint}; color: #{accent}; stroke: 2; }} text: {{ text: {}; size: {size}; color: #{accent}; }}", !enabled, json(&label)));
        self.text(ctx, "buy_hint", &hint);
        // Detail: the focused item's price, tags, stats and effect.
        self.icon(ctx, "d_icon", hud, Some(&key));
        self.text(ctx, "d_name", &name);
        let cost = match self.remaining(view, focus) {
            Some(t) => format!(
                "{}    {}",
                trf(
                    "Need {gold}",
                    &[(
                        "gold",
                        &format!(
                            "<#{}>{}<>",
                            if view.live.gold >= t {
                                "fdee00ff"
                            } else {
                                "ff642eff"
                            },
                            number(t)
                        )
                    )]
                ),
                trf(
                    "Step price {price}",
                    &[("price", &number(view.cat[focus].price))]
                )
            ),
            None if view.live.owned.contains(&focus) => format!(
                "{}    {}",
                tr("Owned"),
                trf(
                    "Step price {price}",
                    &[("price", &number(view.cat[focus].price))]
                )
            ),
            None => trf(
                "Step price {price}",
                &[("price", &number(view.cat[focus].price))],
            ),
        };
        self.text(ctx, "d_cost", &cost);
        let tags = (0..STAT_FILTERS.len())
            .filter(|f| has(&view.cat[focus], *f))
            .take(3)
            .map(|f| {
                format!(
                    "{} {}",
                    STAT_ICONS[f].inline(),
                    tr(STAT_FILTERS[f].0).to_uppercase()
                )
            })
            .chain(std::iter::once(trf(
                "LEVEL {level}",
                &[("level", &(view.cat[focus].tier + 1))],
            )))
            .collect::<Vec<_>>()
            .join("  ·  ");
        self.text(ctx, "d_tags", &tags);
        let body_y = BODY_Y + shift;
        let body = self.bodies.get(&key).cloned().unwrap_or_default();
        let height = (BODY_BOTTOM - body_y).max(LINE_H);
        self.description.prepare(&key, &body, height);
        self.props(
            ctx,
            "d_view",
            format!("y: {body_y:.0}px; height: {height:.0}px;"),
        );
        if Self::hovered(ctx, "d_view", cursor) {
            self.description.scroll(notches);
        }
        self.props(
            ctx,
            "d_body",
            format!("y: {body_y:.0}px; height: {height:.0}px;"),
        );
        self.text(ctx, "d_body", &self.description.text());
        let max = self.description.max();
        self.visible(ctx, "d_scroll_track", max > 0);
        self.visible(ctx, "d_scroll_thumb", max > 0);
        if max > 0 {
            let thumb = (height * self.description.page as f32
                / self.description.lines.len() as f32)
                .max(24.)
                .min(height);
            let y = body_y + (height - thumb) * self.description.first as f32 / max as f32;
            self.props(
                ctx,
                "d_scroll_track",
                format!("y: {body_y:.0}px; height: {height:.0}px;"),
            );
            self.props(
                ctx,
                "d_scroll_thumb",
                format!("y: {y:.1}px; height: {thumb:.1}px;"),
            );
        }
    }

    fn recipe_choice(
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

    fn recipe_control(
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
    fn price_label(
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

    /// Wrap to `width` and cut to `lines` with an ellipsis.
    fn clip(body: &str, width: f32, lines: usize) -> (String, usize) {
        let (wrapped, n) = crate::hud_style::wrap(body, BODY_SIZE, width);
        if n <= lines {
            return (wrapped, n);
        }
        let mut cut: Vec<&str> = wrapped.lines().take(lines).collect();
        let last = format!("{}…", cut.pop().unwrap_or(""));
        cut.push(&last);
        (cut.join("\n"), lines)
    }

    /// Hover tooltip next to the cursor while it stays over an item
    /// (enters over 117 ms, disappears in one frame).
    fn render_tip(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        item: Option<usize>,
        cursor: Option<(f32, f32)>,
        // Band and card lines (`tip_note`): a price line, notes above the text.
        note: Option<(Option<String>, String)>,
    ) {
        let (Some(item), Some((cx, cy))) = (item, cursor) else {
            self.tip = None;
            self.visible(ctx, "tip", false);
            return;
        };
        if self.tip.is_none_or(|(old, _)| old != item) {
            self.tip = Some((item, Instant::now()));
        }
        let key = view.cat[item].key.clone();
        let name = self.name(ctx, hud, &key);
        let mut body = self.bodies.get(&key).cloned().unwrap_or_default();
        let (price_note, notes) = note.unwrap_or_default();
        if !notes.is_empty() {
            body = format!("{notes}\n\n{body}").trim_end().to_owned();
        }
        let (text, lines) = Self::clip(&body, TIP_W as f32 - 32., 14);
        let height = if body.is_empty() {
            80.
        } else {
            94. + lines as f32 * LINE_H
        };
        // Below-right of the pointer, flipped to stay on screen.
        let mut x = cx + 18.;
        let mut y = cy + 22.;
        if x + TIP_W as f32 > 1910. {
            x = cx - 18. - TIP_W as f32;
        }
        if y + height > 1070. {
            y = (cy - 12. - height).max(10.);
        }
        let fade = self.tip.map_or(1., |(_, at)| {
            hud_motion::easing((at.elapsed().as_secs_f32() / 0.117).min(1.), true)
        });
        let alpha = (217. * fade).round() as u8;
        self.props(
            ctx,
            "tip",
            format!(
                "visible: true; x: {:.0}px; y: {:.0}px; height: {height:.0}px; color: #~1e1e1d{alpha:02x};",
                x - WINDOW.0,
                y - WINDOW.1
            ),
        );
        self.icon(ctx, "tip.art", hud, Some(&key));
        self.text(ctx, "tip.title", &name);
        let price = match self.remaining(view, item) {
            _ if price_note.is_some() => price_note.unwrap_or_default(),
            Some(t) if !view.live.owned.contains(&item) => format!(
                "<#{}>{}<>",
                if view.live.gold >= t {
                    "fdee00ff"
                } else {
                    "ff642eff"
                },
                number(t)
            ),
            _ if view.live.owned.contains(&item) => tr("Owned").to_owned(),
            _ => number(view.cat[item].price),
        };
        self.text(ctx, "tip.price", &price);
        self.visible(ctx, "tip.rule", !body.is_empty());
        self.props(
            ctx,
            "tip.body",
            format!("height: {:.0}px;", lines as f32 * LINE_H + 4.),
        );
        self.text(ctx, "tip.body", &text);
    }
}

fn number(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl ShopUi {
    /// Build the window (hidden, as its template is); its clicks register
    /// on the first opening.
    fn spawn_window(&mut self, ctx: &mut StableClient<'_>, _log: &Logger) -> bool {
        self.cache.clear();
        self.registered = false;
        ctx.ui_spawn_source("ingame", &crate::ui_theme::themed(&template())) && ctx.ui_exists(PATH)
    }
}
impl crate::prewarm::Prespawn for ShopUi {
    fn built(&self, ctx: &StableClient<'_>) -> bool {
        ctx.ui_exists(PATH)
    }
    fn prespawn(&mut self, ctx: &mut StableClient<'_>, log: &Logger) -> bool {
        let ok = self.spawn_window(ctx, log);
        log.write(&format!("SHOP UI window spawned ahead ok={ok}"));
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_stat_filter_has_an_icon() {
        assert_eq!(STAT_ICONS.len(), STAT_FILTERS.len());
    }

    #[test]
    fn every_stat_filter_is_in_one_group() {
        let mut all: Vec<usize> = FILTER_GROUPS
            .iter()
            .flat_map(|g| g.iter().copied())
            .collect();
        all.sort_unstable();
        assert_eq!(all, (0..STAT_FILTERS.len()).collect::<Vec<_>>());
        assert_eq!(FILTERS, 1 + STAT_FILTERS.len());
    }

    #[test]
    fn effect_text_gives_filters_from_its_first_plain_paragraph_only() {
        let icon = |tag: &str| format!("<i#asset/base/ui/banpick/champion_stat_icon:{tag}>");
        let pen = icon("armor_pen_0");
        // The Riot pack's Voltaic Cyclosword, in English and in Japanese
        // (where the line starts with its number's colour).
        let en = format!(
            "\nGain <#ffdd8eff>12 {pen} Lethality<>.\n\n<#ff7a3eff>Energized<>: Moving charges it."
        );
        assert_eq!(passive_filters(&en), vec![10]);
        let ja =
            format!("\n<#ffdd8eff>12の{pen} 脅威<>を得る。\n\n<#ff7a3eff>エネルギー充填<>: 移動");
        assert_eq!(passive_filters(&ja), vec![10]);
        // A named passive that mentions a stat is not a stat the item gives.
        let named = format!(
            "<#ff7a3eff>Cleave<>: Deals damage equal to 3% of your {} Health.",
            icon("hp_0")
        );
        assert!(passive_filters(&named).is_empty());
        let full_width = format!("<#ff7a3eff>冰冷<>：自身{}最大生命值3%", icon("hp_0"));
        assert!(passive_filters(&full_width).is_empty());
        // Later paragraphs never count; omnivamp counts as Life Steal.
        let later = format!(
            "Gain <#ffdd8eff>8% {} Omnivamp<>.\n\nGain 5 {pen}.",
            icon("vamp_0")
        );
        assert_eq!(passive_filters(&later), vec![5]);
        assert!(passive_filters("").is_empty());
        assert!(passive_filters("Basic attacks slow.").is_empty());
    }

    #[test]
    fn description_scroll_reaches_the_end_clamps_and_resets_for_a_new_item() {
        let body = (0..20)
            .map(|i| format!("Line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut description = Description::default();
        description.prepare("trinity", &body, LINE_H * 7. + 5.);
        assert_eq!(
            description.text(),
            "Line 0\nLine 1\nLine 2\nLine 3\nLine 4\nLine 5\nLine 6"
        );
        description.scroll(-1);
        assert_eq!(description.first, 3);
        description.scroll(i32::MIN);
        assert_eq!(description.first, 13);
        assert!(description.text().ends_with("Line 19"));
        assert!(!description.text().contains('…'));
        description.prepare("trinity", &body, LINE_H * 10.);
        assert_eq!(description.first, 10);
        description.prepare("other_item", &body, LINE_H * 7.);
        assert_eq!(description.first, 0);
        description.scroll(i32::MAX);
        assert_eq!(description.first, 0);
        description.prepare("other_item", "Short text", LINE_H * 7.);
        assert_eq!(description.max(), 0);
        description.scroll(-10);
        assert_eq!(description.text(), "Short text");
    }

    #[test]
    fn description_scroll_preserves_multiline_colors_icons_and_blank_lines() {
        let body = "Stats\n\n<#ff642eff>Spellblade: colorful effect\n<i#asset/base/ui/banpick/champion_stat_icon:hp_0> 彩色效果\nlast colored line<>\nNormal text";
        let mut description = Description::default();
        description.prepare("colored", body, LINE_H * 2.);
        assert_eq!(description.text(), "Stats\n");
        description.scroll(-1);
        assert_eq!(description.text(), "<#ff642eff><i#asset/base/ui/banpick/champion_stat_icon:hp_0> 彩色效果<>\n<#ff642eff>last colored line<>");
        description.scroll(-1);
        assert_eq!(
            description.text(),
            "<#ff642eff>last colored line<>\nNormal text"
        );
        let long = format!("<#ff642eff>{}<>", "物理傷害增加".repeat(50));
        description.prepare("wrapped", &long, LINE_H * 2.);
        description.scroll(i32::MIN);
        assert!(description.text().starts_with("<#ff642eff>"));
        assert!(description.text().ends_with("<>"));
        let recovered = description
            .lines
            .iter()
            .map(|s| crate::tooltips::plain(s))
            .collect::<String>();
        assert_eq!(recovered, crate::tooltips::plain(&long));
    }

    fn item(key: &str, tier: usize, price: usize, stats: &[&str]) -> shop::Item {
        shop::Item {
            key: key.into(),
            tier,
            price,
            category: String::new(),
            icon: String::new(),
            stats: stats.iter().map(|s| s.to_string()).collect(),
            next: Vec::new(),
            enabled: true,
        }
    }

    #[test]
    fn grid_groups_by_level_and_never_exceeds_the_pools() {
        let cat: Vec<_> = (0..265)
            .map(|i| {
                item(
                    &format!("i{i}"),
                    i % 5,
                    250 + i,
                    [
                        &["attack", "crit_chance"][..],
                        &["hp"],
                        &["magic_power", "hp"],
                    ][i % 3],
                )
            })
            .collect();
        let (entries, height) = layout(&cat, &[]);
        assert_eq!(
            entries
                .iter()
                .filter(|(e, _, _)| matches!(e, Entry::Head(_)))
                .count(),
            5
        );
        assert_eq!(
            entries
                .iter()
                .filter(|(e, _, _)| matches!(e, Entry::Tile(_)))
                .count(),
            265
        );
        for scroll in (0..=max_scroll(height) as usize).step_by(7) {
            let visible = entries.iter().filter(|(e, _, top)| {
                let h = if matches!(e, Entry::Head(_)) {
                    HEAD_H
                } else {
                    TILE_H
                };
                let y = VIEW_TOP + top - scroll as f32;
                y + h > VIEW_TOP && y < VIEW_BOTTOM
            });
            let (heads, tiles) = visible.fold((0, 0), |(h, t), (e, _, _)| match e {
                Entry::Head(_) => (h + 1, t),
                Entry::Tile(_) => (h, t + 1),
            });
            assert!(
                heads <= HEADS && tiles <= TILES,
                "scroll {scroll}: {heads} heads {tiles} tiles"
            );
        }
        // Ticked filters combine: Health alone keeps two thirds, Health + AP one third.
        let tiles = |active: &[usize]| {
            layout(&cat, active)
                .0
                .iter()
                .filter(|(e, _, _)| matches!(e, Entry::Tile(_)))
                .count()
        };
        let health = STAT_FILTERS.iter().position(|f| f.0 == "Health").unwrap();
        let ap = STAT_FILTERS
            .iter()
            .position(|f| f.0 == "Ability Power")
            .unwrap();
        let crit = STAT_FILTERS
            .iter()
            .position(|f| f.0 == "Critical Strike")
            .unwrap();
        assert_eq!(tiles(&[health]), 176);
        assert_eq!(tiles(&[health, ap]), 88);
        assert_eq!(tiles(&[crit]), 89);
        assert_eq!(tiles(&[crit, ap]), 0);
    }

    #[test]
    fn prices_are_what_you_still_need_from_what_you_own() {
        let prices = [250, 500, 750, 875, 1000];
        let cat: Vec<_> = prices
            .iter()
            .enumerate()
            .map(|(tier, p)| shop::Item {
                key: format!("l{}", tier + 1),
                tier,
                price: *p,
                category: String::new(),
                icon: String::new(),
                stats: Vec::new(),
                next: if tier < 4 { vec![tier + 1] } else { Vec::new() },
                enabled: true,
            })
            .collect();
        let view = |owned: Vec<usize>| shop::View {
            cat: Arc::new(cat.clone()),
            live: shop::Live {
                owned,
                build: vec![4, 4, 4, 4],
                gold: 900,
                capacity: 4,
            },
            queue: Vec::new(),
            orders: Vec::new(),
            manual: true,
            in_base: true,
            capacity: 4,
            planned: true,
        };
        assert_eq!(ShopUi::default().remaining(&view(vec![]), 4), Some(3375));
        assert_eq!(ShopUi::default().remaining(&view(vec![1]), 4), Some(2625));
        // Tree parts use the same price: their whole chain from what you own.
        assert_eq!(ShopUi::default().remaining(&view(vec![]), 1), Some(750));
        assert_eq!(ShopUi::default().remaining(&view(vec![]), 2), Some(1500));
        assert_eq!(ShopUi::default().remaining(&view(vec![0]), 2), Some(1250));
        // Nothing is blocked: another copy of an owned item costs its whole chain.
        assert_eq!(ShopUi::default().remaining(&view(vec![4]), 4), Some(3375));
    }

    #[test]
    fn export_window_template() {
        let t = template();
        assert!(!t.contains("\\n"));
        assert_eq!(t.matches('{').count(), t.matches('}').count());
        if let Ok(dir) = std::env::var("LT_HUD_EXPORT_DIR") {
            std::fs::write(std::path::Path::new(&dir).join("shop.ui"), &t).unwrap();
        }
        assert_eq!(number(1234567), "1,234,567");
        assert!(t.contains("line_height: 23;"));
    }

    fn recipe_view(cat: Vec<shop::Item>, owned: Vec<usize>) -> shop::View {
        shop::View {
            cat: Arc::new(cat),
            live: shop::Live {
                owned,
                build: Vec::new(),
                gold: 3000,
                capacity: 4,
            },
            queue: Vec::new(),
            orders: Vec::new(),
            manual: true,
            in_base: true,
            capacity: 4,
            planned: true,
        }
    }

    #[test]
    fn recipe_browsing_keeps_the_entered_branch_even_on_another_page() {
        let mut cat: Vec<_> = (0..5)
            .map(|i| {
                item(
                    &format!("i{i}"),
                    if i == 0 { 0 } else { i.min(2) },
                    250,
                    &[],
                )
            })
            .collect();
        cat[0].next = vec![1];
        cat[1].next = vec![2, 3, 4];
        for part in &mut cat[2..5] {
            part.next = vec![5];
        }
        cat[4].price = 800;
        cat.push(item("final", 3, 750, &[]));
        let mut view = recipe_view(cat, Vec::new());
        let mut browser = RecipeBrowser::default();
        browser.prepare(&view, 4, None);
        browser.follow(4, 5);
        let auto = browser.prepare(&view, 5, None);
        assert_eq!(auto, vec![0, 1, 2, 5]);
        assert_eq!(browser.auto, Some(0));
        assert_eq!(browser.page, 1);
        assert_eq!(browser.paths, vec![vec![0, 1, 4, 5]]);
        assert_eq!(browser.browsed, vec![0, 1, 4, 5]);
        // Purchasing the intermediate part changes the buyer, not the tree.
        view.live.owned = vec![4];
        browser.prepare(&view, 5, None);
        assert_eq!(browser.auto, Some(2));
        assert_eq!(browser.page, 1);
        assert_eq!(browser.paths, vec![vec![0, 1, 4, 5]]);
        // Full inventory with no matching component still shows every path.
        view.live.owned = vec![5; 4];
        browser.prepare(&view, 5, None);
        assert_eq!(browser.auto, None);
        assert_eq!(browser.total(), 3);
        assert_eq!(browser.paths, vec![vec![0, 1, 4, 5]]);
        // Previous page and automatic-route navigation use stable path indices.
        browser.page = 0;
        browser.prepare(&view, 5, None);
        assert_eq!(browser.paths, vec![vec![0, 1, 2, 5], vec![0, 1, 3, 5]]);
    }

    #[test]
    fn recipe_component_pages_include_the_base_and_the_end_of_long_chains() {
        let mut cat: Vec<_> = (0..9).map(|i| item(&format!("i{i}"), i, 1, &[])).collect();
        for (i, part) in cat.iter_mut().enumerate().take(8) {
            part.next = vec![i + 1];
        }
        let view = recipe_view(cat, vec![7]);
        let mut browser = RecipeBrowser::default();
        browser.prepare(&view, 8, None);
        assert_eq!(
            browser.cells(),
            vec![Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)]
        );
        browser.column = 1;
        browser.prepare(&view, 8, None);
        assert_eq!(
            browser.cells(),
            vec![Some(6), Some(7), Some(8), None, None, None]
        );
        assert_eq!(browser.max_column(), 1);
        // New root/catalogue cannot retain an out-of-bounds page or column.
        browser.prepare(&view, 0, None);
        assert_eq!(browser.column, 0);
        assert_eq!(browser.page, 0);
        assert_eq!(browser.cells()[0], Some(0));

        // Alternate rows reserve one tile's space for the path button, but
        // keep six event slots per row and carry every component to page two.
        let mut cat: Vec<_> = (0..7).map(|i| item(&format!("b{i}"), i, 1, &[])).collect();
        cat[1].tier = 0;
        cat[0].next = vec![2];
        cat[1].next = vec![2];
        for (i, part) in cat.iter_mut().enumerate().take(6).skip(2) {
            part.next = vec![i + 1];
        }
        let view = recipe_view(cat, vec![]);
        browser.prepare(&view, 6, None);
        assert_eq!(browser.columns(), 5);
        assert_eq!(
            browser.cells(),
            vec![
                Some(0),
                Some(2),
                Some(3),
                Some(4),
                Some(5),
                None,
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(5),
                None
            ]
        );
        browser.column = 1;
        browser.prepare(&view, 6, None);
        assert_eq!(
            browser.cells(),
            vec![
                Some(6),
                None,
                None,
                None,
                None,
                None,
                Some(6),
                None,
                None,
                None,
                None,
                None
            ]
        );
        assert_eq!(browser.max_column(), 1);
    }

    fn price_branches() -> Vec<shop::Item> {
        let mut cat = vec![
            item("base_a", 0, 250, &[]),
            item("base_b", 0, 250, &[]),
            item("middle", 1, 650, &[]),
            item("final", 2, 750, &[]),
        ];
        cat[0].next = vec![2];
        cat[1].next = vec![2];
        cat[2].next = vec![3];
        cat
    }

    #[test]
    fn recipe_prices_are_cumulative_along_each_branch_and_credit_owned_parts() {
        let mut view = recipe_view(price_branches(), vec![]);
        let path = [0, 2, 3];
        let costs = |view: &shop::View| {
            (1..=path.len())
                .map(|n| recipe_cost(view, &path[..n]).0)
                .collect::<Vec<_>>()
        };
        assert_eq!(costs(&view), vec![250, 900, 1650]);
        view.live.owned = vec![0];
        assert_eq!(costs(&view), vec![250, 650, 1400]);
        view.live.owned = vec![2];
        assert_eq!(recipe_cost(&view, &path), (750, true));
        // A competing branch's cheaper cost must not leak into this row.
        let mut cat = price_branches();
        cat[1].price = 100;
        let view = recipe_view(cat, vec![]);
        assert_eq!(ShopUi::default().remaining(&view, 3), Some(1500));
        assert_eq!(recipe_cost(&view, &path).0, 1650);
        assert_eq!(recipe_cost(&view, &[1, 2, 3]).0, 1500);
        // Full inventory blocks purchase, but the displayed cost stays cumulative.
        let mut full = view;
        full.live.owned = vec![3; 4];
        assert_eq!(recipe_cost(&full, &path), (1650, false));
    }

    #[test]
    fn route_preferences_change_new_offers_without_mutating_queued_orders() {
        let mut cat = price_branches();
        cat[1].price = 100;
        let view = recipe_view(cat, vec![]);
        let mut ui = ShopUi::default();
        ui.pick(Some(3));
        assert_eq!(ui.remaining(&view, 3), Some(1500));
        ui.choices.insert(3, vec![0, 2, 3]);
        assert_eq!(ui.remaining(&view, 3), Some(1650));
        assert_eq!(ui.remaining(&view, 2), Some(900));
        let mut order = shop::new_order(&view.live, 3);
        order.path = ui.chosen_path(3);
        ui.pick(Some(1));
        assert_eq!(ui.chosen_path(3), Some(vec![0, 2, 3]));
        ui.choices.remove(&3);
        assert_eq!(ui.remaining(&view, 3), Some(1500));
        assert_eq!(order.path, Some(vec![0, 2, 3]));
        assert_eq!(
            shop::order_costs(&view.cat, &view.live, &[order]),
            vec![Some(1650)]
        );
    }

    #[test]
    fn every_vanilla_item_keeps_the_compact_linear_display_and_original_buyer() {
        let meta: crate::native_items::Catalogue =
            serde_json::from_str(include_str!("../../research/hud-item_setting.json")).unwrap();
        // The asset also has a `mod_items` list, not an item definition.
        let mut keys: Vec<_> = meta
            .iter()
            .filter(|(_, value)| value.is_object())
            .map(|(key, _)| key.clone())
            .collect();
        keys.sort();
        let cat = shop::catalogue(&keys, &meta).unwrap();
        assert_eq!(cat.len(), 30);
        assert_eq!(cat.iter().filter(|i| i.tier == 0).count(), 6);
        assert_eq!(cat.iter().filter(|i| i.next.is_empty()).count(), 6);
        let view = recipe_view(cat, vec![]);
        let mut browser = RecipeBrowser::default();
        for target in 0..view.cat.len() {
            let route = browser.prepare(&view, target, None);
            assert_eq!(browser.total(), 1, "{}", view.cat[target].key);
            assert!(!browser.branched());
            assert!(!browser.detailed());
            assert_eq!(browser.buy_y(), BUY_Y);
            assert_eq!(browser.item_y(0), RECIPE_Y);
            assert!(browser.paths[0].len() <= RECIPE_COLS);
            assert_eq!(route, browser.paths[0]);
            let order = shop::new_order(&view.live, target);
            assert_eq!(order.path, None);
            assert_eq!(
                offer(&view, target),
                offer_path(&view, target, Some(&route))
            );
            for &part in &route[..route.len() - 1] {
                let mut owned = view.clone();
                owned.live.owned = vec![part];
                assert_eq!(
                    offer(&owned, target),
                    offer_path(&owned, target, Some(&route))
                );
            }
        }
    }
}
