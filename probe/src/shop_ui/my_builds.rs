//! The shop's My builds tab (1.7.5-dev3): the yellow last-match card (what
//! the champion held at the end of its last match), then up to six saved
//! builds numbered 1 to 6 (`crate::shop_builds`). Each card shows its items
//! large: click one for details, drag it into the band to queue it there.
//! Load replaces the queue (with Undo); the red × deletes a saved build
//! (with Undo); on the last-match card the bookmark keeps it as a saved
//! build. Save sits in the band, under Clear. Words only in tooltips.
//!
//! 1.7.5-dev4: each saved card shows its two main stats and its wins and
//! losses, and the last-match card W or L. The result is read from the
//! result screen's header (`set_result.win` / `set_result.lose` text keys on
//! each side, seen in the 1.7.5-dev2 result files; side 0 is blue) and goes
//! to the build last loaded in that match (`ShopUi::observe`).
use super::band::{Undo, Undone};
use super::*;
use crate::shop_builds::{self, Saved, MAX};
use mod_api_stable::ClientSceneKindV1;
use std::path::PathBuf;

/// Cards: the last match, then the six saved builds.
const CARDS: usize = 1 + MAX;
/// Items shown on a card (and kept by Save).
pub(super) const ITEMS: usize = 6;
const CARD_W: i32 = GRID_W;
const CARD_H: i32 = 64;
const HEAD_Y: i32 = VIEW_TOP as i32 + 72;
const SAVED_Y: i32 = VIEW_TOP as i32 + 100;
const LOAD_X: i32 = CARD_W - 12 - 36 - 6 - 80;
const SIDE_X: i32 = CARD_W - 12 - 36;
/// How long a saved or loaded card stays marked.
const FLASH: Duration = Duration::from_millis(1500);
fn card_y(c: usize) -> i32 {
    if c == 0 {
        VIEW_TOP as i32
    } else {
        SAVED_Y + (c as i32 - 1) * 72
    }
}
fn item_x(j: usize) -> i32 {
    GRID_X + 70 + j as i32 * 54
}
/// Right edge of a card's stats and record, left of Load.
const META_R: i32 = LOAD_X - 6;
/// A result screen this long after the last controlled frame is another
/// match's (one watched after quitting a played one).
const RESULT_WITHIN: Duration = Duration::from_secs(120);
/// The two stats most of a build's items give (Move Speed only for boots).
fn main_stats(cat: &[shop::Item], items: &[Option<usize>]) -> Vec<usize> {
    let mut counts: Vec<(usize, usize)> = (0..STAT_FILTERS.len())
        .filter(|f| *f != 9)
        .map(|f| {
            let n = items.iter().flatten().filter(|i| has(&cat[**i], f)).count();
            (f, n)
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    counts.sort_by_key(|(f, n)| (std::cmp::Reverse(*n), *f));
    counts.into_iter().take(2).map(|(f, _)| f).collect()
}

/// The rail's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    Recommended,
    #[default]
    All,
    Builds,
}
/// Clicks on My builds (cards by number: 0 is the last match).
#[derive(Clone, Copy, Debug)]
pub(super) enum Click {
    Item(usize, usize),
    Load(usize),
    /// The last match's bookmark (keep), or a saved build's × (delete).
    Side(usize),
    /// Save, in the band.
    Save,
}

/// A catalogue and the position of each enabled item's key in it.
type ItemIndex = (Arc<Vec<shop::Item>>, HashMap<String, usize>);
#[derive(Default)]
pub(super) struct Builds {
    /// builds.json's folder (the log's), looked up once.
    root: Option<Option<PathBuf>>,
    /// The controlled champion, and what it held when last recorded.
    champion: String,
    recorded: Option<(crate::native_timing::MatchKey, Vec<String>)>,
    /// The champion's builds as read, with the store's revision.
    data: Option<(String, u64, shop_builds::Champion)>,
    /// Catalogue position of each item key (enabled items only).
    index: Option<ItemIndex>,
    /// Each card's items this frame (None: not in this game); empty when hidden.
    cards: Vec<Vec<Option<usize>>>,
    /// A card to mark yellow for a moment (saved, already saved, loaded).
    flash: Option<(usize, Instant)>,
    /// Each card's main stats this frame (`STAT_FILTERS` indices).
    stats: Vec<Vec<usize>>,
    /// The match being played: champion, side, last controlled frame.
    playing: Option<(crate::native_timing::MatchKey, String, usize, Instant)>,
    /// The saved build (id) last loaded in a match, or None for the last
    /// match's card: that match's result goes to it.
    loaded: Option<(crate::native_timing::MatchKey, String, Option<u64>)>,
    /// The last match whose result was read.
    credited: Option<crate::native_timing::MatchKey>,
}

/// The tab's nodes, inside the shop window's template.
pub(super) fn template() -> String {
    let mut s = String::new();
    for c in 0..CARDS {
        let y = card_y(c);
        let mut k = rect("bar", (0, 0, 3, CARD_H), "fdee00ff", 1506);
        k.push_str(&rect("num", (12, 9, 46, 46), "1c1a18ff", 1506));
        k.push_str(&label(
            "num_text",
            (12, 9, 46, 46),
            24,
            "",
            true,
            "eeececff",
            "Center",
            1507,
        ));
        k.push_str(&glyph(
            "num_icon",
            "ef_reset",
            (24, 21, 22),
            "1c1a18ff",
            1507,
        ));
        s.push_str(&format!("#bcard{c}:color {{ x: {GRID_X}px; y: {y}px; width: {CARD_W}px; height: {CARD_H}px; color: #~292726ff; ignore_event: true; visible: false; z: 1505;\n{k}}}\n"));
        for j in 0..ITEMS {
            let mut t = rect("frame", (0, 0, 50, 50), "~3e3c3aff", 1507);
            t.push_str(&rect("fill", (1, 1, 48, 48), "161513ff", 1507));
            t.push_str(&art("icon", (1, 1, 48), 1508));
            // Owned already: dimmed (Load skips it).
            t.push_str(&rect("have", (1, 1, 48, 48), "1c1a188c", 1509));
            // Not in this game (an item mod switched off): skipped.
            t.push_str(&glyph("miss", "ef_x", (15, 15, 20), "e34d4dff", 1509));
            s.push_str(&button(
                &format!("bitem{c}_{j}"),
                (item_x(j), y + 7, 50, 50),
                "",
                12,
                1507,
                &t,
            ));
        }
        s.push_str(&button(
            &format!("bload{c}"),
            (GRID_X + LOAD_X, y + 8, 80, 48),
            tr("Load"),
            14,
            1507,
            "",
        ));
        // The record: W or L on the last match, wins–losses on a build.
        s.push_str(&glyph(
            &format!("btro{c}"),
            "ef_trophy",
            (0, y + 36, 14),
            "989694ff",
            1506,
        ));
        s.push_str(&label(
            &format!("brec{c}"),
            (GRID_X + META_R - 48, y + 33, 48, 20),
            13,
            "",
            false,
            "989694ff",
            "Right",
            1506,
        ));
        for slot in 0..2 {
            for (f, icon) in STAT_ICONS.iter().enumerate() {
                s.push_str(&icon.node(
                    &format!("bstat{c}_{slot}_{f}"),
                    (GRID_X + META_R - 36 + slot * 20, y + 12, 16),
                    1506,
                ));
            }
        }
        let mut side = rect("plate", (0, 0, 36, 48), "5a1f1cff", 1507);
        side.push_str(&glyph("x", "ef_x", (9, 15, 18), "ffd9d6ff", 1508));
        side.push_str(&glyph(
            "keep",
            "ef_bookmark_plus",
            (8, 14, 20),
            "cbc9c7ff",
            1508,
        ));
        s.push_str(&button(
            &format!("bside{c}"),
            (GRID_X + SIDE_X, y + 8, 36, 48),
            "",
            12,
            1507,
            &side,
        ));
    }
    s.push_str(&glyph(
        "bhead_icon",
        "ef_bookmark",
        (GRID_X, HEAD_Y + 4, 16),
        "989694ff",
        1505,
    ));
    s.push_str(&label(
        "bhead_count",
        (GRID_X + CARD_W - 200, HEAD_Y, 200, 24),
        14,
        "",
        false,
        "989694ff",
        "Right",
        1505,
    ));
    // No saved build yet: the save glyph pointing down at the band.
    let mut empty = rect("fill", (1, 1, CARD_W - 2, CARD_H - 2), "~1c1a18ff", 1505);
    empty.push_str(&glyph(
        "save",
        "ef_bookmark_plus",
        (CARD_W / 2 - 24, 21, 22),
        "6f6d6bff",
        1506,
    ));
    empty.push_str(&glyph(
        "down",
        "ef_chevron_down",
        (CARD_W / 2 + 4, 21, 22),
        "6f6d6bff",
        1506,
    ));
    s.push_str(&format!("#bempty:color {{ x: {GRID_X}px; y: {SAVED_Y}px; width: {CARD_W}px; height: {CARD_H}px; color: #~3a3836ff; ignore_event: true; visible: false; z: 1505;\n{empty}}}\n"));
    // Text tooltip for the tab's buttons (items have their own).
    s.push_str(&format!("#hint:color {{ x: 0px; y: 0px; width: 200px; height: 32px; color: #~1e1e1df2; rounding: Uniform {{ rounding: 4; }} ignore_event: true; visible: false; z: 1556;\n{}}}\n",
        label("text", (14, 0, 900, 32), 14, "", false, "eeececff", "Left", 1557)));
    s
}
/// The tab's clicks, for `register`.
pub(super) fn events() -> Vec<(String, Event)> {
    let mut v = vec![
        ("tab_builds".to_owned(), Event::Tab(Tab::Builds)),
        ("bsave".to_owned(), Event::Build(Click::Save)),
    ];
    for c in 0..CARDS {
        for j in 0..ITEMS {
            v.push((format!("bitem{c}_{j}"), Event::Build(Click::Item(c, j))));
        }
        v.push((format!("bload{c}"), Event::Build(Click::Load(c))));
        v.push((format!("bside{c}"), Event::Build(Click::Side(c))));
    }
    v
}

impl ShopUi {
    /// Each client frame, open or not: the controlled champion and the items
    /// it holds, for the last-match card and Save. `active` as for `apply`.
    pub fn observe(
        &mut self,
        ctx: &StableClient<'_>,
        snapshot: Option<&crate::player_hud::Snapshot>,
        active: bool,
        side: Option<usize>,
        log: &Logger,
    ) {
        let Some(s) = snapshot.filter(|s| active && !s.champion.is_empty()) else {
            self.read_result(ctx, log);
            return;
        };
        if self.builds.champion != s.champion {
            self.builds.champion = s.champion.clone();
        }
        if let Some(side) = side {
            self.builds.playing = Some((s.key, s.champion.clone(), side, Instant::now()));
        }
        let recorded = self
            .builds
            .recorded
            .as_ref()
            .is_some_and(|(key, items)| *key == s.key && *items == s.items);
        if s.items.is_empty() || recorded {
            return;
        }
        self.builds.recorded = Some((s.key, s.items.clone()));
        let root = self.builds_root(log);
        let key = shop_builds::match_key(s.key);
        let _ = shop_builds::change(root.as_deref(), |store| {
            ((), store.record(&s.champion, &key, s.items.clone()))
        });
    }
    /// On the result screen of the match just played, once: its result on
    /// the last-match record and on the build last loaded in it.
    fn read_result(&mut self, ctx: &StableClient<'_>, log: &Logger) {
        let Some((key, champion, side, at)) = self.builds.playing.clone() else {
            return;
        };
        if self.builds.credited == Some(key)
            || at.elapsed() > RESULT_WITHIN
            || ctx.client_scene_kind() != Some(ClientSceneKindV1::MatchResult)
        {
            return;
        }
        let path = if side == 0 { "blue_state" } else { "red_state" };
        let won = match ctx.ui_text(&format!("main.contents.header.{path}")) {
            Some(t) if t.ends_with("set_result.win") => true,
            Some(t) if t.ends_with("set_result.lose") => false,
            _ => return,
        };
        self.builds.credited = Some(key);
        let build = self
            .builds
            .loaded
            .as_ref()
            .filter(|(k, c, _)| *k == key && *c == champion)
            .and_then(|(_, _, id)| *id);
        let root = self.builds_root(log);
        let stored = shop_builds::match_key(key);
        let _ = shop_builds::change(root.as_deref(), |s| {
            ((), s.result(&champion, &stored, build, won))
        });
        log.write(&format!(
            "SHOP UI result {} for {champion} match {stored} (side {side}); build id {build:?}",
            if won { "won" } else { "lost" }
        ));
    }
    fn builds_root(&mut self, log: &Logger) -> Option<PathBuf> {
        self.builds
            .root
            .get_or_insert_with(|| log.directory())
            .clone()
    }
    /// The champion's builds, read again only after a change.
    fn builds_data(&mut self, log: &Logger) -> shop_builds::Champion {
        let revision = shop_builds::revision();
        if let Some((name, r, data)) = &self.builds.data {
            if *r == revision && *name == self.builds.champion {
                return data.clone();
            }
        }
        let root = self.builds_root(log);
        let data = shop_builds::champion(root.as_deref(), &self.builds.champion);
        self.builds.data = Some((self.builds.champion.clone(), revision, data.clone()));
        data
    }
    /// The item on a card under the cursor (My builds shown).
    pub(super) fn card_item(
        &self,
        ctx: &StableClient<'_>,
        cursor: Option<(f32, f32)>,
    ) -> Option<usize> {
        if self.tab != Tab::Builds {
            return None;
        }
        self.builds.cards.iter().enumerate().find_map(|(c, items)| {
            items.iter().enumerate().find_map(|(j, item)| {
                item.filter(|_| Self::hovered(ctx, &format!("bitem{c}_{j}"), cursor))
            })
        })
    }

    pub(super) fn build_click(&mut self, click: Click, view: &shop::View, log: &Logger) {
        let data = self.builds_data(log);
        match click {
            Click::Item(c, j) => {
                let item = self.builds.cards.get(c).and_then(|l| l.get(j)).copied();
                self.pick(item.flatten());
            }
            Click::Load(c) => self.load_card(c, view, log),
            Click::Side(0) => {
                let current = self.match_key.map(shop_builds::match_key);
                if let Some(last) = data.last_match(current.as_deref()) {
                    self.save_build(last.items.clone(), last.won, log);
                }
            }
            Click::Side(c) => self.delete_build(c, log),
            Click::Save => {
                let items = shop::final_items(&view.cat, &view.live, &view.orders);
                let keys = items
                    .iter()
                    .take(ITEMS)
                    .map(|i| view.cat[*i].key.clone())
                    .collect();
                self.save_build(keys, None, log);
            }
        }
    }
    fn save_build(&mut self, items: Vec<String>, won: Option<bool>, log: &Logger) {
        let champion = self.builds.champion.clone();
        let root = self.builds_root(log);
        let result = if champion.is_empty() {
            Err(())
        } else {
            shop_builds::change(root.as_deref(), |s| {
                let saved = s.save(&champion, items.clone(), won);
                (saved, matches!(saved, Saved::Added(_)))
            })
        };
        match result {
            Ok(Saved::Added(n) | Saved::Already(n)) => {
                crate::ui_sound::window_click();
                let added = matches!(result, Ok(Saved::Added(_)));
                log.write(&format!(
                    "SHOP UI build {n} of {champion} {} {items:?}",
                    if added { "saved" } else { "already saved" }
                ));
                if added {
                    self.say_tone(trf("Saved as build {n}", &[("n", &n)]), GOOD);
                } else {
                    self.say(trf("Already saved as build {n}", &[("n", &n)]));
                }
                self.tab = Tab::Builds;
                self.builds.flash = Some((n, Instant::now()));
            }
            Ok(Saved::Full) => {
                crate::ui_sound::denied();
                self.say_tone(tr("Six builds saved: delete one to save another"), BAD);
            }
            Ok(Saved::Empty) => {
                crate::ui_sound::denied();
                self.say(tr("Nothing to save yet"));
            }
            Err(()) => {
                crate::ui_sound::denied();
                log.write("SHOP UI builds not saved: builds.json could not be read, or the champion is unknown");
                self.say_tone(tr("Builds could not be saved"), BAD);
            }
        }
    }
    fn delete_build(&mut self, c: usize, log: &Logger) {
        let champion = self.builds.champion.clone();
        let root = self.builds_root(log);
        let result = shop_builds::change(root.as_deref(), |s| {
            let before = s.delete(&champion, c - 1);
            let changed = before.is_some();
            (before, changed)
        });
        match result {
            Ok(Some(before)) => {
                crate::ui_sound::window_click();
                log.write(&format!("SHOP UI build {c} of {champion} deleted"));
                self.say(trf("Build {n} deleted", &[("n", &c)]));
                self.undo = Some(Undo {
                    key: self.match_key,
                    what: Undone::Builds(champion, before),
                    at: Instant::now(),
                });
            }
            Ok(None) => {}
            Err(()) => {
                crate::ui_sound::denied();
                self.say_tone(tr("Builds could not be saved"), BAD);
            }
        }
    }
    /// Undo of a delete.
    pub(super) fn restore_builds(
        &mut self,
        champion: &str,
        saved: Vec<shop_builds::Build>,
        log: &Logger,
    ) {
        let root = self.builds_root(log);
        let _ = shop_builds::change(root.as_deref(), |s| {
            s.set_saved(champion, saved);
            ((), true)
        });
    }
    fn load_card(&mut self, c: usize, view: &shop::View, log: &Logger) {
        if !view.manual {
            crate::ui_sound::denied();
            self.say(tr(
                "Manual shopping is off: turn it on in Settings › Advanced › General",
            ));
            return;
        }
        let Some(card) = self.builds.cards.get(c).cloned() else {
            return;
        };
        let items: Vec<usize> = card.iter().flatten().copied().collect();
        let skipped = card.len() - items.len();
        let Some(before) =
            shop::SHOP.replace_queue(&items, |item| self.choices.get(&item).cloned())
        else {
            return;
        };
        crate::ui_sound::window_click();
        let keys: Vec<&str> = items.iter().map(|i| view.cat[*i].key.as_str()).collect();
        log.write(&format!(
            "SHOP UI loaded {} {keys:?} skipped={skipped}",
            if c == 0 {
                "the last match".to_owned()
            } else {
                format!("build {c}")
            }
        ));
        self.band_first = 0;
        self.say(if skipped == 0 {
            tr("Queue replaced").to_owned()
        } else {
            trf("Queue replaced · {count} skipped", &[("count", &skipped)])
        });
        self.builds.flash = (c > 0).then(|| (c, Instant::now()));
        // That match's result goes to this build (none for the last match).
        let id = c
            .checked_sub(1)
            .and_then(|i| self.builds_data(log).saved.get(i).map(|b| b.id));
        self.builds.loaded = self
            .match_key
            .map(|k| (k, self.builds.champion.clone(), id));
        self.undo = Some(Undo {
            key: self.match_key,
            what: Undone::Queue(before),
            at: Instant::now(),
        });
    }

    /// Catalogue position of an enabled item with this key.
    fn find_item(&mut self, view: &shop::View, key: &str) -> Option<usize> {
        if self
            .builds
            .index
            .as_ref()
            .is_none_or(|(cat, _)| !Arc::ptr_eq(cat, &view.cat))
        {
            let index = view
                .cat
                .iter()
                .enumerate()
                .filter(|(_, item)| item.enabled)
                .map(|(i, item)| (item.key.clone(), i))
                .collect();
            self.builds.index = Some((view.cat.clone(), index));
        }
        self.builds.index.as_ref()?.1.get(key).copied()
    }

    /// A card's record (text and colour; None hides it) and main stats.
    fn card_meta(
        &mut self,
        ctx: &mut StableClient<'_>,
        c: usize,
        record: Option<(String, &str)>,
        stats: &[usize],
    ) {
        match record {
            Some((text, color)) => {
                let x = (GRID_X + META_R) as f32 - crate::hud_style::width(&text, 13.) - 18.;
                self.props(
                    ctx,
                    &format!("btro{c}"),
                    format!("visible: true; x: {x:.0}px; color: #{color};"),
                );
                self.props(
                    ctx,
                    &format!("brec{c}"),
                    format!("visible: true; color: #{color};"),
                );
                self.text(ctx, &format!("brec{c}"), &text);
            }
            None => {
                self.visible(ctx, &format!("btro{c}"), false);
                self.visible(ctx, &format!("brec{c}"), false);
            }
        }
        for slot in 0..2 {
            for f in 0..STAT_ICONS.len() {
                let on = stats.get(slot) == Some(&f);
                self.visible(ctx, &format!("bstat{c}_{slot}_{f}"), on);
            }
        }
    }
    /// Tooltip for a card's record or main stats.
    fn meta_hint(
        &self,
        ctx: &StableClient<'_>,
        cursor: Option<(f32, f32)>,
        data: &shop_builds::Champion,
        current: Option<&str>,
    ) -> Option<String> {
        if self.tab != Tab::Builds {
            return None;
        }
        let over = |node: String| Self::hovered(ctx, &node, cursor);
        for c in (0..CARDS).filter(|c| self.builds.cards.get(*c).is_some_and(|l| !l.is_empty())) {
            if over(format!("brec{c}")) || over(format!("btro{c}")) {
                if c > 0 {
                    return Some(tr("Your wins and losses with this build").to_owned());
                }
                let won = data.last_match(current)?.won?;
                return Some(if won { tr("Won") } else { tr("Lost") }.to_owned());
            }
            let stats = self.builds.stats.get(c)?;
            let on = stats
                .iter()
                .enumerate()
                .any(|(slot, f)| over(format!("bstat{c}_{slot}_{f}")));
            if on {
                let names: Vec<&str> = stats.iter().map(|f| tr(STAT_FILTERS[*f].0)).collect();
                return Some(names.join(" · "));
            }
        }
        None
    }
    /// A card's item tiles: owned ticked, items missing from this game marked.
    fn render_card_items(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        c: usize,
        items: &[Option<usize>],
        cursor: Option<(f32, f32)>,
    ) {
        for j in 0..ITEMS {
            let tile = format!("bitem{c}_{j}");
            let Some(item) = items.get(j).copied() else {
                self.visible(ctx, &tile, false);
                continue;
            };
            let hover = Self::hovered(ctx, &tile, cursor);
            let frame = if hover { "eeececff" } else { "~3e3c3aff" };
            self.props(
                ctx,
                &tile,
                format!("visible: true; x: {}px;", item_x(j) + self.rail),
            );
            self.props(ctx, &format!("{tile}.frame"), format!("color: #{frame};"));
            let key = item.map(|i| view.cat[i].key.clone());
            self.icon(ctx, &format!("{tile}.icon"), hud, key.as_deref());
            let owned = item.is_some_and(|i| view.live.owned.contains(&i));
            self.visible(ctx, &format!("{tile}.have"), owned);
            self.visible(ctx, &format!("{tile}.miss"), item.is_none());
        }
    }

    /// A card's Load button and its side button (delete on a saved build,
    /// keep on the last match).
    fn render_card_buttons(
        &mut self,
        ctx: &mut StableClient<'_>,
        parts: &[String; 2],
        last: bool,
        full: bool,
        cursor: Option<(f32, f32)>,
    ) {
        // Load: light, yellow on the last match; hover darkens (100 ms).
        let hover = Self::hovered(ctx, &parts[0], cursor);
        let t = self.motion.tonal(&parts[0], f32::from(hover), 0.1);
        let (from, to) = if last {
            (0xfdee_00ff, 0xcfc3_00ff)
        } else {
            (0xeeec_ecff, 0xb8b6_b5ff)
        };
        let back = hud_motion::color(from, to, t);
        self.props(
            ctx,
            &parts[0],
            format!("visible: true; btn: {{ back_color: #{back}; }} text: {{ color: #393939ff; }}"),
        );
        // Delete (red) on a saved build; keep (bookmark) on the last match.
        let hover = Self::hovered(ctx, &parts[1], cursor);
        let plate = match (last, hover) {
            (true, true) if !full => "~3a3837ff",
            (true, _) => "~292726ff",
            (false, true) => "e34d4dff",
            (false, false) => "5a1f1cff",
        };
        self.props(ctx, &parts[1], "visible: true;".into());
        self.props(
            ctx,
            &format!("{}.plate", parts[1]),
            format!("color: #{plate};"),
        );
        self.visible(ctx, &format!("{}.x", parts[1]), !last);
        let keep = if full { "6f6d6bff" } else { "cbc9c7ff" };
        self.props(
            ctx,
            &format!("{}.keep", parts[1]),
            format!("visible: {last}; color: #{keep};"),
        );
    }

    /// The tab's heading (saved count) and the empty state.
    fn render_head(
        &mut self,
        ctx: &mut StableClient<'_>,
        data: &shop_builds::Champion,
        shown: bool,
    ) {
        self.props(
            ctx,
            "bhead_icon",
            format!("visible: {shown}; x: {}px;", GRID_X + self.rail),
        );
        self.visible(ctx, "bhead_count", shown);
        self.text(ctx, "bhead_count", &format!("{} / {MAX}", data.saved.len()));
        let empty_w = CARD_W - self.rail;
        self.props(
            ctx,
            "bempty",
            format!(
                "visible: {}; x: {}px; width: {empty_w}px;",
                shown && data.saved.is_empty(),
                GRID_X + self.rail
            ),
        );
        self.props(ctx, "bempty.fill", format!("width: {}px;", empty_w - 2));
        self.props(ctx, "bempty.save", format!("x: {}px;", empty_w / 2 - 24));
        self.props(ctx, "bempty.down", format!("x: {}px;", empty_w / 2 + 4));
    }

    /// The text tooltip beside the pointer, kept on screen.
    fn show_hint(
        &mut self,
        ctx: &mut StableClient<'_>,
        hint: Option<String>,
        cursor: Option<(f32, f32)>,
    ) {
        match hint.zip(cursor) {
            Some((text, (cx, cy))) => {
                // Sized for the game's label width; clear of the pointer's
                // right edge (1.7.8-dev4: it covered the first letter).
                let w = crate::hud_style::label_width(&text, 14.).ceil() + 32.;
                let x = if cx + 28. + w > 1910. {
                    cx - 18. - w
                } else {
                    cx + 28.
                };
                let y = if cy + 54. > 1070. { cy - 44. } else { cy + 22. };
                self.props(
                    ctx,
                    "hint",
                    format!(
                        "visible: true; x: {:.0}px; y: {:.0}px; width: {w:.0}px;",
                        x - WINDOW.0,
                        y - WINDOW.1
                    ),
                );
                self.text(ctx, "hint.text", &text);
            }
            None => self.visible(ctx, "hint", false),
        }
    }

    /// The tab (when shown), Save's state in the band, and the text tooltip.
    pub(super) fn render_builds(
        &mut self,
        ctx: &mut StableClient<'_>,
        view: &shop::View,
        hud: &HudUi,
        cursor: Option<(f32, f32)>,
        log: &Logger,
    ) {
        let shown = self.tab == Tab::Builds;
        let data = self.builds_data(log);
        let current = self.match_key.map(shop_builds::match_key);
        let full = data.saved.len() >= MAX;
        let flash = self
            .builds
            .flash
            .filter(|(_, at)| at.elapsed() < FLASH)
            .map(|(n, _)| n);
        let mut lists = vec![data.last_match(current.as_deref()).map(|p| p.items.clone())];
        lists.extend((0..MAX).map(|i| data.saved.get(i).map(|b| b.items.clone())));
        let mut cards = Vec::with_capacity(CARDS);
        let mut stats = Vec::with_capacity(CARDS);
        for (c, list) in lists.into_iter().enumerate() {
            let node = format!("bcard{c}");
            let parts = [format!("bload{c}"), format!("bside{c}")];
            let Some(list) = list.filter(|_| shown) else {
                self.visible(ctx, &node, false);
                for part in &parts {
                    self.visible(ctx, part, false);
                }
                for j in 0..ITEMS {
                    self.visible(ctx, &format!("bitem{c}_{j}"), false);
                }
                self.card_meta(ctx, c, None, &[]);
                cards.push(Vec::new());
                stats.push(Vec::new());
                continue;
            };
            let items: Vec<Option<usize>> = list
                .iter()
                .take(ITEMS)
                .map(|k| self.find_item(view, k))
                .collect();
            let last = c == 0;
            let plate = if last { "2b2817ff" } else { "~292726ff" };
            // Without the filter column a card starts at the window's edge;
            // its right-hand buttons stay where they are.
            self.props(
                ctx,
                &node,
                format!(
                    "visible: true; x: {}px; width: {}px; color: #{plate};",
                    GRID_X + self.rail,
                    CARD_W - self.rail
                ),
            );
            self.visible(ctx, &format!("{node}.bar"), last || flash == Some(c));
            let num = if last { "fdee00ff" } else { "1c1a18ff" };
            self.props(ctx, &format!("{node}.num"), format!("color: #{num};"));
            self.visible(ctx, &format!("{node}.num_icon"), last);
            let n = if last { String::new() } else { c.to_string() };
            self.text(ctx, &format!("{node}.num_text"), &n);
            self.render_card_items(ctx, view, hud, c, &items, cursor);
            self.render_card_buttons(ctx, &parts, last, full, cursor);
            // The record and, on a saved build, its two main stats.
            let (record, main) = if last {
                let won = data.last_match(current.as_deref()).and_then(|p| p.won);
                let record = won.map(|w| {
                    if w {
                        ("W".to_owned(), "fdee00ff")
                    } else {
                        ("L".to_owned(), "989694ff")
                    }
                });
                (record, Vec::new())
            } else {
                let b = &data.saved[c - 1];
                let record = (format!("{}–{}", b.wins, b.losses), "989694ff");
                (Some(record), main_stats(&view.cat, &items))
            };
            self.card_meta(ctx, c, record, &main);
            cards.push(items);
            stats.push(main);
        }
        self.builds.cards = cards;
        self.builds.stats = stats;
        self.render_head(ctx, &data, shown);
        // Save, in the band: dimmed when there is nothing to keep.
        let nothing = self.builds.champion.is_empty()
            || (view.live.owned.is_empty() && view.orders.is_empty());
        let icon = if nothing || full {
            "6f6d6bff"
        } else {
            "cbc9c7ff"
        };
        self.props(ctx, "bsave.icon", format!("color: #{icon};"));
        let over = |node: &str| Self::hovered(ctx, node, cursor);
        let hint = if over("bsave") {
            Some(if nothing {
                tr("Nothing to save yet")
            } else if full {
                tr("Six builds saved: delete one to save another")
            } else {
                tr("Save your owned and queued items as a build")
            })
        } else if !shown {
            None
        } else if !self.builds.cards[0].is_empty() && over("bcard0.num") {
            Some(tr("Your last match with this champion"))
        } else if over("bside0") && !self.builds.cards[0].is_empty() {
            Some(if full {
                tr("Six builds saved: delete one to save another")
            } else {
                tr("Keep as a saved build")
            })
        } else if (1..CARDS).any(|c| !self.builds.cards[c].is_empty() && over(&format!("bside{c}")))
        {
            Some(tr("Delete build"))
        } else if self.builds.cards.iter().enumerate().any(|(c, items)| {
            items
                .iter()
                .enumerate()
                .any(|(j, item)| item.is_none() && over(&format!("bitem{c}_{j}")))
        }) {
            Some(tr("Not in this game · skipped when loaded"))
        } else if data.saved.is_empty() && over("bempty") {
            Some(tr(
                "No saved builds yet: save your plan from the band below",
            ))
        } else {
            None
        };
        let hint = hint
            .map(str::to_owned)
            .or_else(|| self.meta_hint(ctx, cursor, &data, current.as_deref()))
            .or_else(|| self.window_hint(ctx, cursor));
        self.show_hint(ctx, hint, cursor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(stats: &[&str]) -> shop::Item {
        shop::Item {
            key: String::new(),
            tier: 0,
            price: 0,
            category: String::new(),
            icon: String::new(),
            stats: stats.iter().map(|s| (*s).to_owned()).collect(),
            next: Vec::new(),
            enabled: true,
        }
    }
    #[test]
    fn a_card_shows_the_two_stats_most_items_give_without_boots_speed() {
        let cat = vec![
            item(&["attack", "crit_chance"]),
            item(&["attack", "attack_speed_mult"]),
            item(&["move_speed_mult", "attack_speed_mult"]),
            item(&["hp"]),
        ];
        let all = [Some(0), Some(1), Some(2), Some(3), None];
        // Attack Damage (2), Attack Speed (2); Move Speed never counts.
        assert_eq!(main_stats(&cat, &all), [0, 2]);
        assert_eq!(main_stats(&cat, &[Some(3)]), [8]);
        assert!(main_stats(&cat, &[None]).is_empty());
    }
}
