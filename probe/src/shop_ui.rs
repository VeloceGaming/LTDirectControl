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

type Projection = Option<(
    (Arc<Vec<shop::Item>>, shop::Live, Vec<shop::Order>, bool),
    (shop::Live, Vec<usize>),
)>;
thread_local! {
    static PROJECTION: std::cell::RefCell<Projection> = const { std::cell::RefCell::new(None) };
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
                "Manual shopping is off: turn it on in Settings › Advanced › General",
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

mod apply;
mod catalogue;
mod detail;
mod recipe;
use catalogue::{has, refresh_passive_stats};
#[cfg(test)]
use recipe::offer_path;
use recipe::{projected, recipe_cost};

#[cfg(test)]
use catalogue::passive_filters;
#[cfg(test)]
use recipe::offer;
#[cfg(test)]
mod tests;
