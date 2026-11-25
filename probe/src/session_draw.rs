//! The session strip's draw list (1.6.0-perf-dev3): the buttons' boxes and
//! glyphs, the lane and swap tiles' boxes, the vision group's track,
//! indicator, hover shades and marks, the rules, the Tab key cap, the
//! "Take control" label, the loading hourglass and the swap sweep (B8).
//!
//! `SessionView` holds what those elements show, as their nodes held it
//! (`session_ui.rs` sets a field where it wrote the node). What stays in the
//! tree under the strip's root: the root itself (its anchoring), the lane
//! tiles as containers of their champion portraits, the vision buttons as
//! containers of their eye glyphs (whose ink tweens), and the tooltip
//! (wrapped text). The buttons' clicks are the mod's own hit tests now
//! ([`SessionView::button_at`]).
use crate::draw_list::{anchored, at, Align, DrawList, Rect, TextStyle};
use crate::drawn_glyphs::asset;
use crate::key_cap::KeyText;

/// The pre-match chooser (1.7.7-dev8, design `design/hud/hud-redesign-8.html`):
/// one panel at the bottom centre, its bottom on the island's line (y
/// 1070): five portrait tiles, Start (play glyph and the start key) and
/// Watch, one row of 60 px cells 8 px apart, 12 px from the panel's edge.
/// Its width grows with the start key (`chooser_layout`).
pub const CHOOSER_H: f32 = 84.;
pub const CELL: f32 = 60.;
const CELL_GAP: f32 = 8.;
const PAD: f32 = 12.;
/// The start key's cap: 34 px at F11, wider for a wider key.
const START_CAP: (f32, f32) = (34., 14.);
/// A lane tile's place in the chooser.
pub fn chooser_tile(lane: usize) -> Rect {
    (PAD + (CELL + CELL_GAP) * lane as f32, PAD, CELL, CELL)
}
/// Start's and Watch's places and the chooser's width, for the start key
/// `key` (none while unbound: Start is a plain cell).
pub fn chooser_layout(key: &str) -> (Rect, Rect, f32) {
    let x = PAD + (CELL + CELL_GAP) * 5.;
    let w = if key.is_empty() {
        CELL
    } else {
        48. + start_cap(key) + 10.
    };
    let watch = x + w + CELL_GAP;
    (
        (x, PAD, w, CELL),
        (watch, PAD, CELL, CELL),
        watch + CELL + PAD,
    )
}
fn start_cap(key: &str) -> f32 {
    crate::key_cap::width(key, START_CAP.0, START_CAP.1, "F11")
}
pub const STRIP: (f32, f32) = (656., 56.);
/// The compact row (1.7.7-dev5, design `design/hud/hud-redesign-4.html`
/// Row A without Tab and recall; 40 px since dev6, easier to click): buttons on one panel whose bottom
/// is the island's (screen y 1070; the root's bottom is the screen's).
pub const BUTTON: f32 = 40.;
pub const ROW_Y: f32 = STRIP.1 - 10. - BUTTON;
/// Pause, AI, camera and settings at 0, 34, 68 and 102 (`session_ui`), a
/// divider, then the vision group.
pub const DIVIDER_X: f32 = 4. * BUTTON + 3.;
pub const VISION_X: f32 = 4. * BUTTON + 6.;
pub const VISION_STEP: f32 = BUTTON;
/// The drawn buttons (the glyph buttons and the swap button), in the old
/// template's order.
pub const BUTTONS: [&str; 7] = [
    "primary", "watch", "release", "camera", "settings", "tab", "swap",
];
/// Glyph images the strip's buttons show.
pub const GLYPHS: [&str; 8] = [
    "ef_pause",
    "ef_play",
    "ef_eye",
    "ef_cpu",
    "ef_camera",
    "ef_settings",
    "ef_list",
    "ef_swap",
];
/// A `color_icon_button`'s look: its place, visibility, border, fill and
/// border width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonView {
    pub rect: Rect,
    pub shown: bool,
    pub border: u32,
    pub back: u32,
    pub stroke: f32,
}
/// A button's glyph: which, its size, its place in the button, its ink.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphView {
    pub glyph: u8,
    pub size: f32,
    pub at: (f32, f32),
    pub ink: u32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SessionView {
    /// The root is shown (nothing draws otherwise).
    pub shown: bool,
    /// The root is the pre-match chooser (512 x 80, bottom-centred), not the
    /// strip (656 x 56, bottom-left).
    pub preparing: bool,
    pub loading: bool,
    pub lanes: [ButtonView; 5],
    pub buttons: [ButtonView; 7],
    pub glyphs: [GlyphView; 7],
    /// Each vision button: shown, then its hover shade's colour.
    pub vision: [(bool, u32); 3],
    pub take_label: bool,
    pub tab_key: bool,
    pub rules: bool,
    /// The vision indicator: shown, x.
    pub indicator: (bool, f32),
    /// B8: the sweep's width and colour, when shown.
    pub sweep: Option<(f32, u32)>,
    /// How far down the row is while it slides in (1.7.7-dev5).
    pub slide: f32,
    /// The chooser's width (`chooser_layout`).
    pub chooser_w: f32,
    /// The bindings the strip names (1.6.0-dev4).
    pub keys: SessionKeys,
}
/// The keys the strip's cap, label and tooltips name, as bound now.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionKeys {
    pub start: KeyText,
    pub release: KeyText,
    pub tab: KeyText,
    /// The camera tooltip's two keys (1.6.0-dev5).
    pub camera: KeyText,
    pub follow: KeyText,
    /// "Take control · " and the start key (English, as the template's
    /// label was; never translated).
    pub take: String,
}
impl Default for SessionKeys {
    fn default() -> Self {
        let mut keys = Self {
            start: KeyText::new("start"),
            release: KeyText::new("release"),
            tab: KeyText::new("tab"),
            camera: KeyText::new("camera_toggle"),
            follow: KeyText::new("follow"),
            take: String::new(),
        };
        keys.take_label();
        keys
    }
}
impl SessionKeys {
    /// Follow the bindings in `values` (every frame; text rebuilt on a change).
    pub fn follow(&mut self, values: &crate::settings::Values) {
        let start = self.start.chord();
        self.start.follow(values, "start");
        self.release.follow(values, "release");
        self.tab.follow(values, "tab");
        self.camera.follow(values, "camera_toggle");
        self.follow.follow(values, "follow");
        if self.start.chord() != start {
            self.take_label();
        }
    }
    fn take_label(&mut self) {
        self.take.clear();
        self.take.push_str("Take control");
        if !self.start.text().is_empty() {
            self.take.push_str(" · ");
            self.take.push_str(self.start.text());
        }
    }
    /// The Tab cap's width (30 px at "Tab", wider for a wider key).
    pub fn tab_cap(&self) -> f32 {
        crate::key_cap::width(self.tab.text(), TAB_CAP.0, TAB_CAP.1, "Tab")
    }
    /// The "Take control" label's box: 204 px, or as wide as its text.
    pub fn take_box(&self) -> f32 {
        TAKE_BOX.max(crate::hud_style::width(&self.take, 18.).ceil())
    }
}
/// The row's panel width in a match: to the vision group's end.
pub const STRIP_PANEL_W: f32 = VISION_X + 3. * VISION_STEP + 4.;
/// The Tab cap's width and text size at its default key.
pub const TAB_CAP: (f32, f32) = (30., 13.);
/// The "Take control" label's box width in the AI-phase primary button,
/// which is 52 px wider (the glyph left of it, 4 px right of it).
pub const TAKE_BOX: f32 = 204.;
impl Default for SessionView {
    fn default() -> Self {
        let bg = crate::ui_theme::rgba(0xff);
        let border = crate::ui_theme::tone(0x4b4a49ff);
        let button = |rect| ButtonView {
            rect,
            shown: false,
            border,
            back: bg,
            stroke: 1.,
        };
        Self {
            shown: false,
            preparing: true,
            loading: true,
            lanes: std::array::from_fn(|lane| ButtonView {
                shown: true,
                ..button((80. * lane as f32, 4., 72., 72.))
            }),
            buttons: [button((0., 0., 48., 44.)); 7],
            // The template's glyphs: play, eye, processor, camera, settings,
            // list, swap; 26 px at (11, 9).
            glyphs: [1u8, 2, 3, 4, 5, 6, 7].map(|glyph| GlyphView {
                glyph,
                size: 26.,
                at: (11., 9.),
                ink: 0xeeececff,
            }),
            vision: [(false, 0); 3],
            take_label: false,
            tab_key: true,
            rules: true,
            indicator: (true, VISION_X + 2.),
            sweep: None,
            slide: 0.,
            chooser_w: chooser_layout("F11").2,
            keys: SessionKeys::default(),
        }
    }
}
impl SessionView {
    /// The root's corner on screen.
    pub fn origin(&self, ingame: Option<Rect>) -> (f32, f32) {
        if self.preparing {
            anchored(
                ingame,
                (self.chooser_w, CHOOSER_H),
                (0.5, 1.),
                (0.5, 1.),
                (0., -10.),
            )
        } else {
            anchored(ingame, STRIP, (0., 1.), (0., 1.), (8., self.slide))
        }
    }
    /// A clickable control's place in the root (the vision buttons are
    /// 44 x 44 at their segment).
    fn control(&self, name: &str) -> Option<(Rect, bool)> {
        if let Some(i) = BUTTONS.iter().position(|b| *b == name) {
            let b = &self.buttons[i];
            return Some((b.rect, b.shown));
        }
        if let Some(lane) = name
            .strip_prefix("lane")
            .and_then(|l| l.parse::<usize>().ok())
        {
            let b = self.lanes.get(lane)?;
            return Some((b.rect, b.shown));
        }
        let i = ["vision_own", "vision_other", "vision_all"]
            .iter()
            .position(|v| *v == name)?;
        Some((
            (VISION_X + VISION_STEP * i as f32, ROW_Y, BUTTON, BUTTON),
            self.vision[i].0,
        ))
    }
    /// A control's rectangle on screen, given the root's, while it shows.
    pub fn control_rect(&self, name: &str, root: Option<Rect>) -> Option<Rect> {
        let (rx, ry, rw, rh) = root?;
        let ((x, y, w, h), shown) = self.control(name)?;
        let (sw, sh) = if self.preparing {
            (self.chooser_w, CHOOSER_H)
        } else {
            STRIP
        };
        let (sx, sy) = (rw / sw, rh / sh);
        shown.then_some((rx + x * sx, ry + y * sy, w * sx, h * sy))
    }
    /// The topmost shown control under `cursor`: the old tree's last node
    /// first (it took the click), so the swap button wins over the lane
    /// tiles that unfold from under it.
    pub fn button_at(&self, root: Option<Rect>, cursor: (f32, f32)) -> Option<&'static str> {
        const TREE_ORDER: [&str; 15] = [
            "lane0",
            "lane1",
            "lane2",
            "lane3",
            "lane4",
            "primary",
            "watch",
            "release",
            "camera",
            "settings",
            "tab",
            "vision_own",
            "vision_other",
            "vision_all",
            "swap",
        ];
        TREE_ORDER.iter().rev().copied().find(|name| {
            self.control_rect(name, root).is_some_and(|(x, y, w, h)| {
                cursor.0 >= x && cursor.0 < x + w && cursor.1 >= y && cursor.1 < y + h
            })
        })
    }
}
/// A `color_icon_button`: its border, `stroke` px wide, inside the box, and
/// the fill within it, both with 2 px rounded corners.
fn button(list: &mut DrawList, o: (f32, f32), b: &ButtonView, z: i32) {
    if !b.shown {
        return;
    }
    let (x, y, w, h) = at(o, b.rect);
    let s = b.stroke;
    let inner = (x + s, y + s, w - 2. * s, h - 2. * s);
    if b.back & 0xff == 0xff {
        list.rect((x, y, w, h), z, 2., b.border);
    } else if s > 0. {
        for r in [
            (x, y, w, s),
            (x, y + h - s, w, s),
            (x, y + s, s, h - 2. * s),
            (x + w - s, y + s, s, h - 2. * s),
        ] {
            list.rect(r, z, 0., b.border);
        }
    }
    list.rect(inner, z, (2. - s).max(0.), b.back);
}
fn glyph(list: &mut DrawList, o: (f32, f32), b: &ButtonView, g: &GlyphView) {
    if !b.shown {
        return;
    }
    let name = GLYPHS[g.glyph as usize];
    match asset(name, g.size as u32, g.ink) {
        Some(a) => list.sprite(
            a,
            (o.0 + b.rect.0 + g.at.0, o.1 + b.rect.1 + g.at.1),
            1105,
            false,
        ),
        None => debug_assert!(false, "no baked glyph {name} {} {:08x}", g.size, g.ink),
    }
}
/// The strip's commands for one frame (none while its root is hidden).
pub fn build(v: &SessionView, ingame: Option<Rect>, list: &mut DrawList) {
    list.clear();
    if !v.shown {
        return;
    }
    let o = v.origin(ingame);
    if v.preparing {
        chooser(list, o, v);
        return;
    }
    // The row's panel (1.7.7-dev3): behind the strip's buttons, or the AI
    // phase's Take control button.
    if !v.preparing {
        let width = if v.take_label {
            v.buttons[0].rect.2
        } else {
            STRIP_PANEL_W
        };
        crate::hud_look::slab(list, at(o, (0., ROW_Y, width, BUTTON)), 997);
    }
    for lane in &v.lanes {
        button(list, o, lane, 1102);
    }
    if v.loading {
        if let Some(a) = asset("hourglass", 32, 0xffffffff) {
            list.sprite(a, (o.0 + 240., o.1 + 24.), 1104, false);
        }
    }
    // primary .. tab, then the vision group, then swap (the template's order).
    for k in 0..6 {
        button(list, o, &v.buttons[k], 1102);
        glyph(list, o, &v.buttons[k], &v.glyphs[k]);
    }
    vision(list, o, v);
    button(list, o, &v.buttons[6], 1102);
    glyph(list, o, &v.buttons[6], &v.glyphs[6]);
    if let Some((width, color)) = v.sweep {
        list.rect(at(o, (0., -10., width, 2.)), 1106, 0., color);
    }
    if v.take_label {
        // The primary button is the label's box plus 56 px (it grows with
        // a label wider than 204 px).
        list.text(
            &v.keys.take,
            at(o, (44., ROW_Y, v.buttons[0].rect.2 - 48., BUTTON)),
            1106,
            TextStyle::numeric(18., Align::Start),
            0xeeececff,
        );
    }
    if v.tab_key && !v.keys.tab.text().is_empty() {
        // 6 px inside the Tab button's left edge; a wider cap grows left
        // with the button, its right edge 2 px before the glyph.
        let b = v.buttons[5].rect;
        let cap = at(o, (b.0 + 6., 17., b.2 - 38., 22.));
        list.rect(cap, 1104, 2., 0xeeececff);
        list.text(
            v.keys.tab.text(),
            cap,
            1105,
            TextStyle::numeric(13., Align::Center),
            0x393939ff,
        );
    }
    if v.rules {
        let edge = crate::ui_theme::tone(0x4b4a49ff);
        list.rect(at(o, (DIVIDER_X, ROW_Y + 6., 1., 22.)), 1101, 0., edge);
        list.rect(
            at(o, (VISION_X, ROW_Y, 3. * VISION_STEP, BUTTON)),
            1101,
            0.,
            crate::ui_theme::tone(0x3a3837ff),
        );
    }
    if v.indicator.0 {
        list.rect(
            at(o, (v.indicator.1, ROW_Y + 2., BUTTON - 4., BUTTON - 4.)),
            1102,
            0.,
            0xeeececff,
        );
    }
}
/// The Watch cell's eye: a glyph baked at this size and ink.
const WATCH_EYE: (&str, u32, u32) = ("ef_eye", 26, 0xeeececff);
/// The pre-match chooser (1.7.7-dev8): the panel, the lane tiles (a 2 px
/// frame, the chosen one yellow with a 2 px ring outside it, so the lane's
/// number in the corner stays put), Start and Watch, dimmed while loading.
fn chooser(list: &mut DrawList, o: (f32, f32), v: &SessionView) {
    use crate::hud_look;
    hud_look::slab(list, at(o, (0., 0., v.chooser_w, CHOOSER_H)), 1099);
    for (lane, b) in v.lanes.iter().enumerate() {
        if !b.shown {
            continue;
        }
        let (x, y, w, h) = at(o, b.rect);
        if b.stroke >= 2. {
            list.rect((x - 2., y - 2., w + 4., h + 4.), 1102, 0., hud_look::YELLOW);
        }
        list.rect((x, y, w, h), 1102, 0., b.border);
        list.rect((x + 2., y + 2., w - 4., h - 4.), 1103, 0., b.back);
        // The lane's number (Ctrl + 1..5 picks it), inside the corner.
        let cap = (x + 2., y + 2., 14., 15.);
        list.rect(cap, 1105, 0., hud_look::PAPER);
        list.text_fmt(
            format_args!("{}", lane + 1),
            cap,
            1106,
            TextStyle::medium(12., Align::Center),
            hud_look::INK,
        );
    }
    let key = v.keys.start.text();
    let (start, watch) = (v.buttons[0], v.buttons[1]);
    // Start: shown when ready; dimmed with the hourglass while loading.
    let loading = v.loading;
    if start.shown || loading {
        let (x, y, w, h) = at(o, start.rect);
        list.rect((x, y, w, h), 1102, 0., hud_look::INK);
        let fill = if loading { 0x6f6a14ff } else { start.back };
        list.rect((x + 2., y + 2., w - 4., h - 4.), 1103, 0., fill);
        let glyph_x = if key.is_empty() { (w - 26.) / 2. } else { 14. };
        if loading {
            if let Some(a) = asset("hourglass", 32, 0xffffffff) {
                list.sprite(a, (x + glyph_x - 3., y + (h - 32.) / 2.), 1105, false);
            }
        } else {
            let g = &v.glyphs[0];
            match asset(GLYPHS[g.glyph as usize], g.size as u32, g.ink) {
                Some(a) => list.sprite(a, (x + glyph_x, y + (h - g.size) / 2.), 1105, false),
                None => debug_assert!(false, "no baked start glyph"),
            }
        }
        if !key.is_empty() {
            let cap = (x + 48., y + (h - 22.) / 2., start_cap(key), 22.);
            let (back, ink) = if loading {
                (hud_look::MUTE, 0x393939ff)
            } else {
                (hud_look::PAPER, hud_look::INK)
            };
            list.rect(cap, 1105, 0., back);
            list.text(
                key,
                cap,
                1106,
                TextStyle::medium(START_CAP.1, Align::Center),
                ink,
            );
        }
    }
    if watch.shown || loading {
        let (x, y, w, h) = at(o, watch.rect);
        let border = if loading { 0x3a3837ff } else { watch.border };
        list.rect((x, y, w, h), 1102, 0., border);
        list.rect(
            (x + 2., y + 2., w - 4., h - 4.),
            1103,
            0.,
            hud_look::panel(),
        );
        // The eye exists baked in one ink only (`drawn_glyphs`); while
        // loading a see-through layer dims it (1.7.7-dev9).
        match asset(WATCH_EYE.0, WATCH_EYE.1, WATCH_EYE.2) {
            Some(a) => list.sprite(a, (x + (w - 26.) / 2., y + (h - 26.) / 2.), 1105, false),
            None => debug_assert!(false, "no baked watch eye"),
        }
        if loading {
            list.rect((x + 2., y + 2., w - 4., h - 4.), 1106, 0., 0x1c1a18aa);
        }
    }
}
/// The vision group's hover shades and team marks (its eye glyphs are tree
/// nodes at z 1105).
fn vision(list: &mut DrawList, o: (f32, f32), v: &SessionView) {
    for (i, (shown, hover)) in v.vision.iter().enumerate() {
        if !shown {
            continue;
        }
        let b = (o.0 + VISION_X + VISION_STEP * i as f32, o.1 + ROW_Y);
        list.rect(at(b, (2., 2., BUTTON - 4., BUTTON - 4.)), 1103, 0., *hover);
        if let Some(mark) = [Some(0x53b8e4ff), Some(0xff642eff), None][i] {
            list.rect(at(b, (4., (BUTTON - 18.) / 2., 3., 18.)), 1104, 0., mark);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw_list::Cmd;
    use crate::settings::Chord;
    fn texts(v: &SessionView) -> Vec<(String, Rect)> {
        let mut list = DrawList::default();
        build(v, None, &mut list);
        list.commands()
            .iter()
            .filter_map(|c| match *c {
                Cmd::Text { rect, text, .. } => Some((list.text_of(text).to_owned(), rect)),
                _ => None,
            })
            .collect()
    }
    /// The strip in a match with the Tab button where `session_ui` puts it.
    fn strip(keys: SessionKeys, ai: bool) -> SessionView {
        let mut v = SessionView {
            shown: true,
            preparing: false,
            loading: false,
            take_label: ai,
            ..Default::default()
        };
        let grow = keys.tab_cap() - TAB_CAP.0;
        v.buttons[5].rect = (350. - grow, 6., 68. + grow, 44.);
        v.buttons[0].rect = (0., ROW_Y, keys.take_box() + 48., BUTTON);
        v.keys = keys;
        v
    }
    #[test]
    fn the_tab_cap_grows_left_and_the_take_control_label_names_the_start_key() {
        let o = (8., 1080. - 56.);
        let mut keys = SessionKeys::default();
        assert_eq!(keys.take, "Take control · F11");
        assert_eq!(keys.take_box(), TAKE_BOX);
        let v = strip(keys.clone(), true);
        assert!(texts(&v).contains(&("Tab".into(), at(o, (356., 17., 30., 22.)))));
        assert!(texts(&v).contains(&(
            "Take control · F11".into(),
            at(o, (44., ROW_Y, 204., BUTTON))
        )));
        // Ctrl + Shift + Tab: the cap and its button grow left, the cap's
        // right edge stays 2 px before the glyph.
        let mut values = crate::settings::Values::default();
        values.bind("tab", 0, chord(9, 3));
        values.bind("start", 0, chord(0x7b, 7));
        keys.follow(&values);
        let grow = keys.tab_cap() - TAB_CAP.0;
        assert!(grow > 0.);
        let v = strip(keys.clone(), true);
        let cap = at(o, (356. - grow, 17., 30. + grow, 22.));
        assert!(texts(&v).contains(&("C+S+Tab".into(), cap)));
        assert_eq!(cap.0 + cap.2, o.0 + 386.);
        assert_eq!(keys.take, "Take control · C+S+A+F12");
        // Start unbound: the label loses its key; Tab unbound: no cap.
        values.bind("start", 0, None);
        values.bind("tab", 0, None);
        keys.follow(&values);
        assert_eq!(keys.take, "Take control");
        let v = strip(keys, true);
        assert!(!texts(&v).iter().any(|(t, _)| t.contains("Tab")));
        assert!(texts(&v).iter().any(|(t, _)| t == "Take control"));
    }
    #[test]
    fn a_label_wider_than_its_box_widens_the_primary_button() {
        let keys = SessionKeys {
            take: "Take control · C+S+A+Bksp and some more room".into(),
            ..Default::default()
        };
        assert!(keys.take_box() > TAKE_BOX);
        assert_eq!(
            keys.take_box(),
            crate::hud_style::width(&keys.take, 18.).ceil()
        );
    }
    #[test]
    fn the_chooser_is_one_aligned_row_and_the_chosen_ring_goes_outward() {
        let (start, watch, w) = chooser_layout("F11");
        let cells: Vec<Rect> = (0..5).map(chooser_tile).chain([start, watch]).collect();
        // One top and bottom line, one gap, the same padding on all sides.
        for pair in cells.windows(2) {
            assert_eq!(pair[0].1, pair[1].1);
            assert_eq!(pair[0].3, pair[1].3);
            assert_eq!(pair[1].0 - (pair[0].0 + pair[0].2), CELL_GAP);
        }
        assert_eq!(cells[0].0, PAD);
        assert_eq!(w - (watch.0 + watch.2), PAD);
        assert_eq!(cells[0].1 * 2. + CELL, CHOOSER_H);
        // A wider start key widens Start and the panel.
        let (wide, _, wider) = chooser_layout("C+S+F11");
        assert!(wide.2 > start.2 && wider > w);
        // The chosen tile: a yellow ring outside its 60 px cell; the lane
        // number stays in the same corner as on any tile.
        let mut v = SessionView {
            shown: true,
            preparing: true,
            loading: false,
            ..Default::default()
        };
        for (lane, b) in v.lanes.iter_mut().enumerate() {
            b.rect = chooser_tile(lane);
            b.shown = true;
            b.stroke = if lane == 2 { 2. } else { 1. };
        }
        let mut list = DrawList::default();
        build(&v, None, &mut list);
        let o = v.origin(None);
        let rects: Vec<_> = list
            .commands()
            .iter()
            .filter_map(|c| match *c {
                Cmd::Rect { rect, color, .. } => Some((rect, color)),
                _ => None,
            })
            .collect();
        let t = at(o, chooser_tile(2));
        assert!(rects.contains(&((t.0 - 2., t.1 - 2., t.2 + 4., t.3 + 4.), 0xfdee00ff)));
        assert!(rects.contains(&((t.0 + 2., t.1 + 2., 14., 15.), 0xeeececff)));
    }
    #[test]
    fn every_glyph_the_chooser_draws_is_baked() {
        // dev8 asked for a grey eye that was never baked: Watch drew nothing
        // (seen in game, 2026-11-26).
        assert!(asset(WATCH_EYE.0, WATCH_EYE.1, WATCH_EYE.2).is_some());
        assert!(asset("hourglass", 32, 0xffffffff).is_some());
        assert!(asset("ef_play", 26, 0x1c1a18ff).is_some());
    }
    fn chord(code: u8, mods: u8) -> Option<Chord> {
        Some(Chord { code, mods })
    }
}
