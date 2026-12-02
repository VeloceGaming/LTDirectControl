//! Ten player status cards from the bound live worker, never replay candidates.
use crate::ui_writes::{NodeId, PropCache};
use crate::{own_selection::MatchKey, Logger};
use mod_api_stable::StableClient;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

pub const PATH: &str = "ingame.lt_team_status";

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub id: usize,
    pub side: usize,
    pub lane: usize,
    pub champion: String,
    pub alive: Option<bool>,
    pub respawn: usize,
    pub level: usize,
    pub gold: usize,
    pub kda: (usize, usize, usize),
    pub cs: usize,
    pub items: Vec<String>,
    pub build: Option<Vec<String>>,
}
#[derive(Default)]
struct State {
    key: Option<MatchKey>,
    sampled: Option<usize>,
    at: Option<Instant>,
    players: Vec<Player>,
}
#[derive(Default)]
pub struct TeamStatus(Mutex<State>);
impl TeamStatus {
    pub fn reset_session(&self) {
        if let Ok(mut s) = self.0.lock() {
            *s = State::default();
        }
    }
    pub fn needs_sample(&self, key: MatchKey, tick: usize) -> bool {
        self.0.lock().is_ok_and(|mut s| {
            if s.key != Some(key) {
                *s = State {
                    key: Some(key),
                    ..State::default()
                };
            }
            if s.sampled == Some(tick) || (s.at.is_some() && !tick.is_multiple_of(6)) {
                return false;
            }
            s.sampled = Some(tick);
            true
        })
    }
    pub fn observe(&self, key: MatchKey, mut players: Vec<Player>, log: &Logger) {
        let Ok(mut s) = self.0.lock() else { return };
        if s.key != Some(key) {
            return;
        }
        for p in &mut players {
            if let Some(old) = s
                .players
                .iter()
                .find(|old| old.id == p.id && old.side == p.side && old.lane == p.lane)
            {
                if p.champion.is_empty() {
                    p.champion.clone_from(&old.champion);
                }
                if p.build.is_none() {
                    p.build.clone_from(&old.build);
                }
                if old.alive != p.alive {
                    log.write(&format!("TEAM STATUS key={key:?} player={} side={} lane={} alive={:?} respawn_ticks={}", p.id, p.side, p.lane, p.alive, p.respawn));
                }
            }
        }
        s.players = players;
        s.at = Some(crate::clock::now());
    }
    /// This match's last sample. When every actor stops calling think (the
    /// nexus explosion) the last values stay frozen, as in a pause (the
    /// author, 2026-10-20, option a); timers never run on wall time.
    pub fn snapshot(&self, key: Option<MatchKey>) -> Vec<Player> {
        let Ok(s) = self.0.lock() else {
            return Vec::new();
        };
        if key.is_none() || s.key != key {
            return Vec::new();
        }
        s.players.clone()
    }
}

fn slot(players: &[Player], side: usize, lane: usize) -> Option<&Player> {
    let mut matches = players.iter().filter(|p| p.side == side && p.lane == lane);
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}
#[cfg(test)]
fn caption(p: &Player) -> String {
    let mut s = String::new();
    write_caption(p, &mut s);
    s
}
/// The respawn count over a portrait: nothing while alive, the seconds left
/// while dead, a dash at zero, "?" when unknown.
fn write_caption(p: &Player, out: &mut String) {
    use std::fmt::Write;
    match p.alive {
        Some(true) => {}
        Some(false) if p.respawn > 0 => {
            let _ = write!(out, "{}", p.respawn.div_ceil(60));
        }
        Some(false) => out.push('—'),
        None => out.push('?'),
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Geometry {
    columns: usize,
    rows: usize,
    row_height: usize,
    side_width: usize,
    width: usize,
    height: usize,
}
fn geometry(count: usize) -> Geometry {
    let columns = count.min(crate::inventory::TAB_COLUMNS);
    let rows = count.div_ceil(crate::inventory::TAB_COLUMNS).max(1);
    let row_height = (rows * 36 + 30).max(ROW_H);
    let items = (columns * 36).saturating_sub(4);
    let side_width = ITEMS_X + items + GAP_GOLD + GOLD_W + GOLD_RIGHT;
    Geometry {
        columns,
        rows,
        row_height,
        side_width,
        width: 2 * side_width + crate::team_draw::DIVIDER as usize,
        height: BAND_H + 5 * row_height,
    }
}
/// The columns of one side (1.7.7-dev7, design `hud-redesign-6.html` with
/// the K/D/A gap closed): the team band on top, then each row: the portrait
/// at 14-62, K/D/A right-aligned in a box ending at 174 (wide enough for
/// "12/12/12"), CS centred with equal gaps to the K/D/A and the items, the
/// items, gold right-aligned 14 px inside the side's edge. (x, width).
pub(crate) const BAND_H: usize = 46;
const ROW_H: usize = 66;
const CS_GAP: usize = 24;
pub(crate) const KDA: (usize, usize) = (72, 102);
pub(crate) const CS: (usize, usize) = (KDA.0 + KDA.1 + CS_GAP, 40);
pub(crate) const ITEMS_X: usize = CS.0 + CS.1 + CS_GAP;
const GAP_GOLD: usize = 16;
pub(crate) const GOLD_W: usize = 70;
const GOLD_RIGHT: usize = 14;
/// The gold column's left edge in a side `side_width` wide.
fn gold_x(side_width: usize) -> usize {
    side_width - GOLD_RIGHT - GOLD_W
}
/// Item tile `i`'s place in a row `row_height` tall (the tiles centred).
pub(crate) fn tile_at(i: usize, row_height: f32) -> (usize, usize) {
    let rows = (row_height as usize).saturating_sub(30) / 36;
    let top = (row_height as usize).saturating_sub(rows.max(1) * 36 - 4) / 2;
    (
        ITEMS_X + i % crate::inventory::TAB_COLUMNS * 36,
        top + i / crate::inventory::TAB_COLUMNS * 36,
    )
}
#[cfg(test)]
pub(crate) fn tile_for_test() -> String {
    item_tile(6)
}
/// An item tile's container (its box, inset and "?" are drawn,
/// `team_draw.rs`) and the item's icon, a sprite-sheet image.
fn item_tile(i: usize) -> String {
    format!("item{i}:empty {{ width: 32px; height: 32px; z: 1603; ignore_event: true; #icon:image {{ x: 1px; y: 1px; width: 30px; height: 30px; z: 1605; sample_linear: false; visible: false; ignore_event: true; }} }}")
}
#[cfg(test)]
pub(crate) fn template_for_test() -> String {
    template()
}
/// A match's id, the wins its series needs, and its teams (id, name).
type MatchTeams = (u64, usize, Vec<(usize, String)>);
/// What stays in the tree (1.6.1-dev1): the root (the panel's container,
/// shown while Tab is held), the side and row containers, the portraits
/// in their `portrait` containers and the item icons in their tiles. The
/// rest is drawn (`team_draw.rs`) at the z values these nodes had.
fn template() -> String {
    let mut s = String::from("lt_team_status:empty { anchor_x: 0.5; pivot_x: 0.5; anchor_y: 0.5; pivot_y: 0.5; y: -80px; z: 1600; ignore_event: true;\n");
    for side in 0..2 {
        s.push_str(&format!(
            "#side{side}:empty {{ y: 0px; ignore_event: true;\n#logo:image {{ x: {}px; y: {}px; width: {}px; height: {}px; z: 1603; sample_linear: false; visible: false; ignore_event: true; }}\n",
            crate::team_draw::LOGO.0,
            crate::team_draw::LOGO.1,
            crate::team_draw::LOGO.2,
            crate::team_draw::LOGO.3
        ));
        for lane in 0..5 {
            s.push_str(&format!("#lane{lane}:empty {{ ignore_event: true; z: 1601;\n#portrait:empty {{ x: 14px; y: 7px; width: 48px; height: 52px; z: 1603; ignore_event: true; #icon:image {{ anchor_x: 0.5; pivot_x: 0.5; anchor_y: 0.5; pivot_y: 0.5; width: 44px; height: 48px; z: 1605; sample_linear: false; visible: false; ignore_event: true; }} }}\n"));
            for i in 0..6 {
                s.push('#');
                s.push_str(&item_tile(i));
                s.push('\n');
            }
            s.push_str("}\n");
        }
        s.push_str("}\n");
    }
    s.push('}');
    s
}
/// One row of the panel: its tree nodes in the cache (1.6.1-dev1: the
/// row's container, the portrait and the item icons in their tiles).
struct Row {
    root: NodeId,
    icon: NodeId,
    icon_path: String,
    /// (tile, icon) per inventory slot, grown with the panel.
    items: Vec<(NodeId, NodeId)>,
    path: String,
}
struct Side {
    root: NodeId,
    logo: NodeId,
    rows: [Row; 5],
}
struct Nodes {
    root: NodeId,
    sides: [Side; 2],
}
impl Nodes {
    fn new(c: &mut PropCache) -> Self {
        let root = c.node(PATH);
        let sides = std::array::from_fn(|side| {
            let side_path = format!("{PATH}.side{side}");
            Side {
                root: c.node(&side_path),
                logo: c.node(&format!("{side_path}.logo")),
                rows: std::array::from_fn(|lane| {
                    let path = format!("{side_path}.lane{lane}");
                    Row {
                        icon: c.node(&format!("{path}.portrait.icon")),
                        root: c.node(&path),
                        icon_path: format!("{path}.portrait.icon"),
                        items: Vec::new(),
                        path,
                    }
                }),
            }
        });
        Self { root, sides }
    }
    fn grow(&mut self, c: &mut PropCache, count: usize) {
        for s in self.sides.iter_mut() {
            for r in s.rows.iter_mut() {
                for i in r.items.len()..count {
                    let item = format!("{}.item{i}", r.path);
                    r.items
                        .push((c.node(&item), c.node(&format!("{item}.icon"))));
                }
            }
        }
    }
}
fn vis_source((on,): (bool,)) -> String {
    format!("visible: {on};")
}
#[derive(Default)]
pub struct TeamUi {
    nodes: Option<Nodes>,
    cache: crate::ui_writes::PropCache,
    spawn_at: Option<Instant>,
    allocated: usize,
    portraits: HashMap<String, (String, Instant, bool)>,
    layout: Option<Geometry>,
    failed: bool,
    /// What the drawn elements show (1.6.1-dev1, `team_draw.rs`).
    view: crate::team_draw::TeamView,
    /// This frame's commands, sent in `post_render`.
    pub(crate) list: crate::draw_list::DrawList,
    /// `draw_list::check_origin`'s state.
    origin_checked: u8,
    /// (player, side, portrait box on screen) while the panel shows (pings.rs).
    pub(crate) portrait_rects: Vec<(usize, usize, crate::draw_list::Rect)>,
    /// The match the panel shows (the client sets it each frame).
    pub(crate) match_key: Option<crate::native_timing::MatchKey>,
    /// Per side: the header label and match the logo was set for, and
    /// whether the game drew it.
    logos: [Option<(String, u64, bool)>; 2],
    /// This match's wins needed and its teams (id, name), read once.
    teams: Option<MatchTeams>,
    /// Per row: the respawn wait's length while dead.
    death_totals: [[Option<usize>; 5]; 2],
}
impl TeamUi {
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        ctx: &mut StableClient<'_>,
        active: bool,
        players: &[Player],
        selected: Option<usize>,
        artwork: &crate::player_hud::HudUi,
        log: &Logger,
    ) {
        let mut n = self
            .nodes
            .take()
            .unwrap_or_else(|| Nodes::new(&mut self.cache));
        self.view.shown = false;
        self.panel(ctx, &mut n, active, players, selected, artwork, log);
        self.nodes = Some(n);
        // The draw list: only while the root shows this frame.
        self.list.clear();
        self.portrait_rects.clear();
        if self.view.shown {
            let ingame = ctx.ui_node_rect("ingame");
            crate::team_draw::build(&self.view, ingame, &mut self.list);
            self.portrait_rects = (0..10)
                .filter_map(|i| Some((slot(players, i / 5, i % 5)?.id, i / 5, i % 5)))
                .filter(|&(_, side, lane)| self.view.rows[side][lane].shown)
                .map(|(id, side, lane)| {
                    (
                        id,
                        side,
                        crate::team_draw::portrait_rect(&self.view, ingame, side, lane),
                    )
                })
                .collect();
            crate::draw_list::check_origin(
                "tab panel",
                crate::team_draw::origin(&self.view, ingame),
                ctx.ui_node_rect(PATH),
                &mut self.origin_checked,
                log,
            );
        }
    }
    /// Spawns item tiles up to `count` per row (the widest build decides).
    fn allocate_items(&mut self, ctx: &mut StableClient<'_>, count: usize, log: &Logger) {
        for i in self.allocated..count {
            let mut ok = true;
            for side in 0..2 {
                for lane in 0..5 {
                    ok &= ctx
                        .ui_spawn_source(&format!("{PATH}.side{side}.lane{lane}"), &item_tile(i));
                }
            }
            if !ok {
                log.write(&format!("TAB additional item node rejected index={i}"));
                break;
            }
            self.allocated = i + 1;
        }
    }

    /// The row's champion portrait (retried once a second after a refusal).
    fn portrait(&mut self, ctx: &mut StableClient<'_>, r: &Row, p: &Player) {
        let retry = self
            .portraits
            .get(&r.icon_path)
            .is_none_or(|(name, at, ok)| {
                name != &p.champion || (!ok && crate::clock::since(at) >= Duration::from_secs(1))
            });
        if retry && !p.champion.is_empty() {
            let ok = ctx.ui_set_champion_icon(&r.icon_path, &p.champion, 44., 48., 2.);
            self.portraits.insert(
                r.icon_path.clone(),
                (p.champion.clone(), crate::clock::now(), ok),
            );
        }
        let visible = self
            .portraits
            .get(&r.icon_path)
            .is_some_and(|(name, _, ok)| *ok && name == &p.champion);
        self.cache
            .props_keyed(ctx, r.icon, 0, (visible,), vis_source);
    }

    /// A row's numbers: yours marked, the dead shaded with the respawn wait
    /// filling, level, CS, gold and K/D/A.
    fn fill_row(&mut self, side: usize, lane: usize, p: &Player, selected: Option<usize>) {
        let row = &mut self.view.rows[side][lane];
        row.shown = true;
        row.mine = selected == Some(p.id);
        row.frame = [crate::hud_look::BLUE, crate::hud_look::RED][side];
        row.shade = p.alive != Some(true);
        // The respawn wait's length: the first count seen this death.
        let total = &mut self.death_totals[side][lane];
        *total = match p.alive {
            Some(false) if p.respawn > 0 => Some(total.unwrap_or(0).max(p.respawn)),
            Some(false) => *total,
            _ => None,
        };
        row.dead_fill = total
            .filter(|t| *t > 0 && p.alive == Some(false))
            .map(|t| 1. - p.respawn.min(t) as f32 / t as f32);
        let alive = match p.alive {
            Some(true) => 1u8,
            Some(false) => 0,
            None => 2,
        };
        row.timer.set((alive, p.respawn), |s| write_caption(p, s));
        row.level.set(p.level);
        row.cs.set(p.cs);
        row.gold.set(p.gold);
        row.kda.set(p.kda);
    }

    #[allow(clippy::too_many_arguments)]
    fn panel(
        &mut self,
        ctx: &mut StableClient<'_>,
        n: &mut Nodes,
        active: bool,
        players: &[Player],
        selected: Option<usize>,
        artwork: &crate::player_hud::HudUi,
        log: &Logger,
    ) {
        if !active || crate::ui_root::hidden() {
            if ctx.ui_exists(PATH) {
                let ok = self.cache.props_keyed(ctx, n.root, 0, (false,), vis_source);
                self.refused(ok, PATH, log);
            }
            if !active {
                self.spawn_at = None;
            }
            return;
        }
        if !ctx.ui_exists(PATH) {
            if self
                .spawn_at
                .is_some_and(|at| crate::clock::since(at) < Duration::from_secs(1))
            {
                return;
            }
            self.spawn_at = Some(crate::clock::now());
            if !self.spawn(ctx, log) {
                return;
            }
        }
        // The game buyer iterates this target vector; catalogue length does not
        // represent capacity. All rows share a column width, even for mixed plans.
        let count = players
            .iter()
            .map(|p| crate::inventory::slots(p.build.as_ref().map(Vec::len), p.items.len(), None))
            .max()
            .unwrap_or(0);
        self.allocate_items(ctx, count, log);
        n.grow(&mut self.cache, self.allocated);
        let g = geometry(count);
        if self.layout != Some(g) {
            log.write(&format!("TAB layout slots={count} geometry={g:?}"));
            self.layout = Some(g);
        }
        let (width, height) = (g.width, g.height);
        let ok = self
            .cache
            .props_keyed(ctx, n.root, 1, (width, height), |(width, height)| {
                format!("visible: true; width: {width}px; height: {height}px;")
            });
        self.refused(ok, PATH, log);
        let gold_x = gold_x(g.side_width);
        let v = &mut self.view;
        v.shown = true;
        v.size = (width as f32, height as f32);
        v.side_width = g.side_width as f32;
        v.row_height = g.row_height as f32;
        v.gold_x = gold_x as f32;
        self.bands(ctx, n, log);
        for side in 0..2 {
            let s = &n.sides[side];
            let ok = self.cache.props_keyed(
                ctx,
                s.root,
                1,
                (side, g.side_width, g.height),
                |(side, side_width, height)| {
                    format!(
                        "x: {}px; width: {side_width}px; height: {height}px;",
                        crate::team_draw::side_x(side_width as f32, side),
                    )
                },
            );
            self.refused(ok, PATH, log);
            for lane in 0..5 {
                let r = &s.rows[lane];
                let Some(p) = slot(players, side, lane) else {
                    self.view.rows[side][lane].shown = false;
                    let ok = self.cache.props_keyed(ctx, r.root, 0, (false,), vis_source);
                    self.refused(ok, &r.path, log);
                    continue;
                };
                self.cache.props_keyed(
                    ctx,
                    r.root,
                    1,
                    (lane, g.side_width, g.row_height),
                    |(lane, side_width, row_height)| {
                        format!(
                            "visible: true; y: {}px; width: {side_width}px; height: {row_height}px;",
                            BAND_H + lane * row_height,
                        )
                    },
                );
                self.portrait(ctx, r, p);
                self.fill_row(side, lane, p, selected);
                let capacity =
                    crate::inventory::slots(p.build.as_ref().map(Vec::len), p.items.len(), None);
                self.view.rows[side][lane]
                    .tiles
                    .resize(self.allocated, crate::team_draw::TileView::default());
                for i in 0..self.allocated {
                    let (tile, icon_node) = r.items[i];
                    let visible = i < capacity;
                    self.cache.props_keyed(
                        ctx,
                        tile,
                        1,
                        (visible, i, g.row_height),
                        |(visible, i, h)| {
                            let (x, y) = tile_at(i, h as f32);
                            format!("visible: {visible}; x: {x}px; y: {y}px;")
                        },
                    );
                    self.view.rows[side][lane].tiles[i].shown = visible;
                    if !visible {
                        continue;
                    }
                    let icon = p.items.get(i).and_then(|key| artwork.item_icon(key));
                    let props = icon.as_ref().map_or_else(
                        || "visible: false;".into(),
                        |icon| format!("visible: true; {}", icon.properties()),
                    );
                    self.cache.props(ctx, icon_node, &props);
                    self.view.rows[side][lane].tiles[i].unknown =
                        p.items.get(i).is_some() && icon.is_none();
                }
            }
        }
        // No input-blocking rectangles: battlefield commands pass through Tab.
    }
    /// The first refused write is logged once per panel build.
    fn refused(&mut self, ok: bool, path: &str, log: &Logger) {
        if !ok && !self.failed {
            log.write(&format!("TAB property rejected path={path}"));
            self.failed = true;
        }
    }
}

impl TeamUi {
    /// The two team bands: the name as the game's header writes it, the
    /// logo (the team record's, drawn by the game into the side's image
    /// node) and the series score (`series`).
    fn bands(&mut self, ctx: &mut StableClient<'_>, n: &Nodes, log: &Logger) {
        use mod_api_stable::RecordKindV1;
        let id = self.match_key.map(|(_, id, _)| id);
        if let Some(id) = id.filter(|id| self.teams.as_ref().is_none_or(|t| t.0 != *id)) {
            let mut need = 0;
            let mut teams = Vec::new();
            for kind in [
                RecordKindV1::MatchNormal,
                RecordKindV1::MatchPractice,
                RecordKindV1::MatchSoloRank,
                RecordKindV1::Match,
            ] {
                let Some(json) = usize::try_from(id)
                    .ok()
                    .and_then(|i| ctx.record_get_json(kind, i, ""))
                else {
                    continue;
                };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) else {
                    continue;
                };
                need = v["need_win"].as_u64().unwrap_or(0) as usize;
                for side in ["team1", "team2"] {
                    if let Some(team) = v[side]
                        .as_object()
                        .and_then(|o| o.values().next())
                        .and_then(serde_json::Value::as_u64)
                    {
                        let team = team as usize;
                        if let Some(name) = ctx.team_name(team) {
                            teams.push((team, name));
                        }
                    }
                }
                break;
            }
            log.write(&format!("TAB match={id} need_win={need} teams={teams:?}"));
            self.teams = Some((id, need, teams));
        }
        for side in 0..2 {
            let header = ["blue_info", "red_info"][side];
            let name = ctx
                .ui_text(&format!("ingame.header.{header}.team_name"))
                .unwrap_or_default();
            let (need, team) = match (&self.teams, id) {
                (Some((tid, need, teams)), Some(id)) if *tid == id => (
                    *need,
                    crate::series::team_of(&name, teams.iter().map(|(_, t)| t.as_str()))
                        .and_then(|t| teams.iter().find(|(_, n)| n == t))
                        .map(|(team, _)| *team),
                ),
                _ => (0, None),
            };
            let band = &mut self.view.bands[side];
            band.color = [crate::hud_look::BLUE, crate::hud_look::RED][side];
            band.need = need;
            band.wins = id.map_or(0, |id| crate::series::wins(id, &name));
            if band.name != name {
                band.name = name.clone();
            }
            // The logo: once per match and side's team.
            let logo_node = n.sides[side].logo;
            let wanted = (name.clone(), id.unwrap_or(0));
            if self.logos[side]
                .as_ref()
                .is_none_or(|(l, i, _)| (l, *i) != (&wanted.0, wanted.1))
            {
                let logo = team
                    .and_then(|t| ctx.record_get_json(RecordKindV1::Team, t, "logo"))
                    .and_then(|j| serde_json::from_str::<String>(&j).ok());
                let path = self.cache.path(logo_node).to_owned();
                let ok = logo
                    .as_deref()
                    .is_some_and(|l| ctx.ui_set_team_logo(&path, l));
                log.write(&format!(
                    "TAB logo side={side} team={team:?} logo={logo:?} drawn={ok}"
                ));
                self.logos[side] = Some((wanted.0, wanted.1, ok));
            }
            let shown = self.logos[side].as_ref().is_some_and(|l| l.2);
            self.cache
                .props_keyed(ctx, logo_node, 0, (shown,), vis_source);
        }
    }
    fn spawn(&mut self, ctx: &mut StableClient<'_>, log: &Logger) -> bool {
        let ok = ctx.ui_spawn_source("ingame", &template());
        log.write(&format!(
            "TAB styled panel spawn={ok} exists={}",
            ctx.ui_exists(PATH)
        ));
        if !ok || !ctx.ui_exists(PATH) {
            return false;
        }
        self.cache.clear();
        self.portraits.clear();
        self.logos = [None, None];
        self.layout = None;
        self.allocated = 6;
        self.failed = false;
        true
    }
}
impl crate::prewarm::Prespawn for TeamUi {
    fn built(&self, ctx: &StableClient<'_>) -> bool {
        ctx.ui_exists(PATH)
    }
    /// The template's root shows; it is hidden at once, as with Tab released.
    fn prespawn(&mut self, ctx: &mut StableClient<'_>, log: &Logger) -> bool {
        if !self.spawn(ctx, log) {
            return false;
        }
        let root = self
            .nodes
            .get_or_insert_with(|| Nodes::new(&mut self.cache))
            .root;
        self.cache.props_keyed(ctx, root, 0, (false,), vis_source);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_template_keeps_only_containers_portraits_and_item_icons() {
        let t = template();
        // Root, 2 sides (each with its logo), 10 rows, each with a portrait
        // container and its image and 6 item tiles with their icons: 155
        // nodes (1.6.0: 379).
        let nodes = |kind: &str| t.matches(&format!(":{kind} {{")).count();
        assert_eq!(nodes("empty"), 1 + 2 + 10 * (1 + 1 + 6));
        assert_eq!(nodes("image"), 2 + 10 * (1 + 6));
        assert_eq!(nodes("empty") + nodes("image"), 155);
        assert_eq!(nodes("color") + nodes("label"), 0);
        // The root's first line holds no visibility (the fake tree and the
        // pixel tool read a root's spawn visibility from it).
        assert!(!t.lines().next().unwrap().contains("visible"));
        // Every kept path is still there for the code that writes it.
        for path in ["#side1:", "#lane4:", "#portrait:", "#icon:", "#item5:"] {
            assert!(t.contains(path), "{path}");
        }
        assert_eq!(tile_for_test().matches(":image {").count(), 1);
    }
    fn player(side: usize, lane: usize, alive: bool, respawn: usize) -> Player {
        Player {
            id: side * 5 + lane,
            side,
            lane,
            champion: "harpy".into(),
            alive: Some(alive),
            respawn,
            level: 1,
            gold: 0,
            kda: (0, 0, 0),
            cs: 0,
            items: Vec::new(),
            build: None,
        }
    }
    #[test]
    fn adaptive_item_columns_stay_aligned_without_reducing_icon_size() {
        for count in [4, 5, 6] {
            let g = geometry(count);
            assert_eq!(g.row_height, ROW_H);
            assert_eq!(g.height, BAND_H + 5 * ROW_H);
            let (x, y) = tile_at(count - 1, ROW_H as f32);
            assert!(x + 32 + GAP_GOLD <= gold_x(g.side_width));
            // Tiles centred in the row.
            assert_eq!(y + 32 + y, ROW_H);
        }
        let g = geometry(12);
        assert_eq!(g.columns, 10);
        assert!(g.row_height > ROW_H);
        assert!(g.width < 1920);
        let source = template();
        assert!(!source.contains("Your team"));
        assert!(!source.contains("Opposing team"));
        assert_eq!(source.matches("#logo:image").count(), 2);
    }
    #[test]
    fn cs_has_equal_gaps_and_every_number_fits_its_box() {
        assert_eq!(CS.0 - (KDA.0 + KDA.1), ITEMS_X - (CS.0 + CS.1));
        // K/D/A starts after the portrait's frame (14-62).
        assert!(KDA.0 >= 62 + 8);
        for count in [4, 6] {
            let g = geometry(count);
            assert_eq!(gold_x(g.side_width) + GOLD_W + GOLD_RIGHT, g.side_width);
        }
        let fits = |text: &str, width: usize| {
            crate::pixel_font::width(text, crate::pixel_font::Set::ThinB) <= width as f32
        };
        assert!(fits("12/12/12", KDA.1));
        assert!(fits("999", CS.1));
        assert!(fits("99999", GOLD_W));
        // Option 1 (the author): narrower than the round-6 design's 584.
        assert!(geometry(6).side_width < 584);
    }
    #[test]
    fn missing_build_read_retains_only_same_match_capacity() {
        let team = TeamStatus::default();
        let key = (1, 33, 1);
        let log = crate::test_support::logger("team-capacity");
        assert!(team.needs_sample(key, 1));
        let mut first = player(0, 0, true, 0);
        first.build = Some(vec!["target".into(); 5]);
        team.observe(key, vec![first], &log);
        team.observe(key, vec![player(0, 0, true, 0)], &log);
        assert_eq!(team.snapshot(Some(key))[0].build.as_ref().unwrap().len(), 5);
        let next = (2, 34, 2);
        assert!(team.needs_sample(next, 1));
        team.observe(next, vec![player(0, 0, true, 0)], &log);
        assert!(team.snapshot(Some(next))[0].build.is_none());
    }
    #[test]
    fn dead_identity_survives_absent_entity_and_values_freeze_when_samples_stop() {
        let team = TeamStatus::default();
        let key = (1, 33, 1);
        let log = crate::test_support::logger("team-death");
        assert!(team.needs_sample(key, 1));
        team.observe(key, vec![player(1, 2, true, 0)], &log);
        let mut dead = player(1, 2, false, 121);
        dead.champion.clear();
        team.observe(key, vec![dead], &log);
        team.0.lock().unwrap().at = Some(Instant::now() - Duration::from_secs(2));
        // Samples stopped (pause, nexus explosion): the last values stay.
        let frozen = team.snapshot(Some(key));
        assert_eq!(frozen[0].champion, "harpy");
        assert_eq!(caption(&frozen[0]), "3");
        team.observe(key, vec![player(1, 2, true, 0)], &log);
        assert_eq!(caption(&team.snapshot(Some(key))[0]), "");
    }
    #[test]
    fn sides_lanes_and_new_session_do_not_reuse_old_identity_or_sampling() {
        let team = TeamStatus::default();
        let key = (1, 33, 1);
        let log = crate::test_support::logger("team-session");
        assert!(team.needs_sample(key, 1));
        assert!(!team.needs_sample(key, 1));
        let players = vec![player(1, 0, false, 60), player(0, 0, true, 0)];
        team.observe(key, players.clone(), &log);
        assert!(!team.needs_sample(key, 2));
        assert!(team.needs_sample(key, 6));
        assert!(!team.needs_sample(key, 6));
        assert_eq!(slot(&players, 0, 0).unwrap().id, 0);
        assert_eq!(slot(&players, 1, 0).unwrap().id, 5);
        assert!(team.snapshot(Some((2, 33, 2))).is_empty());
        team.reset_session();
        assert!(team.snapshot(Some(key)).is_empty());
        assert!(team.needs_sample(key, 1));
        let mut new = player(0, 0, false, 60);
        new.champion.clear();
        team.observe(key, vec![new], &log);
        assert!(team.snapshot(Some(key))[0].champion.is_empty());
        let mut ambiguous = players.clone();
        ambiguous.push(player(0, 0, true, 0));
        assert!(slot(&ambiguous, 0, 0).is_none());
    }
}
