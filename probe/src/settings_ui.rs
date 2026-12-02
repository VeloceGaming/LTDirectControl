//! Native settings window. The schema owns rows; this module owns draft editing and UI lifecycle.
//! Geometry and colours follow the approved HTML preview (the author's design, kept outside git),
//! measured in 1920x1080 coordinates; positions below are relative to the 1360x850 window.
use crate::{
    camera::Rect,
    hud_motion,
    lang::{tr, trf},
    native_timing::{MatchKey, NativeTiming, Phase},
    platform_input::Keys,
    settings::{self, Chord, Control, Values, BINDINGS, OPTIONS, PAGE_SOUND},
    Logger,
};
use mod_api_stable::{StableClient, UiEventKindV1};
use std::{
    sync::{
        atomic::{AtomicI32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
pub(crate) const PATH: &str = "ingame.lt_settings";
mod acquisition_panel;
mod cooldown_panel;
mod emote_panel;
mod volume_row;
pub static SCROLL: AtomicI32 = AtomicI32::new(0);
const NAV_SOUND: usize = 4;
const NAV_EMOTES: usize = 5;
const NAV_ADVANCED: usize = 6;
const PAGE_EMOTES: usize = 7;
/// Choices a select menu can show (the mod language has 18).
const POPUP_MAX: usize = 18;
pub(crate) const PAGES: [(&str, &str, &str); 7] = [
    (
        "Combat & casting",
        "Choose how movement, targeting and ability inputs behave.",
        "ef_swords",
    ),
    (
        "Keybinds",
        "Select a binding, then press a key or mouse combination.",
        "ef_keyboard",
    ),
    (
        "Camera",
        "Adjust how the camera follows and moves around the battlefield.",
        "ef_camera",
    ),
    (
        "Interface",
        "Cursor and battlefield feedback, alongside your existing HUD.",
        "ef_panels",
    ),
    (
        "Sound",
        "Loudness of the mod's own sounds, and which ones play.",
        "ef_volume",
    ),
    (
        "Emotes",
        "Choose emotes and adjust placement, size and timing. Apply saves your choices.",
        "emote_gg",
    ),
    (
        "Advanced",
        "Fine-tune controls, acquisition and diagnostic tools.",
        "ef_settings",
    ),
];
// Scrolling content viewport (window coordinates).
const VIEW_TOP: f32 = 225.;
const VIEW_BOTTOM: f32 = 760.;
pub(crate) const ADVANCED: [&str; 4] = ["General", "Acquisition", "Debug", "Cheats"];
// Internal schema pages: General 4, Debug 5, Acquisition 6, Cheats 8.
const PAGE_CHEATS: usize = 8;
fn active_page(page: usize, advanced: usize) -> usize {
    if page == NAV_ADVANCED {
        [4, 6, 5, PAGE_CHEATS][advanced]
    } else if page == NAV_EMOTES {
        PAGE_EMOTES
    } else if page == NAV_SOUND {
        PAGE_SOUND
    } else {
        page
    }
}
fn view_top(page: usize) -> f32 {
    if (4..=6).contains(&page) || page == PAGE_CHEATS {
        VIEW_TOP + 60.
    } else {
        VIEW_TOP
    }
}
const CONTENT_X: i32 = 273;
const CONTENT_W: i32 = 1042;
const CONTROL_X: i32 = 634; // Row-relative control column (386 px wide).
/// The most colour swatches a row shows (`Control::Swatches`).
const SWATCHES: usize = 6;
const ROWS: usize = 9;
const SECTIONS: usize = 5;
const HEADS: usize = 3;
const NOTCH: f32 = 90.;
pub(crate) const HINT_IDLE: &str =
    "Click a binding to change it. Esc cancels capture; Backspace clears it.";
/// The Sound page's last line (1.7.10).
pub(crate) const SOUND_NOTICE: &str =
    "* Every mod sound also follows the game's own volume settings.";
/// A volume row's slider is narrower, to leave room for its mute button.
const VOLUME_W: f64 = 214.;
pub(crate) const HINT_LISTEN: &str =
    "Listening for a key or mouse combination. Esc cancels; Backspace clears.";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Hint,
    Section(&'static str),
    Head,
    Opt(usize),
    Bind(usize),
    Cursor,
    Acquisition,
    Cooldowns,
    Emotes,
    /// The Sound page's note under its rows.
    Notice,
}
impl Entry {
    fn height(self) -> f32 {
        match self {
            Entry::Hint => 45.,
            Entry::Section(_) => 22.,
            Entry::Head => 29.,
            Entry::Opt(i) => match OPTIONS[i].control {
                Control::Toggle => 56.,
                _ => 84.,
            },
            Entry::Bind(_) => 70.,
            Entry::Cursor => 64.,
            Entry::Notice => 40.,
            Entry::Acquisition => acquisition_panel::HEIGHT as f32,
            Entry::Cooldowns => cooldown_panel::HEIGHT as f32,
            Entry::Emotes => emote_panel::HEIGHT as f32,
        }
    }
    /// Margin below this entry; a following section uses at least 24 px.
    fn after(self) -> f32 {
        match self {
            Entry::Hint | Entry::Section(_) => 12.,
            Entry::Head | Entry::Cursor | Entry::Notice => 0.,
            Entry::Opt(_)
            | Entry::Bind(_)
            | Entry::Acquisition
            | Entry::Cooldowns
            | Entry::Emotes => 6.,
        }
    }
}
/// Page content as (entry, top) in scroll coordinates, plus the content height.
fn layout(page: usize) -> (Vec<(Entry, f32)>, f32) {
    if page == PAGE_EMOTES {
        return (vec![(Entry::Emotes, 0.)], emote_panel::HEIGHT as f32);
    }
    if page == 6 {
        return (
            vec![(Entry::Acquisition, 0.)],
            acquisition_panel::HEIGHT as f32,
        );
    }
    if page == PAGE_CHEATS {
        return (vec![(Entry::Cooldowns, 0.)], cooldown_panel::HEIGHT as f32);
    }
    let mut entries = Vec::new();
    if page == 1 {
        entries.push(Entry::Hint);
        let mut group = "";
        for (i, d) in BINDINGS.iter().enumerate() {
            if d.group != group {
                group = d.group;
                entries.push(Entry::Section(group));
                entries.push(Entry::Head);
            }
            entries.push(Entry::Bind(i));
        }
    } else {
        let mut section = "";
        // A mute is drawn by its volume row.
        let rows = OPTIONS
            .iter()
            .enumerate()
            .filter(|(_, d)| d.page == page && !matches!(d.control, Control::Mute));
        for (i, d) in rows {
            if d.section != section {
                section = d.section;
                entries.push(Entry::Section(section));
            }
            entries.push(Entry::Opt(i));
            if d.key == "cursor_size" {
                entries.push(Entry::Cursor);
            }
        }
        if page == PAGE_SOUND {
            entries.push(Entry::Notice);
        }
    }
    let mut out = Vec::new();
    let mut y = 0.;
    let mut margin: f32 = 0.;
    for (n, e) in entries.into_iter().enumerate() {
        let top = if n == 0 {
            0.
        } else if matches!(e, Entry::Section(_)) {
            y + margin.max(24.)
        } else {
            y + margin
        };
        out.push((e, top));
        y = top + e.height();
        margin = e.after();
    }
    (out, y)
}
fn max_scroll(page: usize) -> f32 {
    if page == 6 || page == PAGE_CHEATS || page == PAGE_EMOTES {
        return 0.;
    }
    // The design keeps 24 px of padding below the last item.
    (layout(page).1 + 24. - (VIEW_BOTTOM - view_top(page))).max(0.)
}

#[derive(Clone)]
enum Event {
    Acquisition(acquisition_panel::Action),
    Cooldowns(cooldown_panel::Action),
    Emote(emote_panel::Action),
    Page(usize),
    Advanced(usize),
    Seg(usize, usize),
    /// A colour swatch (row slot, colour) (1.7.9-dev9).
    Swatch(usize, usize),
    Toggle(usize),
    /// A volume row's mute button (row slot).
    Mute(usize),
    Field(usize),
    Popup(usize),
    Key(usize, usize),
    Apply,
    Cancel,
    Reset,
    Replace,
    Dismiss,
}
#[derive(Default)]
pub struct SettingsUi {
    acquisition: acquisition_panel::Panel,
    cooldowns: cooldown_panel::Panel,
    emotes: emote_panel::Panel,
    open: bool,
    page: usize,
    advanced: usize,
    scroll: f32,
    draft: Values,
    original: Values,
    bound: Option<(MatchKey, u64)>,
    paused_by_me: bool,
    events: Arc<Mutex<Vec<Event>>>,
    capture: Option<(usize, usize)>,
    capture_armed: bool,
    pending: Option<(usize, usize, Chord)>,
    previous: [u64; 4],
    /// Open select menu, by OPTIONS index.
    drop: Option<usize>,
    /// Entry shown in each row slot during the last frame; events resolve through it.
    slots: [Option<Entry>; ROWS],
    cache: crate::ui_writes::PropCache,
    spawn: Option<Instant>,
    registered: bool,
    pointer_down: bool,
    motion: crate::hud_motion::Motion,
    /// The colour field: (option index, its text, the draft colour it shows).
    hex: (Option<usize>, String, u32),
    /// The row slot showing it; scrolling moves the option between slots.
    hex_row: String,
    /// The slider held since the mouse button went down on it (released
    /// with the button, wherever the cursor is), or a press that began
    /// elsewhere and so grabs no slider.
    slide: Option<&'static str>,
    slide_missed: bool,
    // motion: pass
    /// The HUD motion pass (hud_motion_pass.rs); S6 keeps the window's
    /// shown flag and hide time in it (the window had no show moment).
    pass: crate::hud_motion_pass::Pass,
}
/// Slider geometry in design pixels: the thumb's centre travels between
/// half a thumb from each end of the track.
const SLIDER_W: f64 = 270.;
const THUMB_HALF: f64 = 25.;
#[derive(Debug, PartialEq)]
enum HexStep {
    /// First shown, or the draft changed elsewhere (Reset): show the draft.
    Show,
    /// Scrolling moved the option to another row slot, whose own native
    /// field does not hold the text yet: carry the text over.
    Moved,
    Typed,
    Same,
}
impl SettingsUi {
    /// The HUD preview's scene (1.7.8): show navigation page `page` and, on
    /// Advanced, its subpage `advanced`, as the window's own clicks would.
    #[cfg(test)]
    pub(crate) fn preview_page(
        &mut self,
        (page, advanced): (usize, usize),
        timing: &NativeTiming,
        store: &settings::Settings,
        log: &Logger,
    ) {
        self.handle(Event::Page(page), Keys::default(), timing, store, log);
        self.handle(
            Event::Advanced(advanced),
            Keys::default(),
            timing,
            store,
            log,
        );
    }
    pub fn open(
        &mut self,
        timing: &NativeTiming,
        store: &settings::Settings,
        keys: Keys,
        log: &Logger,
    ) {
        let Some(phase @ (Phase::Running | Phase::Paused)) = timing.phase() else {
            return;
        };
        let Some(key) = timing.match_key() else {
            return;
        };
        self.original = store.snapshot();
        self.draft = self.original.clone();
        self.acquisition = acquisition_panel::Panel::new();
        self.cooldowns = cooldown_panel::Panel::new();
        self.emotes = emote_panel::Panel::default();
        self.hex = (None, String::new(), 0);
        self.hex_row.clear();
        self.bound = Some((key, timing.generation()));
        self.paused_by_me = phase == Phase::Running;
        if self.paused_by_me {
            timing.request_action(true);
            if let Some(action) = timing.take_action() {
                timing.apply_action(action, log);
            }
            if timing.phase() != Some(Phase::Paused) {
                self.paused_by_me = false;
                return;
            }
        }
        log.write(&format!(
            "SETTINGS open auto_paused={} page={}",
            self.paused_by_me, self.page
        ));
        self.open = true;
        self.capture = None;
        self.pending = None;
        self.drop = None;
        self.scroll = 0.;
        self.slots = [None; ROWS];
        self.previous = bits(&keys.raw.0);
        crate::ui_state::SETTINGS_OPEN.store(true, Ordering::Relaxed);
    }
    fn close(
        &mut self,
        timing: &NativeTiming,
        store: &settings::Settings,
        apply: bool,
        log: &Logger,
    ) {
        if apply {
            if !self.draft.essential() || self.acquisition.invalid {
                return;
            }
            store.apply(self.draft.clone());
            store.flush(true, log);
        }
        if should_resume(
            self.paused_by_me,
            self.bound,
            timing.match_key().map(|k| (k, timing.generation())),
            timing.phase(),
        ) {
            timing.request_action(true)
        }
        log.write(&format!(
            "SETTINGS close applied={apply} resume={}",
            self.paused_by_me
        ));
        self.open = false;
        self.capture = None;
        self.pending = None;
        self.drop = None;
        crate::ui_state::SETTINGS_OPEN.store(false, Ordering::Relaxed);
    }
    fn props(&mut self, ctx: &mut StableClient<'_>, node: &str, text: String) {
        hud_motion::properties(
            ctx,
            &mut self.cache,
            &format!("{PATH}.window.{node}"),
            &text,
        );
    }
    fn text(&mut self, ctx: &mut StableClient<'_>, node: &str, text: &str) {
        // Raw text keeps real line breaks; source-escaped "\n" would render literally.
        self.cache
            .text_at(ctx, &format!("{PATH}.window.{node}"), text);
    }
    fn visible(&mut self, ctx: &mut StableClient<'_>, node: &str, on: bool) {
        self.props(ctx, node, format!("visible: {on};"));
    }
    fn hovered(&self, ctx: &StableClient<'_>, node: &str, cursor: Option<(f32, f32)>) -> bool {
        cursor.is_some_and(|p| {
            ctx.ui_node_rect(&format!("{PATH}.window.{node}"))
                .is_some_and(|(x, y, w, h)| Rect { x, y, w, h }.contains(p))
        })
    }
    fn tone(&mut self, key: &str, hover: bool, colors: (u32, u32, u32)) -> u32 {
        let h = self
            .motion
            .tonal(&format!("h_{key}"), f32::from(hover), 0.1);
        let p = self.motion.tonal(
            &format!("p_{key}"),
            f32::from(hover && self.pointer_down),
            0.083,
        );
        let c =
            u32::from_str_radix(&hud_motion::color(colors.0, colors.1, h), 16).unwrap_or(colors.0);
        u32::from_str_radix(&hud_motion::color(c, colors.2, p), 16).unwrap_or(c)
    }
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        ctx: &mut StableClient<'_>,
        node: &str,
        on: bool,
        cursor: Option<(f32, f32)>,
        colors: (u32, u32, u32),
        border: (u32, u32),
        text: u32,
    ) {
        let hover = on && self.hovered(ctx, node, cursor);
        let back = self.tone(node, hover, colors);
        self.props(ctx,node,format!("visible: true; ignore_event: {}; btn: {{ back_color: #{back:08x}; color: #{:08x}; stroke: {}; }} text: {{ color: #{text:08x}; }}",!on,border.0,border.1));
    }
    fn capture(&mut self, keys: Keys) {
        let Some((index, slot)) = self.capture else {
            return;
        };
        if !keys.focused {
            self.capture_armed = false;
            return;
        }
        let raw = keys.raw.0;
        let nonmod = |i: usize| !matches!(i,0x10..=0x12|0xa0..=0xa5);
        if !self.capture_armed {
            if !(1..256).any(|i| nonmod(i) && raw[i]) {
                self.capture_armed = true;
            }
            return;
        }
        let edge = (1..256).find(|&i| nonmod(i) && raw[i] && !bit(self.previous, i));
        let code = edge.or_else(|| {
            [0x10, 0x11, 0x12]
                .into_iter()
                .find(|&i| !raw[i] && bit(self.previous, i))
        });
        if let Some(code) = code {
            if code == 0x1b {
                self.capture = None;
                return;
            }
            if code == 8 {
                self.draft.bind(BINDINGS[index].key, slot, None);
                self.capture = None;
                return;
            }
            let chord = Chord {
                code: code as u8,
                mods: if matches!(code, 0x10..=0x12) {
                    0
                } else {
                    settings::modifiers(&raw)
                },
            };
            if self
                .draft
                .conflicts(chord, BINDINGS[index].key, slot)
                .is_empty()
            {
                self.draft.bind(BINDINGS[index].key, slot, Some(chord));
            } else {
                self.pending = Some((index, slot, chord));
            }
            self.capture = None;
        }
    }
    fn handle(
        &mut self,
        event: Event,
        keys: Keys,
        timing: &NativeTiming,
        store: &settings::Settings,
        log: &Logger,
    ) {
        if self.pending.is_some()
            && !matches!(event, Event::Replace | Event::Dismiss | Event::Cancel)
        {
            return;
        }
        if self.capture.is_some() && !matches!(event, Event::Cancel) {
            return;
        }
        match event {
            Event::Emote(action) => {
                if self.page == NAV_EMOTES {
                    self.emotes.handle(action, &mut self.draft);
                }
            }
            Event::Acquisition(action) => {
                if active_page(self.page, self.advanced) == 6 {
                    self.acquisition.handle(action, &mut self.draft);
                }
            }
            Event::Cooldowns(action) => {
                if active_page(self.page, self.advanced) == PAGE_CHEATS {
                    self.cooldowns.handle(action, &mut self.draft);
                }
            }
            Event::Page(p) => {
                self.page = p;
                self.motion.reset();
                self.acquisition.hide();
                self.emotes.hide();
                self.scroll = 0.;
                self.drop = None;
                self.slots = [None; ROWS];
                self.cooldowns.hide();
            }
            Event::Advanced(p) => {
                if self.page == NAV_ADVANCED && p < ADVANCED.len() {
                    self.advanced = p;
                    self.scroll = 0.;
                    self.motion.reset();
                    self.drop = None;
                    self.slots = [None; ROWS];
                    self.acquisition.hide();
                    self.cooldowns.hide();
                    log.write(&format!("SETTINGS advanced_subpage={}", ADVANCED[p]));
                }
            }
            Event::Seg(slot, choice) => {
                if let Some(Entry::Opt(i)) = self.slots[slot] {
                    if let Control::Choice(values @ [_, _]) = OPTIONS[i].control {
                        let key = OPTIONS[i].key;
                        // An Off/On choice sounds as a switch when it changes.
                        if values == ["Off", "On"] && self.draft.number(key) != choice as f64 {
                            crate::ui_sound::switch(choice == 1);
                        }
                        self.draft.set(key, choice as f64);
                    }
                }
                self.drop = None;
            }
            Event::Swatch(slot, choice) => {
                if let Some(Entry::Opt(i)) = self.slots[slot] {
                    if matches!(OPTIONS[i].control, Control::Swatches(v) if choice < v.len()) {
                        self.draft.set(OPTIONS[i].key, choice as f64);
                    }
                }
                self.drop = None;
            }
            Event::Toggle(slot) => {
                if let Some(Entry::Opt(i)) = self.slots[slot] {
                    if matches!(OPTIONS[i].control, Control::Toggle) {
                        let key = OPTIONS[i].key;
                        let on = self.draft.number(key) == 0.;
                        self.draft.set(key, f64::from(u8::from(on)));
                        crate::ui_sound::switch(on);
                    }
                }
                self.drop = None;
            }
            Event::Mute(slot) => {
                if let Some(Entry::Opt(i)) = self.slots[slot] {
                    if let Control::Volume(mute) = OPTIONS[i].control {
                        let muted = self.draft.number(mute) == 0.;
                        self.draft.set(mute, f64::from(u8::from(muted)));
                        crate::ui_sound::switch(!muted);
                    }
                }
                self.drop = None;
            }
            Event::Field(slot) => {
                let entry = self.slots[slot];
                if let Some(Entry::Opt(i)) = entry {
                    self.drop = if self.drop == Some(i) { None } else { Some(i) };
                }
                log.write(&format!(
                    "SETTINGS select field click slot={slot} entry={entry:?} open={:?}",
                    self.drop.map(|i| OPTIONS[i].key)
                ));
            }
            Event::Popup(choice) => {
                if let Some(i) = self.drop.take() {
                    self.draft.set(OPTIONS[i].key, choice as f64);
                }
            }
            Event::Key(slot, j) => {
                if let Some(Entry::Bind(index)) = self.slots[slot] {
                    self.capture = Some((index, j));
                    self.capture_armed = false;
                    self.previous = bits(&keys.raw.0);
                    self.drop = None;
                }
            }
            Event::Reset => {
                self.draft.reset_page(active_page(self.page, self.advanced));
                if active_page(self.page, self.advanced) == 6 {
                    self.acquisition.reset_all();
                }
                if active_page(self.page, self.advanced) == PAGE_CHEATS {
                    self.cooldowns.reset_all();
                }
                self.drop = None;
            }
            Event::Apply => self.close(timing, store, true, log),
            Event::Cancel => self.close(timing, store, false, log),
            Event::Replace => {
                if let Some((index, slot, chord)) = self.pending.take() {
                    for (key, i) in self.draft.conflicts(chord, BINDINGS[index].key, slot) {
                        self.draft.bind(key, i, None);
                    }
                    self.draft.bind(BINDINGS[index].key, slot, Some(chord));
                }
            }
            Event::Dismiss => self.pending = None,
        }
    }
    fn register(&mut self, ctx: &mut StableClient<'_>) {
        let mut items = vec![
            ("close".to_string(), Event::Cancel),
            ("cancel".into(), Event::Cancel),
            ("apply".into(), Event::Apply),
            ("reset".into(), Event::Reset),
            ("replace".into(), Event::Replace),
            ("dismiss".into(), Event::Dismiss),
        ];
        for i in 0..PAGES.len() {
            items.push((format!("nav{i}"), Event::Page(i)));
        }
        for i in 0..ROWS {
            for j in 0..2 {
                items.push((format!("row{i}.seg{j}"), Event::Seg(i, j)));
                items.push((format!("row{i}.key{j}"), Event::Key(i, j)));
            }
            items.push((format!("row{i}.check_hit"), Event::Toggle(i)));
            items.push((format!("row{i}.mute"), Event::Mute(i)));
            for j in 0..SWATCHES {
                items.push((format!("row{i}.sw{j}"), Event::Swatch(i, j)));
            }
            items.push((format!("row{i}.field"), Event::Field(i)));
        }
        for k in 0..POPUP_MAX {
            items.push((format!("popup.opt{k}"), Event::Popup(k)));
        }
        for i in 0..ADVANCED.len() {
            items.push((format!("advanced_nav.sub{i}"), Event::Advanced(i)));
        }
        items.extend(acquisition_panel::events());
        items.extend(cooldown_panel::events());
        items.extend(emote_panel::events());
        for (node, event) in items {
            let queue = self.events.clone();
            let click_path = format!("{PATH}.window.{node}");
            ctx.ui_register_path_events(&click_path.clone(), move |ctx| {
                if ctx
                    .ui_current_event()
                    .is_some_and(|e| e.kind == Some(UiEventKindV1::Click))
                    && crate::ui_click::once(&click_path)
                {
                    if let Ok(mut q) = queue.lock() {
                        q.push(event.clone());
                    }
                }
            });
        }
    }
    pub fn apply(
        &mut self,
        ctx: &mut StableClient<'_>,
        timing: &NativeTiming,
        store: &settings::Settings,
        keys: Keys,
        log: &Logger,
    ) -> Vec<Rect> {
        if self.open
            && (self.bound != timing.match_key().map(|k| (k, timing.generation()))
                || !matches!(timing.phase(), Some(Phase::Running | Phase::Paused)))
        {
            self.close(timing, store, false, log);
        }
        let full = vec![Rect {
            x: 0.,
            y: 0.,
            w: 1920.,
            h: 1080.,
        }];
        // motion: pass
        self.pass.frame();
        // motion: S6
        let s6 = crate::hud_motion_pass::s6_window_entrance(&mut self.pass, self.open, 1360.);
        if !self.open {
            // Write only on a change (this runs every frame).
            crate::ui_root::hide(ctx, PATH);
            return Vec::new();
        }
        if !ctx.ui_exists(PATH) {
            if self
                .spawn
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            {
                return full;
            }
            self.spawn = Some(Instant::now());
            if !self.spawn_window(ctx) {
                self.close(timing, store, false, log);
                log.write("SETTINGS window spawn failed; pause ownership restored");
                return Vec::new();
            }
        }
        if !self.registered {
            self.registered = true;
            self.register(ctx);
        }
        crate::ui_root::show(ctx, PATH);
        // motion: S6
        crate::hud_motion_pass::write(ctx, &mut self.cache, &format!("{PATH}.window"), s6);
        if active_page(self.page, self.advanced) == 6 {
            self.acquisition.sync(ctx, &mut self.draft);
        }
        if active_page(self.page, self.advanced) == PAGE_CHEATS {
            self.cooldowns.sync(ctx);
        }
        let capturing = self.capture.is_some();
        self.capture(keys);
        let queued = self
            .events
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        for event in queued {
            self.handle(event, keys, timing, store, log);
        }
        if !capturing && keys.escape && !bit(self.previous, 0x1b) {
            if self.pending.is_some() {
                self.pending = None;
            } else if self.drop.is_some() {
                self.drop = None;
            } else {
                self.close(timing, store, false, log);
            }
        }
        self.previous = bits(&keys.raw.0);
        if !self.open {
            ctx.ui_set_visible(PATH, false);
            return Vec::new();
        }
        let notches = SCROLL.swap(0, Ordering::Relaxed);
        if notches != 0 && self.capture.is_none() && self.pending.is_none() {
            if active_page(self.page, self.advanced) == 6 {
                if self.hovered(ctx, "acquisition.grid_hit", keys.cursor) {
                    self.acquisition.scroll(notches);
                }
            } else if active_page(self.page, self.advanced) == PAGE_CHEATS {
                if self.hovered(ctx, "cooldowns.grid_hit", keys.cursor) {
                    self.cooldowns.scroll(notches);
                }
            } else {
                self.scroll = (self.scroll - notches as f32 * NOTCH)
                    .clamp(0., max_scroll(active_page(self.page, self.advanced)));
            }
            self.drop = None;
        }
        self.scroll = self
            .scroll
            .clamp(0., max_scroll(active_page(self.page, self.advanced)));
        self.pointer_down = keys.focused && keys.raw.0[1];
        let cursor = keys.cursor.filter(|_| keys.focused);
        self.render_frame(ctx, cursor);
        self.render_content(ctx, cursor, keys);
        self.render_popup(ctx, cursor, log);
        self.render_conflict(ctx, cursor);
        full
    }
}
fn should_resume(
    paused_by_me: bool,
    bound: Option<(MatchKey, u64)>,
    current: Option<(MatchKey, u64)>,
    phase: Option<Phase>,
) -> bool {
    paused_by_me && bound.is_some() && bound == current && phase == Some(Phase::Paused)
}
fn bits(raw: &[bool; 256]) -> [u64; 4] {
    std::array::from_fn(|word| (0..64).fold(0, |b, i| b | (u64::from(raw[word * 64 + i]) << i)))
}
fn bit(bits: [u64; 4], i: usize) -> bool {
    bits[i / 64] & (1u64 << (i % 64)) != 0
}
impl SettingsUi {
    /// Build the window (hidden, as its template is); its clicks register
    /// on the first opening.
    fn spawn_window(&mut self, ctx: &mut StableClient<'_>) -> bool {
        self.cache.clear();
        self.registered = false;
        ctx.ui_spawn_source("ingame", &crate::ui_theme::themed(&template())) && ctx.ui_exists(PATH)
    }
}
impl crate::prewarm::Prespawn for SettingsUi {
    fn built(&self, ctx: &StableClient<'_>) -> bool {
        ctx.ui_exists(PATH)
    }
    fn prespawn(&mut self, ctx: &mut StableClient<'_>, log: &Logger) -> bool {
        let ok = self.spawn_window(ctx);
        log.write(&format!("SETTINGS window spawned ahead ok={ok}"));
        ok
    }
}

mod render;
mod row;
mod template;
use row::panel_slider_node;
#[cfg(test)]
use row::{hex_step, slide_ratio_in, thumb_x_in};
use template::{button, image, json, label, raised_button, rect, template};

#[cfg(test)]
mod tests;
