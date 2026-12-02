//! Selected-player scalar snapshots and a scoped native UI overlay.
//! No host context or entity pointer is retained across callbacks.
use crate::{
    abilities::HudSkills,
    camera::Rect,
    hud_icons::{self, Icon},
    // motion: pass
    hud_motion_pass as pass,
    native_timing::MatchKey,
    Logger,
};
use mod_api_stable::{SettingTargetV1, StableClient};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicI32, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

pub const PATH: &str = "ingame.lt_player_hud";
const UNLOCK_LEVELS: [usize; 3] = [1, 3, 5];
/// The skill tooltip's glyph for an item's price: the 32 px coin, scaled.
const COIN: &str = "asset/lt_direct_control/ui/ef_coin";
// Native UI coordinates are 1920 x 1080, independent of window scaling.
const WIDTH: usize = 1920;
const HEIGHT: usize = 146;
const SKILL_X: usize = crate::hud_draw::SKILL_X as usize;
const SKILL_Y: usize = crate::hud_draw::SKILL_Y as usize;
const SKILL_STEP: usize = crate::hud_draw::SKILL_STEP as usize;
const SKILL_SIZE: usize = 80;
const ITEM_SIZE: usize = 36;
/// Skill slot cues (design note "HUD cues", 2026-10-17). The drain edge
/// warms from its white to signal yellow over the last tenth of a cooldown.
const EDGE_WARM_FROM: f32 = 0.9;
/// The icon's brightness while a learned, usable skill recovers; it lifts
/// to full when the skill is ready. Multiplied with the press tint.
const COOLING_ICON: f32 = 0.75;
/// At ready, the edge holds signal yellow for one beat (the 83 ms press
/// step), then fades on the tonal curve over 100 ms while the icon lifts.
const READY_BEAT: f32 = 0.083;
const READY_FADE: f32 = 0.1;
/// One-time whole-slot flash: 100 ms held, then a 300 ms tonal fade.
const READY_FLASH_HOLD: f32 = 0.1;
const READY_FLASH_FADE: f32 = 0.3;
/// Shared top stop for the countdown line and ready cue, inside R's border.
const READY_EDGE_Y: f32 = 2.;
/// Shorter cooldowns (and one-frame readiness blips) get no ready cue.
const READY_CUE_MIN_TICKS: usize = 30;
pub static TOOLTIP_SCROLL: AtomicI32 = AtomicI32::new(0);
/// Overflow panel and its source tile, in screen coordinates, for wheel routing.
pub static TOOLTIP_SCROLL_AREA: Mutex<Option<(Rect, Rect)>> = Mutex::new(None);

pub use crate::state_plate::StatePlate;
#[cfg(test)]
use crate::{
    native_timing::Phase,
    state_plate::{plate_state, Plate},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub key: MatchKey,
    pub player: usize,
    pub champion: String,
    pub level: usize,
    pub hp: Option<(usize, usize)>,
    pub alive: bool,
    pub respawn: usize,
    pub gold: usize,
    pub kda: (usize, usize, usize),
    pub cs: usize,
    pub cooldowns: [usize; 3],
    pub items: Vec<String>,
    pub build: Option<Vec<String>>,
}

// Static artwork may outlive a telemetry gap, but never a selected identity.
// This deliberately contains no HP, gold, cooldown or respawn readings.
#[derive(Clone, Debug, PartialEq)]
pub struct Artwork {
    pub identity: (MatchKey, usize),
    pub champion: String,
    pub items: Vec<String>,
}

#[derive(Default)]
pub struct PlayerHud(
    /// The last sample, shared with the client frame without copying it.
    Mutex<Option<(Arc<Snapshot>, Instant)>>,
    Mutex<Option<(MatchKey, usize, usize)>>,
    Mutex<HashMap<(MatchKey, usize), Snapshot>>,
    Mutex<Vec<String>>,
    Mutex<Option<RegisteredItems>>,
);
struct RegisteredItems {
    key: MatchKey,
    read_at: Instant,
    items: Option<Arc<crate::native_items::Catalogue>>,
}
impl PlayerHud {
    pub fn capture_items(
        &self,
        ctx: &mod_api_stable::StableAiContext<'_>,
        key: MatchKey,
        log: &Logger,
    ) {
        let Ok(mut current) = self.4.lock() else {
            return;
        };
        if current.as_ref().is_some_and(|s| {
            s.key == key
                && (s.items.is_some() || crate::clock::since(s.read_at) < Duration::from_secs(2))
        }) {
            return;
        }
        let first = current.as_ref().is_none_or(|s| s.key != key);
        let read = crate::native_items::read(ctx).and_then(|items| {
            if self.3.lock().is_ok_and(|keys| {
                !keys.is_empty() && keys.iter().all(|key| items.contains_key(key))
            }) {
                Ok(items)
            } else {
                Err("registered keys do not cover the SDK build catalogue".into())
            }
        });
        let failure = read.as_ref().err().cloned();
        let items = read.ok();
        if items.is_some() || first {
            // Not every registered item is active in this save.
            let enabled = items.as_ref().map_or(0, |i| {
                i.values()
                    .filter(|spec| spec.get("enabled").and_then(|v| v.as_bool()) != Some(false))
                    .count()
            });
            log.write(&format!("PLAYER HUD registered items key={key:?} count={} enabled={enabled} failure={failure:?}; owned copies from live AI callback",items.as_ref().map_or(0,|i| i.len())));
        }
        *current = Some(RegisteredItems {
            key,
            read_at: crate::clock::now(),
            items: items.map(Arc::new),
        });
    }
    /// Tests and previews: the registered item table for match `key`.
    #[cfg(test)]
    pub fn set_items_for_test(&self, key: MatchKey, items: crate::native_items::Catalogue) {
        if let Ok(mut current) = self.4.lock() {
            *current = Some(RegisteredItems {
                key,
                read_at: crate::clock::now(),
                items: Some(Arc::new(items)),
            });
        }
    }
    pub fn item_metadata(&self, key: MatchKey) -> Option<Arc<crate::native_items::Catalogue>> {
        self.4
            .lock()
            .ok()?
            .as_ref()
            .filter(|s| s.key == key)?
            .items
            .clone()
    }
    /// Registered item keys in engine order: the native buyer's item indices.
    pub fn catalog_keys(&self) -> Vec<String> {
        self.3.lock().map(|keys| keys.clone()).unwrap_or_default()
    }
    pub fn item_catalog(&self, keys: Vec<String>) {
        if let Ok(mut current) = self.3.lock() {
            *current = keys;
        }
    }
    pub fn build(&self, sim: &mod_api_stable::StableSim<'_>, player: usize) -> Option<Vec<String>> {
        let indices = crate::native_adapter::player_build(sim, player)?;
        let keys = self.3.lock().ok()?;
        indices
            .iter()
            .map(|index| keys.get(*index).cloned())
            .collect()
    }

    pub fn reset_session(&self) {
        if let Ok(mut snapshot) = self.0.lock() {
            *snapshot = None;
        }
        if let Ok(mut tick) = self.1.lock() {
            *tick = None;
        }
        if let Ok(mut prepared) = self.2.lock() {
            prepared.clear();
        }
        if let Ok(mut items) = self.4.lock() {
            *items = None;
        }
    }
    pub fn observe_prepared(&self, snapshot: Snapshot) {
        if let Ok(mut prepared) = self.2.lock() {
            prepared.insert((snapshot.key, snapshot.player), snapshot);
        }
    }
    pub fn select_prepared(&self, key: MatchKey, player: usize) {
        let snapshot = self
            .2
            .lock()
            .ok()
            .and_then(|p| p.get(&(key, player)).cloned());
        if let Ok(mut current) = self.0.lock() {
            *current = snapshot.map(|s| (Arc::new(s), crate::clock::now()));
        }
        if let Ok(mut tick) = self.1.lock() {
            *tick = None;
        }
    }
    pub fn needs_sample(&self, key: MatchKey, player: usize, tick: usize) -> bool {
        let due = tick.is_multiple_of(6)
            || self.0.lock().is_ok_and(|s| {
                s.as_ref()
                    .is_none_or(|(s, _)| s.key != key || s.player != player)
            });
        if !due {
            return false;
        }
        self.1.lock().is_ok_and(|mut at| {
            if *at == Some((key, player, tick)) {
                return false;
            }
            *at = Some((key, player, tick));
            true
        })
    }
    pub fn observe_tick(&self, snapshot: Snapshot, tick: usize, log: &Logger) {
        let transition = self
            .0
            .lock()
            .ok()
            .and_then(|s| s.as_ref().map(|(old, _)| old.alive != snapshot.alive));
        let build_changed = self.0.lock().is_ok_and(|s| {
            s.as_ref()
                .is_none_or(|(old, _)| old.build != snapshot.build || old.items != snapshot.items)
        });
        if tick == 6 || build_changed {
            log.write(&format!(
                "PLAYER HUD purchase data player={} build={:?} owned={:?} gold={} catalog_count={} tick={tick}",
                snapshot.player, snapshot.build, snapshot.items, snapshot.gold, self.3.lock().map_or(0, |keys| keys.len())
            ));
        }
        if transition == Some(true) {
            log.write(&format!(
                "PLAYER HUD life alive={} respawn_ticks={} tick={tick} player={} key={:?}",
                snapshot.alive, snapshot.respawn, snapshot.player, snapshot.key
            ));
        }
        self.observe(snapshot);
    }
    pub fn observe(&self, mut snapshot: Snapshot) {
        if let Ok(mut s) = self.0.lock() {
            // A dead player's entity may be absent. Retain its last known
            // champion label only for this same match/player identity.
            if snapshot.champion.is_empty() {
                if let Some((old, _)) = s
                    .as_ref()
                    .filter(|(old, _)| old.key == snapshot.key && old.player == snapshot.player)
                {
                    snapshot.champion = old.champion.clone();
                }
            }
            *s = Some((Arc::new(snapshot), crate::clock::now()));
        }
    }
    pub fn artwork(&self, identity: Option<(MatchKey, usize)>) -> Option<Artwork> {
        let (key, player) = identity?;
        let s = self.0.lock().ok()?;
        let (snapshot, _) = s.as_ref()?;
        (snapshot.key == key && snapshot.player == player).then(|| Artwork {
            identity: (key, player),
            champion: snapshot.champion.clone(),
            items: snapshot.items.clone(),
        })
    }
    /// The last sample for this match and player. When samples stop while
    /// the battlefield shows (every actor stops calling think while the
    /// nexus explodes), the last values stay frozen, as in a pause (the
    /// author, 2026-10-20, option a: it blanked to "-"). Timers are never
    /// extrapolated from wall time.
    pub fn snapshot(&self, identity: Option<(MatchKey, usize)>) -> Option<Arc<Snapshot>> {
        let (key, player) = identity?;
        let s = self.0.lock().ok()?;
        let (snapshot, _) = s.as_ref()?;
        (snapshot.key == key && snapshot.player == player).then(|| snapshot.clone())
    }
    /// `snapshot`, only while samples arrive (the AI-control state plate,
    /// where a stale dead state must not stick).
    pub fn fresh_snapshot(&self, identity: Option<(MatchKey, usize)>) -> Option<Arc<Snapshot>> {
        let at = self.0.lock().ok()?.as_ref()?.1;
        (crate::clock::since(at) <= Duration::from_millis(250))
            .then(|| self.snapshot(identity))
            .flatten()
    }
}

fn assets() -> &'static serde_json::Value {
    static ASSETS: OnceLock<serde_json::Value> = OnceLock::new();
    ASSETS.get_or_init(|| {
        serde_json::from_str(include_str!("hud_assets.json")).expect("embedded icon metadata")
    })
}
fn image(champion: &str, slot: usize) -> Option<(&'static str, &'static str)> {
    let value = assets().get("champions")?.get(champion)?;
    Some((
        value.get("source")?.as_str()?,
        value.get("tags")?.get(slot)?.as_str()?,
    ))
}
fn item(key: &str) -> Option<&'static serde_json::Value> {
    assets().get("items")?.get(key)
}
fn hp_percent(s: &Snapshot) -> f32 {
    if !s.alive {
        return 0.;
    }
    s.hp.filter(|(_, max)| *max > 0).map_or(0., |(hp, max)| {
        (hp.min(max) as f64 / max as f64 * 100.) as f32
    })
}
/// Tenths below three seconds ("2.4"), whole seconds from three ("12"),
/// both rounded up so the number never reaches zero before the skill is ready.
/// The shade over a multi-use skill's slot while the next use refills and
/// some are still usable: lighter than the cooldown shade (0xcc).
const REFILL_SHADE: u32 = 0x0a090870;
/// `v` to 0.01, as a node received it (`{v:.2}px`).
use crate::hud_motion_pass::hundredths;

mod column;
use crate::hud_nodes::{Nodes, Tile, CHARGE_MARKS, DENIED_BANDS};
use crate::ui_writes::{Key, NodeId};
use column::{ColumnIcons, COLUMN_NODES};
/// Write sites in the strip's cache (`ui_writes.rs`): one per distinct
/// source shape on a node. `VIS` is always `visible: {on};`.
const VIS: u8 = 0;
const S1: u8 = 1;
const CHARGE_MARK_W: usize = 10;
const CHARGE_MARK_GAP: usize = 2;
#[derive(Debug, PartialEq)]
enum ChargeDisplay {
    Hidden,
    Marks { filled: usize, total: usize },
    Count(String),
}
fn icon_updates(icon: Option<&Icon>, skill: bool) -> Vec<(&'static str, String)> {
    let target = if skill && icon.is_some_and(|i| i.tag.is_none()) {
        "png"
    } else {
        "icon"
    };
    let nodes: &[&'static str] = if skill { &["icon", "png"] } else { &["icon"] };
    nodes
        .iter()
        .map(|node| {
            let source = if *node == target {
                icon.map_or("visible: false;".into(), |i| {
                    format!("visible: true; {}", i.properties())
                })
            } else {
                "visible: false;".into()
            };
            (*node, source)
        })
        .collect()
}
fn color_source((color,): (u32,)) -> String {
    format!("color: #{color:08x};")
}
#[cfg(test)]
pub(crate) fn template_for_test() -> String {
    template()
}
/// An inventory tile, spawned on its own when the HUD needs more slots.
#[cfg(test)]
pub(crate) fn tile_for_test() -> String {
    crate::hud_style::fonts(inventory_tile(6))
}
/// What stays in the UI tree (1.6.0-perf-dev3): the skill, item and next
/// purchase icons (sprite-sheet images) in containers with the old tiles'
/// place and visibility, the purchase coin and check (their tint breathes,
/// A1), and the tooltip. Everything else of the strip is drawn
/// (`hud_draw.rs`) at the z its node had.
fn template() -> String {
    let mut s = format!("lt_player_hud:empty {{ width: {WIDTH}px; height: {HEIGHT}px; anchor_x: 0.5; pivot_x: 0.5; anchor_y: 1; pivot_y: 1; z: 1000; ignore_event: true;\n");
    for i in 0..3 {
        let x = SKILL_X + i * SKILL_STEP;
        s.push_str(&format!("#skill{i}:empty {{ x: {x}px; y: {SKILL_Y}px; width: 80px; height: 80px; z: 1001; ignore_event: true; #icon:image {{ x: 2px; y: 2px; width: 74px; height: 74px; z: 1003; sample_linear: false; ignore_event: true; visible: false; }} #png:image {{ x: 2px; y: 2px; width: 74px; height: 74px; z: 1003; sample_linear: false; ignore_event: true; visible: false; }} }}\n"));
    }
    for i in 0..6 {
        s.push('#');
        s.push_str(&inventory_tile(i));
    }
    let (nx, ny) = crate::hud_draw::next_tile(3);
    // The purchase column's item icons (1.7.11-dev7, v2 in dev8): the
    // target (40 px in its 48 px tile), the side panel's second tile (28 px)
    // and the turret's (20 px).
    s.push_str(&format!("#next:empty {{ x: {nx}px; y: {ny}px; width: 48px; height: 48px; z: 1001; ignore_event: true; #icon:image {{ x: 4px; y: 4px; width: 40px; height: 40px; z: 1003; sample_linear: false; ignore_event: true; visible: false; }} }}\n"));
    for (node, size) in COLUMN_NODES {
        let inner = size - 4;
        s.push_str(&format!("#{node}:empty {{ x: 0px; y: 0px; width: {size}px; height: {size}px; z: 1001; visible: false; ignore_event: true; #icon:image {{ x: 2px; y: 2px; width: {inner}px; height: {inner}px; z: 1003; sample_linear: false; ignore_event: true; visible: false; }} }}\n"));
    }
    for id in ["purchase_coin", "purchase_check"] {
        let glyph = if id == "purchase_coin" {
            "ef_coin"
        } else {
            "ef_check"
        };
        // Since 1.7.7-dev3 the next tile's fill shows the price: these stay
        // hidden (`purchase`).
        s.push_str(&crate::ui_graphics::image(id, glyph, 1130, 60, 17, 1003));
    }
    s.push_str(r##"#tooltip:color { x: 730px; y: -300px; width: 529px; height: 173px; z: 1110; color: #~1e1e1dd9; visible: false; ignore_event: true; rounding: Uniform { rounding: 8; }
        #art:color { x: 16px; y: 24px; width: 48px; height: 48px; z: 1111; color: #00000000; ignore_event: true; #icon:image { width: 48px; height: 48px; z: 1112; visible: false; ignore_event: true; sample_linear: false; } #png:image { width: 48px; height: 48px; z: 1112; visible: false; ignore_event: true; sample_linear: false; } }
        #title:label { @"asset/base/style/main#label"; x: 76px; y: 23px; width: 419px; height: 32px; z: 1112; size: 27; line_height: 32; align_y: Top; color: #ffffffff; ignore_event: true; }
        #meta:label { @"asset/base/style/main#label"; x: 100px; y: 61px; width: 150px; height: 26px; z: 1112; size: 20; color: #d6d6d675; ignore_event: true; }
        #range:label { @"asset/base/style/main#label"; x: 208px; y: 61px; width: 100px; height: 26px; z: 1112; size: 20; color: #d6d6d675; ignore_event: true; }
        #key:label { @"asset/base/style/main#label"; x: 487px; y: 8px; width: 26px; height: 26px; z: 1112; size: 21; color: #d6d6d66b; ignore_event: true; }
        #meta_clock:image { x: 76px; y: 61px; width: 18px; height: 18px; source: "asset/lt_direct_control/ui/px_recharge"; sample_linear: false; color: #d6d6d675; z: 1112; ignore_event: true; }
        #meta_range:image { x: 180px; y: 64px; width: 22px; height: 12px; source: "asset/lt_direct_control/ui/px_reach"; sample_linear: false; color: #d6d6d675; z: 1112; ignore_event: true; }
        #status:image { x: 16px; y: 16px; width: 24px; height: 24px; source: "asset/lt_direct_control/ui/ef_unavailable"; z: 1112; visible: false; ignore_event: true; }
        #rule:color { x: 16px; y: 98px; width: 501px; height: 1px; z: 1111; color: #ffffff3b; ignore_event: true; }
        #text:label { @"asset/base/style/main#label"; x: 16px; y: 106px; width: 501px; height: 100px; z: 1111; size: 20; line_height: 28; align_y: Top; color: #d6d6d6ff; ignore_event: true; }
        #scroll_track:color { width: 3px; z: 1112; color: #ffffff30; visible: false; ignore_event: true; }
        #scroll_thumb:color { width: 3px; z: 1113; color: #d6d6d6aa; visible: false; ignore_event: true; }
    } }"##);
    crate::hud_style::fonts(s)
}

#[derive(Clone, PartialEq)]
struct PurchaseInputs {
    key: MatchKey,
    player: usize,
    gold: usize,
    items: Vec<String>,
    build: Option<Vec<String>>,
    metadata_count: usize,
    /// Shop queue while Manual shopping applies; None for the native buyer.
    queue: Option<Vec<usize>>,
}
#[derive(Default)]
pub struct HudUi {
    // motion: pass (restore private: A2 writes from client.rs)
    pub(crate) cache: crate::ui_writes::PropCache,
    // motion: pass
    /// The HUD motion pass (hud_motion_pass.rs).
    pub(crate) pass: pass::Pass,
    failed: bool,
    spawn_attempted: Option<Instant>,
    custom_icons: Option<hud_icons::EnabledAssets>,
    live_items: HashMap<String, serde_json::Value>,
    registered_items: Option<Arc<crate::native_items::Catalogue>>,
    item_identity: Option<(MatchKey, usize)>,
    playing: bool,
    allocated_slots: usize,
    inventory_count: Option<usize>,
    inventory_report: Option<((MatchKey, usize), usize)>,
    purchase_tooltip: String,
    purchase_icon: Option<Icon>,
    purchase_ready: bool,
    /// The purchase column's icons and what its motion follows (1.7.11-dev7).
    column: ColumnIcons,
    /// You are recalling (client.rs, for the turret).
    pub(crate) recalling: bool,
    /// The match is paused (client.rs): the turret and the side panel keep
    /// what they showed (the game asks nothing about the base meanwhile).
    pub(crate) paused: bool,
    /// Home (in base or recalling) as last seen while running.
    home: bool,
    /// A press began on the side panel's pin.
    pin_pressed: bool,
    purchase_price: Option<u64>,
    purchase_inputs: Option<PurchaseInputs>,
    item_read: Option<Instant>,
    hover: Option<(String, Instant)>,
    tooltip_text: HashMap<String, String>,
    /// `native_tooltips::item_revision` when the item texts were stored.
    item_revision: u64,
    tooltip_source: Option<(bool, usize)>,
    tooltip_layout: crate::tooltip_layout::Layout,
    motion: crate::hud_motion::Motion,
    cooldown_peak: [usize; 3],
    /// Last frame: the slot was learned, usable and recovering a cooldown.
    cooling: [bool; 3],
    /// Last frame's (uses now, uses held) of a multi-use skill, for the chime
    /// when a further use refills.
    use_count: [Option<(usize, usize)>; 3],
    /// When each slot last became ready, for the edge cue and 400 ms glow.
    ready_at: [Option<Instant>; 3],
    motion_identity: Option<(MatchKey, usize)>,
    shop_pressed: bool,
    shop_click: bool,
    /// Manual shopping with an empty queue: no next purchase is shown.
    purchase_blank: bool,
    /// The strip's remaining tree nodes in `cache` (1.6.0).
    nodes: Option<Nodes>,
    /// What the drawn elements show (`hud_draw.rs`), as their nodes held it.
    view: crate::hud_draw::HudView,
    /// The strip root's rectangle this frame (read once per frame).
    root_rect: Option<(f32, f32, f32, f32)>,
    /// Each image node pair's last icon, with the nodes' write counts.
    icons_shown: Vec<(NodeId, Option<Icon>, [u32; 2], u64)>,
    /// This frame's commands (`hud_draw.rs`), sent in `post_render`.
    pub(crate) list: crate::draw_list::DrawList,
    /// `draw_list::check_origin`'s state.
    origin_checked: u8,
    /// The panels' slide in and out (1.7.7-dev3), and the root's y last
    /// written for it.
    presence: crate::hud_look::Presence,
    root_y: Option<f32>,
    /// The active save's experience per level for this match (`hud_exp`),
    /// read once per match.
    exp_table: Option<(MatchKey, Option<Vec<usize>>)>,
}
/// On an inventory, build or item-data change: the log's PURCHASE TRACE
/// line with every item connected to the owned and build items.
fn log_purchase_trace(
    trace: bool,
    snapshot: Option<&Snapshot>,
    metadata: &std::collections::HashMap<String, crate::purchase_tracker::Item>,
    forecast: &Option<crate::purchase_tracker::Forecast>,
    log: &Logger,
) {
    if trace {
        if let Some(s) = snapshot {
            let mut relevant = std::collections::BTreeSet::new();
            relevant.extend(s.items.iter().cloned());
            relevant.extend(s.build.iter().flatten().cloned());
            // Include connected components, capped to this catalogue.
            for _ in 0..16 {
                let before = relevant.len();
                for (key, item) in metadata {
                    if relevant.contains(key) || item.next.iter().any(|n| relevant.contains(n)) {
                        relevant.insert(key.clone());
                    }
                }
                if relevant.len() == before {
                    break;
                }
            }
            let chain = relevant
                .iter()
                .map(|key| match metadata.get(key) {
                    Some(i) => format!(
                        "{key}:price={},tier={},enabled={},next={:?}",
                        i.price, i.tier, i.enabled, i.next
                    ),
                    None => format!("{key}:MISSING"),
                })
                .collect::<Vec<_>>();
            log.write(&format!("PURCHASE TRACE player={} build={:?} owned={:?} gold={} forecast={forecast:?} chain={chain:?}",s.player,s.build,s.items,s.gold));
        }
    }
}

impl HudUi {
    // motion: A2
    /// The recall bar (from client.rs after the strip), then the strip's
    /// draw list for the frame.
    pub(crate) fn write_recall(&mut self, ctx: &mut StableClient<'_>, a2: pass::A2) {
        self.view.recall = a2.view();
        // The caps name the keys bound now (a rebind shows at once).
        self.view.keys.follow(&crate::settings::current_shared());
        crate::hud_draw::build(&self.view, ctx.ui_node_rect("ingame"), &mut self.list);
    }
    /// A completed click on the strip's shop button since the last call.
    pub fn take_shop_click(&mut self) -> bool {
        std::mem::take(&mut self.shop_click)
    }
    /// Whether the cursor is over a tile, in the strip root's rectangle
    /// read this frame.
    fn tile_hover(&self, tile: Tile, cursor: Option<(f32, f32)>) -> bool {
        tile_hover_in(self.root_rect, tile, self.inventory_count, cursor)
    }
    pub fn hovered_skill(
        &self,
        ctx: &StableClient<'_>,
        cursor: Option<(f32, f32)>,
    ) -> Option<usize> {
        if !self.playing || ctx.ui_visible(PATH) != Some(true) {
            return None;
        }
        let point = cursor?;
        let nodes = self.nodes.as_ref()?;
        let root = ctx.ui_node_rect(PATH);
        (0..3).find(|slot| {
            ctx.ui_visible(self.cache.path(nodes.skills[*slot].root)) == Some(true)
                && tile_hover_in(root, Tile::Skill(*slot), self.inventory_count, Some(point))
        })
    }
    fn skill_icon(&self, champion: &str, slot: usize) -> Option<Icon> {
        self.custom_icons
            .as_ref()
            .and_then(|c| c.champions.get(champion))
            .and_then(|icons| icons.get(slot))
            .cloned()
            .or_else(|| {
                image(champion, slot).map(|(source, tag)| Icon {
                    source: source.into(),
                    tag: Some(tag.into()),
                })
            })
    }
    /// True once the host holds `source` (written now or before).
    fn props(
        &mut self,
        ctx: &mut StableClient<'_>,
        node: &str,
        source: String,
        log: &Logger,
    ) -> bool {
        let id = self.cache.node(&format!("{PATH}.{node}"));
        self.pid(ctx, id, &source, log)
    }
    fn text(&mut self, ctx: &mut StableClient<'_>, node: &str, text: String, log: &Logger) {
        let id = self.cache.node(&format!("{PATH}.{node}"));
        self.tid(ctx, id, &text, log);
    }
    /// The first refused write is logged once per HUD build.
    fn refused(&mut self, ok: bool, id: NodeId, what: &str, log: &Logger) -> bool {
        if !ok && !self.failed {
            let path = self.cache.path(id);
            let node = path
                .strip_prefix(PATH)
                .and_then(|n| n.strip_prefix('.'))
                .unwrap_or(path);
            log.write(&format!("PLAYER HUD {what} failed node={node}"));
            self.failed = true;
        }
        ok
    }
    fn pid(&mut self, ctx: &mut StableClient<'_>, id: NodeId, source: &str, log: &Logger) -> bool {
        let ok = self.cache.props(ctx, id, source);
        self.refused(ok, id, "property", log)
    }
    fn tid(&mut self, ctx: &mut StableClient<'_>, id: NodeId, text: &str, log: &Logger) {
        let ok = self.cache.text(ctx, id, text);
        self.refused(ok, id, "text", log);
    }
    /// A typed write (see `ui_writes.rs`): `render` runs only on a change.
    fn pk<K: Into<Key> + Copy>(
        &mut self,
        ctx: &mut StableClient<'_>,
        id: NodeId,
        site: u8,
        values: K,
        render: impl FnOnce(K) -> String,
        log: &Logger,
    ) -> bool {
        let ok = self.cache.props_keyed(ctx, id, site, values, render);
        self.refused(ok, id, "property", log)
    }
    fn vis(&mut self, ctx: &mut StableClient<'_>, id: NodeId, on: bool, log: &Logger) {
        self.pk(ctx, id, VIS, (on,), |(on,)| format!("visible: {on};"), log);
    }

    /// The next purchase under automatic shopping: its icon, the gold still
    /// needed, and the tooltip (next step, items affordable at base now, and
    /// the game's upgrade branches).
    fn automatic_next(
        &self,
        s: &Snapshot,
        f: &crate::purchase_tracker::Forecast,
        name: &dyn Fn(&str) -> String,
    ) -> (Option<Icon>, String, String) {
        let key = f
            .next
            .as_ref()
            .map_or(f.target.as_str(), |n| n.key.as_str());
        let text = purchase_requirement(f, s.gold);
        let mut tooltip = format!("{}\n", name(&f.target));
        if let Some(next) = &f.next {
            tooltip.push_str(&format!(
                "{}\n{}\n",
                crate::lang::trf(
                    "Next: {item} · {price} gold",
                    &[("item", &name(&next.key)), ("price", &next.price)]
                ),
                crate::lang::trf(
                    "{gold} more gold",
                    &[("gold", &next.price.saturating_sub(s.gold))]
                )
            ));
        }
        if !f.affordable.is_empty() {
            tooltip.push_str(crate::lang::tr("At base now:"));
            tooltip.push('\n');
            for p in &f.affordable {
                tooltip.push_str(&crate::lang::trf(
                    "{item} · {price} gold",
                    &[("item", &name(&p.key)), ("price", &p.price)],
                ));
                tooltip.push('\n');
            }
        }
        if f.branching {
            tooltip.push_str(crate::lang::tr(
                "The game chooses an upgrade branch when buying:",
            ));
            tooltip.push('\n');
            tooltip.push_str(crate::lang::tr("A + after the HUD amount means the minimum shortfall; the chosen branch may cost more."));
            tooltip.push('\n');
            for p in &f.alternatives {
                tooltip.push_str(&crate::lang::trf(
                    "{item} · {price} gold · {gold} more gold",
                    &[
                        ("item", &name(&p.key)),
                        ("price", &p.price),
                        ("gold", &p.price.saturating_sub(s.gold)),
                    ],
                ));
                tooltip.push('\n');
            }
            tooltip.push_str(crate::lang::tr("Further purchases are not yet fixed."));
        }
        (self.item_icon(key), text, tooltip)
    }

    fn purchase(&mut self, ctx: &mut StableClient<'_>, snapshot: Option<&Snapshot>, log: &Logger) {
        // Manual shopping: the next purchase follows the player's shop queue.
        if let (Some(s), Some(old)) = (snapshot, self.purchase_inputs.as_ref()) {
            if old.key == s.key
                && old.player == s.player
                && old.gold == s.gold
                && old.items == s.items
                && old.build == s.build
                && old.metadata_count == self.live_items.len()
                && crate::shop::SHOP.manual_queue_is(old.queue.as_deref())
            {
                return;
            }
        }
        let shop = crate::shop::SHOP.view().filter(|v| v.manual);
        let inputs = snapshot.map(|s| PurchaseInputs {
            key: s.key,
            player: s.player,
            gold: s.gold,
            items: s.items.clone(),
            build: s.build.clone(),
            metadata_count: self.live_items.len(),
            queue: shop.as_ref().map(|v| v.queue.clone()),
        });
        if inputs.is_some() && inputs == self.purchase_inputs {
            return;
        }
        // Log once per inventory/build/metadata change, never on gold ticks.
        let trace = inputs.as_ref().is_some_and(|new| {
            self.purchase_inputs.as_ref().is_none_or(|old| {
                new.key != old.key
                    || new.player != old.player
                    || new.items != old.items
                    || new.build != old.build
                    || new.metadata_count != old.metadata_count
            })
        });
        self.purchase_inputs = inputs;
        let metadata = crate::purchase_tracker::metadata(&self.live_items);
        let name = |key: &str| {
            crate::tooltips::translated(ctx, &format!("#asset/base/text/item?{key}.name"))
                .unwrap_or_else(|| {
                    metadata
                        .get(key)
                        .map_or(key, |i| i.name.as_str())
                        .replace('_', " ")
                })
        };
        let forecast = snapshot.and_then(|s| {
            s.build
                .as_ref()
                .and_then(|b| crate::purchase_tracker::forecast(&metadata, b, &s.items, s.gold))
        });
        self.purchase_price = forecast
            .as_ref()
            .and_then(|f| f.next.as_ref())
            .map(|n| n.price as u64);
        let unavailable = forecast.is_none();
        log_purchase_trace(trace, snapshot, &metadata, &forecast, log);
        let manual = shop.as_ref().zip(snapshot).map(|(v, s)| {
            let vanilla = crate::settings::option("shop_vanilla_order") == 1.;
            let (target, step) = crate::shop::upcoming(&v.cat, &v.live, &v.orders, vanilla)?;
            let next = v.cat[step.item()].key.clone();
            let price = v.cat[step.item()].price;
            Some((v.cat[target].key.clone(), next, price, s.gold))
        });
        self.purchase_blank = matches!(manual, Some(None));
        let (icon, text, tooltip) = match (snapshot, forecast) {
            _ if self.purchase_blank => (
                None,
                String::new(),
                crate::lang::tr("Manual shopping: nothing queued. Open the shop (P) to buy.")
                    .into(),
            ),
            _ if manual.is_some() => {
                let (target, next, price, gold) = manual.clone().flatten().expect("queued step");
                let short = price.saturating_sub(gold);
                let tooltip = format!(
                    "{}\n{}\n{}",
                    name(&target),
                    crate::lang::trf(
                        "Next: {item} · {price} gold",
                        &[("item", &name(&next)), ("price", &price)]
                    ),
                    if short == 0 {
                        crate::lang::tr("Buys at base").to_owned()
                    } else {
                        crate::lang::trf("{gold} more gold", &[("gold", &short)])
                    }
                );
                let text = if short == 0 {
                    "0".into()
                } else {
                    format!("−{short}")
                };
                (self.item_icon(&next), text, tooltip)
            }
            (Some(s), Some(f)) if !f.completed => self.automatic_next(s, &f, &name),
            (Some(_), Some(_)) => (
                None,
                "✓".into(),
                crate::lang::tr("Automatic build complete").into(),
            ),
            _ => (
                None,
                "—".into(),
                crate::lang::tr("Automatic purchase information is not available yet.").into(),
            ),
        };
        let unavailable = unavailable && manual.is_none();
        self.view.next_unavailable = unavailable;
        let ready = text == "0" || text == "✓";
        self.purchase_ready = ready;
        for node in ["purchase_coin", "purchase_check"] {
            self.props(ctx, node, "visible: false;".into(), log);
        }
        self.view.purchase.color = if ready { 0xfdee00ff } else { 0xcbc9c7ff };
        self.view.purchase.set(&text);
        self.purchase_tooltip = tooltip;
        // The purchase column (1.7.11-dev7): the target and its route, the
        // second tile, the gold still needed and the turret's orders. Its
        // target tile shows the target; without one (no data yet), the
        // next purchase as before.
        let target = self.column_view();
        let icon = target.or(icon);
        self.purchase_icon = icon.clone();
        let next_icon = self.cache.node(&format!("{PATH}.next.icon"));
        self.icon(ctx, (next_icon, None), icon, log);
    }
}

/// One frame's inputs to [`HudUi::apply`].
struct Frame<'a> {
    active: bool,
    playing: bool,
    snapshot: Option<&'a Snapshot>,
    artwork: Option<&'a Artwork>,
    skills: HudSkills,
    chip: Option<crate::hud_draw::Chip>,
    cursor: Option<(f32, f32)>,
    pressed: bool,
}

// An uncertain branch uses one compact minimum, never a wrapping range.
fn purchase_requirement(f: &crate::purchase_tracker::Forecast, gold: usize) -> String {
    if !f.affordable.is_empty() {
        return "0".into();
    }
    if let Some(next) = &f.next {
        return format!("−{}", next.price.saturating_sub(gold));
    }
    let mut costs = f.alternatives.iter().map(|p| p.price.saturating_sub(gold));
    let Some(first) = costs.next() else {
        return "?".into();
    };
    let (lo, hi) = costs.fold((first, first), |(lo, hi), n| (lo.min(n), hi.max(n)));
    if hi == 0 {
        "0".into()
    } else if lo == hi {
        lo.to_string()
    } else {
        format!("{lo}+")
    }
}

mod apply;
mod items;
mod skills;
mod tooltip;
use items::{inventory_tile, tile_hover_in};
#[cfg(test)]
#[cfg(test)]
use skills::{
    charge_display, charge_mark_x, cooldown_edge_y, denied_strength, edge_warmth, grey, ready_cue,
    ready_flash_strength, skill_unavailable, slot_glow_color,
};
#[cfg(test)]
use tooltip::tooltip_allowed;

#[cfg(test)]
use skills::cooldown;
#[cfg(test)]
mod tests;
