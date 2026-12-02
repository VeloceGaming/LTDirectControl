//! Portrait-only preparation; clicks enqueue phase/key-bound choices.
//!
//! Since 1.6.0-perf-dev3 the strip's buttons, boxes and glyphs are drawn
//! (`session_draw.rs`) and their clicks are the mod's own hit tests
//! ([`SessionUi::clicks`]): a press that starts on a shown button and is
//! released on the same button clicks it, once (`ui_click::once`), unless
//! the Settings window or the shop covers the cursor. The tree keeps the
//! root, the lane tiles' champion portraits, the vision group's eye glyphs
//! and the tooltip.
use crate::{
    camera::Rect,
    native_timing::{MatchKey, NativeTiming, Phase},
    own_selection::PlayerIdentity,
    session_deck,
    session_row::{self, Control},
    ui_graphics,
    ui_writes::{NodeId, PropCache},
    Logger,
};
use mod_api_stable::StableClient;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
pub(crate) const PATH: &str = "ingame.lt_session_controls";
/// The game's own portrait row at the bottom left (one tile per player).
const GAME_SLOTS: &str = "ingame.champion_detail_slots";
/// What the pointer is over on the spectating deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeckControl {
    Key,
    Watch,
    /// One of your athletes, by lane: a tile in the game's row (spectating)
    /// or a face on the character select.
    Tile(usize),
}
/// The strip root's width (`session_draw::STRIP`).
const STRIP_W: f32 = crate::session_draw::STRIP.0;
/// How far below its place the row starts when it rises.
const ROW_SLIDE: f32 = 80.;
/// Phases in which the controlled champion may be changed.
pub fn swappable(phase: Option<Phase>) -> bool {
    matches!(
        phase,
        Some(Phase::Ready | Phase::Running | Phase::Paused | Phase::Ai)
    )
}
#[derive(Default)]
struct Events {
    choice: Option<(MatchKey, u64, usize)>,
    settings_open: bool,
    team: bool,
    vision: Option<crate::camera::Vision>,
    /// The swap column is open (in a match).
    swap: bool,
}
#[cfg(test)]
pub(crate) fn template_for_test() -> String {
    template()
}
/// What stays in the UI tree: the root (its anchoring follows the phase),
/// the lane tiles as containers of the champion portraits, the vision
/// buttons as containers of their eye glyphs (whose ink tweens), and the
/// tooltip. Everything else is drawn (`session_draw.rs`) at its node's z.
fn template() -> String {
    let mut s=String::from("lt_session_controls:empty { width: 512px; height: 84px; anchor_x: 0.5; anchor_y: 1; pivot_x: 0.5; pivot_y: 1; y: -10px; z: 1100; ignore_event: true;\n");
    for lane in 0..5 {
        s.push_str(&format!("#lane{lane}:empty {{ x: {}px; y: 4px; width: 32px; height: 32px; z: 1102; visible: false; ignore_event: true; #portrait:image {{ x: 0px; y: 0px; width: 32px; height: 32px; z: 1104; sample_linear: false; ignore_event: true; visible: false; }} }}\n",lane*80));
    }
    for node in ["vision_own", "vision_other", "vision_all"] {
        s.push_str(&format!("#{node}:empty {{ x: 0px; y: 0px; width: 48px; height: 44px; z: 1102; visible: false; ignore_event: true; "));
        s.push_str(&ui_graphics::image("glyph", "ef_eye", 11, 9, 26, 1105));
        s.push_str("}\n");
    }
    // The spectating deck's portrait (session_deck.rs), placed per frame.
    s.push_str("#deck_face:image { x: 0px; y: 0px; width: 32px; height: 32px; z: 1106; sample_linear: false; ignore_event: true; visible: false; }
");
    // The character select's five faces (1.7.9-dev6).
    for i in 0..5 {
        s.push_str(&format!("#pick{i}:image {{ x: 0px; y: 0px; width: 32px; height: 32px; z: 1106; sample_linear: false; ignore_event: true; visible: false; }}
"));
    }
    s.push_str(r##"#tooltip:color { x: 0px; y: -68px; width: 310px; height: 56px; z: 1200; color: #~1e1e1dd9; ignore_event: true; visible: false; rounding: Uniform { rounding: 3; } #text:label { @"asset/base/style/main#label"; x: 12px; y: 8px; width: 286px; height: 40px; size: 20; color: #ffffffff; ignore_event: true; z: 1201; } }
    }"##);
    crate::hud_style::fonts(s)
}
#[derive(Default)]
pub struct SessionUi {
    spawn_at: Option<Instant>,
    events: Arc<Mutex<Events>>,
    cache: crate::ui_writes::PropCache,
    portraits: HashMap<String, String>,
    attempted: HashMap<String, (String, Instant)>,
    motion: crate::hud_motion::Motion,
    // motion: pass
    /// The HUD motion pass (hud_motion_pass.rs).
    pass: crate::hud_motion_pass::Pass,
    /// The row rises from below when it appears and when it changes between
    /// its buttons and the AI phase's Take control button (1.7.7-dev5), in
    /// step with the HUD's panels (`hud_look::Presence`).
    row_slide: crate::hud_look::Presence,
    row_mode: Option<bool>,
    /// The strip's remaining tree nodes in `cache` (1.6.0).
    nodes: Option<std::sync::Arc<Nodes>>,
    /// The keys the row's tooltips and the deck name, as bound now.
    keys: crate::session_draw::SessionKeys,
    /// The row as it was on screen (the clicks' hit tests use it), the
    /// control a press began on, the last click and when (flash, sparks),
    /// the vision shown and when it changed (the brackets' fly-in).
    row: session_row::RowView,
    row_press: Option<Control>,
    row_click: Option<(Control, Instant)>,
    row_vision: Option<(usize, Instant)>,
    /// The strip root's rectangle last frame.
    root: Option<(f32, f32, f32, f32)>,
    /// The left button last frame, and the button a press started on.
    was_pressed: bool,
    /// This frame's commands (`session_draw.rs`), sent in `post_render`.
    pub(crate) list: crate::draw_list::DrawList,
    /// `draw_list::check_origin`'s state.
    origin_checked: u8,
    /// The spectating deck and the character select (1.7.9-dev5, dev6):
    /// what it showed, the control a press began on, when it appeared (the
    /// light sweep), the chosen player and when (the brackets' fly-in), the
    /// last click and when (flash, sparks), when the pointer came over
    /// Watch (the blink), the faces shown, the row logged.
    deck: session_deck::DeckView,
    deck_press: Option<DeckControl>,
    deck_since: Option<Instant>,
    deck_selected: Option<(Option<usize>, Instant)>,
    deck_click: Option<(DeckControl, Instant)>,
    deck_watch_hover: Option<Instant>,
    deck_face: String,
    deck_picks: [String; 5],
    deck_logged: bool,
}
/// Write sites in the strip's cache: `VIS` is always `visible: {on};`.
const VIS: u8 = 0;
const S1: u8 = 1;
/// One button (or swap tile) of the strip: its tweens' names, and for a
/// lane tile its container and portrait in the tree.
struct Button {
    name: &'static str,
    root: NodeId,
    portrait: NodeId,
}
/// The strip's nodes and paths, found once.
struct Nodes {
    root: NodeId,
    /// Each vision button's container and eye glyph.
    vision: [(NodeId, NodeId); 3],
    tooltip: NodeId,
    /// The spectating deck's portrait, the character select's faces.
    deck_face: NodeId,
    picks: [NodeId; 5],
    /// primary, watch, release, camera, settings, tab, swap, lane0..lane4.
    buttons: Vec<Button>,
    /// Each lane's portrait node name and path (`lane{n}.portrait`).
    portraits: [(String, String); 5],
    /// The clickable controls' paths, in `CLICKABLE` order.
    clickable: [String; 15],
}
const BUTTONS: [&str; 12] = [
    "primary", "watch", "release", "camera", "settings", "tab", "swap", "lane0", "lane1", "lane2",
    "lane3", "lane4",
];
impl Nodes {
    fn new(c: &mut PropCache) -> Self {
        let root = c.node(PATH);
        let mut id = |node: &str| c.node(&format!("{PATH}.{node}"));
        let buttons = BUTTONS
            .iter()
            .map(|name| Button {
                name,
                root: id(name),
                portrait: id(&format!("{name}.portrait")),
            })
            .collect();
        let vision = ["vision_own", "vision_other", "vision_all"]
            .map(|n| (id(n), id(&format!("{n}.glyph"))));
        Self {
            root,
            vision,
            tooltip: id("tooltip"),
            deck_face: id("deck_face"),
            picks: std::array::from_fn(|i| id(&format!("pick{i}"))),
            buttons,
            portraits: std::array::from_fn(|lane| {
                let node = format!("lane{lane}.portrait");
                let path = format!("{PATH}.{node}");
                (node, path)
            }),
            clickable: CLICKABLE.map(|node| format!("{PATH}.{node}")),
        }
    }
    fn button(&self, name: &str) -> &Button {
        self.buttons
            .iter()
            .find(|b| b.name == name)
            .expect("a strip button")
    }
}
/// Two f32 values in one key part.
fn pair(a: f32, b: f32) -> u64 {
    u64::from(a.to_bits()) << 32 | u64::from(b.to_bits())
}
fn unpair(v: u64) -> (f32, f32) {
    (f32::from_bits((v >> 32) as u32), f32::from_bits(v as u32))
}
/// The clickable controls, for the hover sound.
const CLICKABLE: [&str; 15] = [
    "primary",
    "release",
    "watch",
    "camera",
    "settings",
    "tab",
    "vision_own",
    "vision_other",
    "vision_all",
    "swap",
    "lane0",
    "lane1",
    "lane2",
    "lane3",
    "lane4",
];

impl SessionUi {
    pub fn take_settings(&self) -> bool {
        self.events
            .lock()
            .is_ok_and(|mut e| std::mem::take(&mut e.settings_open))
    }
    pub fn team_open(&self) -> bool {
        self.events.lock().is_ok_and(|e| e.team)
    }
    pub fn take_choice(
        &self,
        phase: Option<Phase>,
        key: Option<MatchKey>,
        generation: u64,
    ) -> Option<usize> {
        let (bound, bound_generation, lane) = self.events.lock().ok()?.choice.take()?;
        (swappable(phase) && key == Some(bound) && generation == bound_generation).then_some(lane)
    }
    /// Esc, or a swap made by key: the column folds away.
    pub fn close_swap(&self) {
        if let Ok(mut e) = self.events.lock() {
            e.swap = false;
        }
    }
    /// The swap button's click (window tests cannot fake the game's event).
    #[cfg(test)]
    pub(crate) fn open_swap_for_test(&self) {
        self.events.lock().unwrap().swap = true;
    }
    /// Place a deck face (`deck_face`, `pick0..4`) or a swap column
    /// portrait's container (`lane0..4`) at `at` (in the root's
    /// coordinates) and show it, or hide it with `None`. Every write to
    /// these nodes goes through this one cached site, so a show and a hide
    /// can never be skipped against each other's memory (1.7.9-dev7).
    fn face(&mut self, ctx: &mut StableClient<'_>, id: NodeId, at: Option<(f32, f32)>) {
        let key = at.map_or((0, 0), |(x, y)| (pair(x, y), 1u64));
        self.cache.props_keyed(ctx, id, S1, key, |(xy, shown)| {
            if shown == 1 {
                let (x, y) = unpair(xy);
                format!("x: {x}px; y: {y}px; visible: true;")
            } else {
                "visible: false;".into()
            }
        });
    }
    fn vis(&mut self, ctx: &mut StableClient<'_>, id: NodeId, on: bool) {
        self.cache
            .props_keyed(ctx, id, VIS, (on,), |(on,)| format!("visible: {on};"));
    }
    fn portrait(
        &mut self,
        ctx: &mut StableClient<'_>,
        n: &Nodes,
        lane: usize,
        name: &str,
        size: f32,
    ) {
        let (node, path) = &n.portraits[lane];
        if !name.is_empty()
            && self.portraits.get(node).is_none_or(|n| n != name)
            && self.attempted.get(node).is_none_or(|(old, at)| {
                old != name || crate::clock::since(at) >= Duration::from_secs(1)
            })
        {
            self.attempted
                .insert(node.clone(), (name.into(), crate::clock::now()));
            if ctx.ui_set_champion_icon(path, name, size, size, 2.) {
                self.portraits.insert(node.clone(), name.into());
            }
        }
        let shown = self.portraits.get(node).is_some_and(|n| n == name);
        let id = n.button(&node[..5]).portrait;
        self.vis(ctx, id, shown);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        ctx: &mut StableClient<'_>,
        timing: &Arc<NativeTiming>,
        players: &[PlayerIdentity],
        selected: Option<usize>,
        camera: &Arc<crate::camera::CameraControl>,
        _settings: &crate::settings::Settings,
        cursor: Option<(f32, f32)>,
        pressed: bool,
        log: &Logger,
        bounds: &mut Vec<Rect>,
    ) {
        let Some(
            phase @ (Phase::Loading | Phase::Ready | Phase::Running | Phase::Paused | Phase::Ai),
        ) = timing.ui_phase()
        else {
            self.row.shown = false;
            self.list.clear();
            (self.was_pressed, self.row_press) = (false, None);
            // Write only on a change (this runs every frame).
            if ctx.ui_visible(PATH) != Some(false) && ctx.ui_exists(PATH) {
                ctx.ui_set_visible(PATH, false);
            }
            self.motion.reset();
            self.pass.reset(); // motion: pass
            if let Ok(mut e) = self.events.lock() {
                e.team = false;
            }
            return;
        };
        // The row as it was on screen stays for this frame's clicks (they
        // are tested before it is drawn again; 1.7.9-dev10).
        self.list.clear();
        if !ctx.ui_exists(PATH) {
            if self
                .spawn_at
                .is_some_and(|t| crate::clock::since(t) < Duration::from_secs(1))
            {
                return;
            }
            self.spawn_at = Some(crate::clock::now());
            self.cache.clear();
            self.portraits.clear();
            self.attempted.clear();
            self.row = Default::default();
            if !ctx.ui_spawn_source("ingame", &crate::ui_theme::themed(&template()))
                || !ctx.ui_exists(PATH)
            {
                return;
            }
            log.write("SESSION portrait UI spawned");
        }
        // Write only on a change, as the HUD does (not every frame).
        crate::ui_root::show(ctx, PATH);
        let n = match &self.nodes {
            Some(n) => n.clone(),
            None => {
                let n = std::sync::Arc::new(Nodes::new(&mut self.cache));
                self.nodes = Some(n.clone());
                n
            }
        };
        // Before Start and while the AI plays: the spectating deck only.
        if matches!(phase, Phase::Loading | Phase::Ready | Phase::Ai) {
            self.deck(
                ctx, &n, phase, players, selected, timing, cursor, pressed, log, bounds,
            );
            return;
        }
        if self.deck.shown || self.deck_since.is_some() {
            self.face(ctx, n.deck_face, None);
            for id in n.picks {
                self.face(ctx, id, None);
            }
            self.deck = Default::default();
            self.deck_since = None;
            self.deck_press = None;
            self.deck_selected = None;
            self.deck_click = None;
            self.deck_watch_hover = None;
        }
        // Clicks first, as the game's click events came before this frame's
        // update; on the layout that was on screen.
        if let Some(clicked) = self.clicks(cursor, pressed) {
            let k = CLICKABLE.iter().position(|c| *c == clicked).unwrap_or(0);
            if crate::ui_click::once(&n.clickable[k]) {
                self.click(clicked, timing, camera);
            }
        }
        self.strip(
            ctx, &n, phase, players, selected, camera, cursor, pressed, bounds,
        );
        // The row is drawn from the `ingame` corner; the root must agree.
        let ingame = ctx.ui_node_rect("ingame").unwrap_or((0., 0., 1920., 1080.));
        let drawn = (ingame.0 + 8., self.row.at.1 + session_row::H + 10. - 56.);
        crate::draw_list::check_origin(
            "session strip",
            drawn,
            self.root,
            &mut self.origin_checked,
            log,
        );
    }
    /// The control a press-and-release clicked this frame: the press began
    /// on a control of the row as it was on screen and the release came
    /// over the same one, with neither the Settings window nor the shop
    /// over the cursor (they take the game's clicks there).
    fn clicks(&mut self, cursor: Option<(f32, f32)>, pressed: bool) -> Option<&'static str> {
        let covered = covered(cursor);
        let under = cursor
            .filter(|_| !covered && self.row.shown)
            .and_then(|p| session_row::control_at(&self.row, p));
        if pressed && !self.was_pressed {
            self.row_press = under;
        }
        let click = (!pressed && self.was_pressed)
            .then_some(self.row_press)
            .flatten()
            .filter(|on| under == Some(*on));
        if !pressed {
            self.row_press = None;
        }
        self.was_pressed = pressed;
        if let Some(c) = click.filter(|c| !matches!(c, Control::Lane(_))) {
            self.row_click = Some((c, crate::clock::now()));
        }
        click.map(control_name)
    }
    /// What a click on `control` does (the 1.5.3 click handlers).
    fn click(
        &self,
        control: &str,
        timing: &Arc<NativeTiming>,
        camera: &Arc<crate::camera::CameraControl>,
    ) {
        // The events lock only where the old handler took it.
        let events = |f: &mut dyn FnMut(&mut Events)| {
            if let Ok(mut e) = self.events.lock() {
                f(&mut e);
            }
        };
        match control {
            "primary" => timing.request_action(true),
            "release" => timing.request_action(false),
            "camera" => camera.request_toggle(),
            "settings" => events(&mut |e| e.settings_open = true),
            "vision_own" => events(&mut |e| e.vision = Some(crate::camera::Vision::Own)),
            "vision_other" => events(&mut |e| e.vision = Some(crate::camera::Vision::Other)),
            "vision_all" => events(&mut |e| e.vision = Some(crate::camera::Vision::All)),
            "swap" => events(&mut |e| e.swap = !e.swap),
            lane => {
                let Some(lane) = lane.strip_prefix("lane").and_then(|l| l.parse().ok()) else {
                    return;
                };
                let Some(key) = timing.match_key() else {
                    return;
                };
                events(&mut |e| {
                    // The tiles are the open swap column.
                    if swappable(timing.phase()) && e.swap {
                        e.choice = Some((key, timing.generation(), lane));
                        e.swap = false;
                    }
                });
            }
        }
    }
    /// The button row while you play (1.7.9-dev9, `session_row.rs`): its
    /// view, the swap column's portraits (tree nodes), the hover sound and
    /// the camera's blocked rectangles.
    #[allow(clippy::too_many_arguments)]
    fn strip(
        &mut self,
        ctx: &mut StableClient<'_>,
        n: &Nodes,
        phase: Phase,
        players: &[PlayerIdentity],
        selected: Option<usize>,
        camera: &Arc<crate::camera::CameraControl>,
        cursor: Option<(f32, f32)>,
        pressed: bool,
        bounds: &mut Vec<Rect>,
    ) {
        // The row rises from below when it appears (1.7.7-dev5).
        if self.row_mode != Some(false) {
            self.row_mode = Some(false);
            self.row_slide.set(false);
        }
        let slide = (ROW_SLIDE * (1. - self.row_slide.step(true))).round();
        self.keys.follow(&crate::settings::current_shared());
        self.cache
            .props_keyed(ctx, n.root, S1, (false, slide, 0f32), |(_, slide, _)| {
                format!("width: {STRIP_W}px; height: 56px; anchor_x: 0; anchor_y: 1; pivot_x: 0; pivot_y: 1; x: 8px; y: {slide}px;")
            });
        // The old tree pieces stay hidden: the vision eyes, the tooltip.
        for (node, _) in n.vision {
            self.vis(ctx, node, false);
        }
        self.vis(ctx, n.tooltip, false);
        if let Some(vision) = self.events.lock().ok().and_then(|mut e| e.vision.take()) {
            camera.set_vision(vision);
        }
        let ingame = ctx.ui_node_rect("ingame").unwrap_or((0., 0., 1920., 1080.));
        let mut v = session_row::RowView {
            shown: !crate::ui_root::hidden(),
            at: (
                ingame.0 + 8.,
                ingame.1 + ingame.3 - 10. - session_row::H + slide,
            ),
            paused: phase == Phase::Paused,
            camera_locked: camera.locked(),
            vision: camera.vision().index(),
            ..Default::default()
        };
        // The swap column: open on its key, closed by a press elsewhere.
        let open = self.events.lock().is_ok_and(|e| e.swap);
        if open {
            v.swap = (0..5)
                .filter_map(|lane| players.iter().find(|p| p.lane == lane))
                .map(|p| session_row::SwapTile {
                    lane: p.lane,
                    chosen: selected == Some(p.player),
                })
                .collect();
        }
        let covered = covered(cursor);
        let under = cursor
            .filter(|_| !covered && v.shown)
            .and_then(|p| session_row::control_at(&v, p));
        if open && pressed && !matches!(under, Some(Control::Swap | Control::Lane(_))) {
            self.close_swap();
        }
        v.hover = under;
        v.held = under.filter(|c| pressed && self.row_press == Some(*c));
        v.click = self.row_click.and_then(|(c, at)| {
            let t = crate::clock::since(at).as_secs_f32() / 0.16;
            (t < 1.).then_some((c, t))
        });
        // The vision brackets fly in (10 px out to 0 in 150 ms) on a change.
        if self.row_vision.map(|(i, _)| i) != Some(v.vision) {
            self.row_vision = Some((v.vision, crate::clock::now()));
        }
        v.spread = self.row_vision.map_or(0., |(_, at)| {
            let t = (crate::clock::since(at).as_secs_f32() / 0.15).min(1.);
            ((1. - t) * 5.).round() * 2.
        });
        // The tooltip, the key as a cap.
        let keys = &self.keys;
        v.tip = under.and_then(|c| {
            let (text, named): (&str, Vec<(&str, &str)>) = match c {
                Control::Pause if v.paused => (
                    crate::lang::tr("Resume · {key}"),
                    vec![("key", keys.start.text())],
                ),
                Control::Pause => (
                    crate::lang::tr("Pause · {key}"),
                    vec![("key", keys.start.text())],
                ),
                Control::Ai => (
                    crate::lang::tr("Return control to AI · {key}"),
                    vec![("key", keys.release.text())],
                ),
                Control::Camera => (
                    crate::lang::tr("Lock camera · {key}\nHold {follow} to follow"),
                    vec![("key", keys.camera.text()), ("follow", keys.follow.text())],
                ),
                Control::Swap => (crate::lang::tr("Swap athlete"), vec![]),
                Control::Settings => (crate::lang::tr("Settings"), vec![]),
                Control::Vision(0) => (crate::lang::tr("Own-team vision"), vec![]),
                Control::Vision(1) => (crate::lang::tr("Opposing-team vision"), vec![]),
                Control::Vision(_) => (crate::lang::tr("All-team vision"), vec![]),
                Control::Lane(lane) => {
                    let name = players
                        .iter()
                        .find(|p| p.lane == lane)
                        .map(|p| crate::tooltips::champion_name(ctx, &p.champion))?;
                    return Some(vec![vec![session_row::TipPart::Text(name)]]);
                }
            };
            Some(session_row::tip_parts(text, &named))
        });
        // The column's portraits: tree nodes, 32 px inside each tile, in the
        // root's coordinates (the strip root's corner on screen).
        let root_at = (ingame.0 + 8., ingame.1 + ingame.3 - 56. + slide);
        for lane in 0..5 {
            if let Some(p) = players.iter().find(|p| p.lane == lane) {
                self.portrait(ctx, n, lane, &p.champion, 32.);
            }
            let b = &n.buttons[7 + lane];
            let place = v
                .swap
                .iter()
                .position(|t| t.lane == lane)
                .filter(|_| v.shown)
                .map(|i| {
                    let (x, y) = session_row::portrait(&v, i);
                    (x - root_at.0, y - root_at.1)
                });
            // One write site for the container (shown here, hidden by the
            // deck too), as for the deck's faces (1.7.9-dev7).
            let root = b.root;
            self.face(ctx, root, place);
        }
        let root = ctx.ui_node_rect(PATH);
        self.root = root;
        self.list.clear();
        session_row::build(&v, &mut self.list);
        if v.shown {
            for (x, y, w, h) in session_row::bounds(&v) {
                if w > 0. {
                    bounds.push(Rect { x, y, w, h });
                }
            }
        }
        self.row = v;
    }
}
/// A row control's name in the old click table (`CLICKABLE`, `click`).
fn control_name(c: Control) -> &'static str {
    match c {
        Control::Pause => "primary",
        Control::Ai => "release",
        Control::Camera => "camera",
        Control::Swap => "swap",
        Control::Settings => "settings",
        Control::Vision(0) => "vision_own",
        Control::Vision(1) => "vision_other",
        Control::Vision(_) => "vision_all",
        Control::Lane(lane) => ["lane0", "lane1", "lane2", "lane3", "lane4"][lane.min(4)],
    }
}
/// The Settings window covers the strip; the shop window may.
fn covered(cursor: Option<(f32, f32)>) -> bool {
    crate::ui_state::SETTINGS_OPEN.load(std::sync::atomic::Ordering::Relaxed)
        || cursor.is_some_and(|p| {
            crate::shop_ui::AREA
                .lock()
                .is_ok_and(|area| area.is_some_and(|a| a.contains(p)))
        })
}
mod deck;
#[cfg(test)]
mod tests;
