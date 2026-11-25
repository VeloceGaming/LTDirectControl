//! Advanced > Cheats: the cooldown cheat (`crate::cheats`). The same fixed
//! body as Acquisition: the champion grid on the left, the value for all
//! champions and the URF switch at the top right, the chosen champion's own
//! value below. Edits stay in the draft until Apply.
use super::acquisition_panel::{
    edit, edit_plate, field_text, last_row, CELLS, COLS, GRID_W, GRID_Y, PITCH, ROWS,
};
use super::*;
use crate::acquisition;
use crate::cheats;
pub(super) const HEIGHT: i32 = 475;
/// A percentage slider row: − button, track, + button, value.
const SLIDER_W: i32 = 270;
#[derive(Clone, Copy)]
pub(super) enum Action {
    Select(usize),
    Up,
    Down,
    Everyone,
    GlobalStep(i8),
    Step(i8),
    UseGlobal,
    Custom,
    Reset,
}
#[derive(Default)]
pub(super) struct Panel {
    name: String,
    query: String,
    offset: usize,
    slots: Vec<String>,
    faces: Vec<String>,
    reset: bool,
    visible: bool,
}
pub(super) fn events() -> Vec<(String, Event)> {
    let mut items: Vec<_> = [
        ("up", Action::Up),
        ("down", Action::Down),
        ("everyone", Action::Everyone),
        ("global_minus", Action::GlobalStep(-1)),
        ("global_plus", Action::GlobalStep(1)),
        ("minus", Action::Step(-1)),
        ("plus", Action::Step(1)),
        ("use_global", Action::UseGlobal),
        ("custom", Action::Custom),
        ("reset", Action::Reset),
    ]
    .into_iter()
    .map(|(n, a)| (format!("cooldowns.{n}"), Event::Cooldowns(a)))
    .collect();
    items.extend((0..CELLS).map(|i| {
        (
            format!("cooldowns.cell{i}"),
            Event::Cooldowns(Action::Select(i)),
        )
    }));
    items
}
/// A slider row's nodes at `y`: `{prefix}minus`, `{prefix}slider`,
/// `{prefix}plus` and `{prefix}value`.
fn slider_row(prefix: &str, y: i32) -> String {
    let mut s = raised_button(
        &format!("{prefix}minus"),
        (604, y, 36, 32),
        2,
        "−",
        20,
        2005,
        "",
    );
    s.push_str(&panel_slider_node(
        &format!("{prefix}slider"),
        (650, y + 1, SLIDER_W),
    ));
    s.push_str(&raised_button(
        &format!("{prefix}plus"),
        (930, y, 36, 32),
        2,
        "+",
        20,
        2005,
        "",
    ));
    s.push_str(&label(
        &format!("{prefix}value"),
        (972, y, 46, 32),
        18,
        "",
        true,
        "eeececff",
        "Right",
        2009,
    ));
    s
}
pub(super) fn template() -> String {
    let bg = crate::ui_theme::hex(0xff);
    let mut s = format!("#cooldowns:color {{ x: {CONTENT_X}px; y: 0px; width: {CONTENT_W}px; height: {HEIGHT}px; color: #{bg}; ignore_event: true; visible: false; z: 2003;");
    for (name, at, size, copy, bold, color) in [
        (
            "search_label",
            (0, 0, 540, 26),
            17,
            tr("Find champion"),
            true,
            "eeececff",
        ),
        (
            "search_hint",
            (0, 82, 540, 22),
            13,
            tr("Search localized name, English name or internal ID"),
            false,
            "989694ff",
        ),
        (
            "shared_heading",
            (604, 0, 414, 24),
            16,
            tr("Cooldown reduction · all champions"),
            true,
            "eeececff",
        ),
        ("urf", (604, 114, 414, 38), 13, "", false, "989694ff"),
        ("count", (0, 439, 400, 28), 14, "", false, "989694ff"),
        ("champion", (604, 168, 300, 28), 21, "", true, "ffffffff"),
        ("id", (604, 198, 300, 22), 13, "", false, "989694ff"),
        ("effective", (604, 330, 414, 26), 19, "", true, "fdee00ff"),
        ("note", (604, 364, 414, 104), 13, "", false, "989694ff"),
    ] {
        s.push_str(&label(name, at, size, copy, bold, color, "Left", 2009));
    }
    s.push_str(&edit(
        "search",
        (0, 32, GRID_W, 44),
        tr("Type a champion name…"),
    ));
    s.push_str(&rect("divider", (574, 0, 1, 470), "~4b4a49ff", 2004));
    s.push_str("#grid_hit:color { x: 0px; y: 112px; width: 540px; height: 314px; color: #00000000; ignore_event: true; z: 2003; }");
    for i in 0..CELLS {
        let x = (i % COLS) as i32 * PITCH;
        let y = GRID_Y + (i / COLS) as i32 * PITCH;
        let children = "#face:image { x: 29px; y: 29px; pivot_x: 0.5; pivot_y: 0.5; width: 52px; height: 52px; ignore_event: true; z: 2008; }";
        s.push_str(&button(
            &format!("cell{i}"),
            (x, y, 58, 58),
            2,
            "",
            14,
            2006,
            children,
        ));
    }
    for (name, at, round, copy, size) in [
        ("up", (440, 438, 44, 30), 2, "‹", 23),
        ("down", (496, 438, 44, 30), 2, "›", 23),
        (
            "everyone",
            (604, 72, 414, 38),
            20,
            tr("Everyone in the match"),
            17,
        ),
        ("use_global", (604, 232, 202, 40), 20, tr("Global"), 18),
        ("custom", (816, 232, 202, 40), 20, tr("Custom"), 18),
        ("reset", (914, 192, 104, 28), 2, tr("Reset"), 15),
    ] {
        s.push_str(&raised_button(name, at, round, copy, size, 2005, ""));
    }
    s.push_str(&slider_row("global_", 32));
    s.push_str(&rect("shared_line", (604, 156, 414, 1), "~4b4a49ff", 2004));
    s.push_str(&slider_row("", 286));
    s.push_str("}\n");
    s
}
impl Panel {
    pub fn hide(&mut self) {
        self.visible = false;
    }
    pub fn new() -> Self {
        let name = acquisition::controlled().unwrap_or_default();
        let rows = acquisition::champions();
        let offset = rows
            .iter()
            .position(|r| r.name == name)
            .map(|i| (i / COLS).min(last_row(rows.len())))
            .unwrap_or(0);
        Self {
            name,
            offset,
            reset: true,
            ..Self::default()
        }
    }
    pub fn reset_all(&mut self) {
        self.reset = true;
    }
    fn rows(&self) -> Vec<acquisition::Champion> {
        acquisition::champions()
            .into_iter()
            .filter(|c| acquisition::matches(c, &self.query))
            .collect()
    }
    fn ensure_name(&mut self) {
        let rows = self.rows();
        self.offset = self.offset.min(last_row(rows.len()));
        if !rows.iter().any(|c| c.name == self.name) {
            self.name = rows.first().map(|c| c.name.clone()).unwrap_or_default();
        }
    }
    pub fn scroll(&mut self, notches: i32) {
        self.offset = (self.offset as i64 - i64::from(notches))
            .clamp(0, last_row(self.rows().len()) as i64) as usize;
    }
    pub fn handle(&mut self, action: Action, draft: &mut Values) {
        if !self.visible {
            return;
        }
        // Select through last frame's slot map, not the newly filtered list.
        match action {
            Action::Select(i) => {
                if let Some(name) = self.slots.get(i).filter(|n| !n.is_empty()) {
                    self.name = name.clone();
                }
                return;
            }
            Action::Up | Action::Down => {
                self.scroll(if matches!(action, Action::Up) { 1 } else { -1 });
                return;
            }
            Action::Everyone => {
                let on = cheats::everyone(draft);
                draft.set(cheats::EVERYONE_KEY, if on { 0. } else { 1. });
                return;
            }
            Action::GlobalStep(d) => {
                let n = draft.number(cheats::GLOBAL_KEY) + f64::from(d);
                draft.set(cheats::GLOBAL_KEY, n.clamp(0., cheats::MAX_PERCENT));
                return;
            }
            _ => {}
        }
        self.ensure_name();
        if self.name.is_empty() {
            return;
        }
        match action {
            Action::UseGlobal | Action::Reset => cheats::set_custom(draft, &self.name, None),
            Action::Custom if cheats::custom(draft, &self.name).is_none() => {
                let n = cheats::percent(draft, &self.name);
                cheats::set_custom(draft, &self.name, Some(n));
            }
            Action::Step(d) => {
                if let Some(n) = cheats::custom(draft, &self.name) {
                    let n = (n + f64::from(d)).clamp(0., cheats::MAX_PERCENT);
                    cheats::set_custom(draft, &self.name, Some(n));
                }
            }
            _ => {}
        }
    }
    pub fn sync(&mut self, ctx: &StableClient<'_>) {
        if !self.visible {
            return;
        }
        if let Some(q) = ctx.ui_text_edit_text(&format!("{PATH}.window.cooldowns.search")) {
            if q != self.query {
                self.query = q;
                self.offset = 0;
                self.ensure_name();
            }
        }
    }
    fn render_portrait(
        &mut self,
        ui: &mut SettingsUi,
        ctx: &mut StableClient<'_>,
        i: usize,
        name: &str,
        cursor: Option<(f32, f32)>,
    ) {
        let node = format!("cooldowns.cell{i}");
        if name.is_empty() {
            ui.props(ctx, &node, "visible: false; ignore_event: true;".into());
            ui.visible(ctx, &format!("{node}.face"), false);
            ui.text(ctx, &format!("{node}.text"), "");
            self.slots[i].clear();
            self.faces[i].clear();
            return;
        }
        let selected = name == self.name;
        // A champion with its own value shows a yellow frame even when not
        // selected (thinner), so the overrides are easy to find.
        let own = cheats::custom(&ui.draft, name).is_some();
        ui.paint(
            ctx,
            &node,
            true,
            cursor,
            (
                crate::ui_theme::tone(0x292726ff),
                crate::ui_theme::tone(0x5b5958ff),
                crate::ui_theme::tone(0x4b4a49ff),
            ),
            (
                if selected || own {
                    0xfdee00ff
                } else {
                    crate::ui_theme::tone(0x6d6c6aff)
                },
                if selected { 2 } else { 1 },
            ),
            0xeeececff,
        );
        if self.faces[i] != name {
            let ok =
                ctx.ui_set_champion_icon(&format!("{PATH}.window.{node}.face"), name, 52., 52., 2.);
            ui.visible(ctx, &format!("{node}.face"), ok);
            ui.text(ctx, &format!("{node}.text"), if ok { "" } else { "?" });
            self.faces[i] = name.into();
        }
        self.slots[i] = name.into();
    }
    /// One slider row: follows a drag while the left button is held on it,
    /// else shows `value`. Returns the dragged value, if any.
    /// One slider row (the shared drag, `SettingsUi::panel_slider`) with
    /// its value and steps. Returns the dragged value, if any.
    #[allow(clippy::too_many_arguments)]
    fn slider(
        ui: &mut SettingsUi,
        ctx: &mut StableClient<'_>,
        prefix: &str,
        key: &'static str,
        value: f64,
        editable: bool,
        cursor: Option<(f32, f32)>,
        keys: Keys,
    ) -> Option<f64> {
        let max = cheats::MAX_PERCENT;
        let dragged = ui
            .panel_slider(
                ctx,
                &format!("cooldowns.{prefix}slider"),
                key,
                SLIDER_W as f64,
                value / max,
                editable,
                cursor,
                keys,
            )
            .map(|r| (r * max).round());
        let shown = dragged.unwrap_or(value);
        ui.text(
            ctx,
            &format!("cooldowns.{prefix}value"),
            &format!("{shown:.0} %"),
        );
        for step in ["minus", "plus"] {
            Self::button(ui, ctx, &format!("{prefix}{step}"), false, editable, cursor);
        }
        dragged
    }
    fn button(
        ui: &mut SettingsUi,
        ctx: &mut StableClient<'_>,
        name: &str,
        selected: bool,
        on: bool,
        cursor: Option<(f32, f32)>,
    ) {
        let colors = if selected {
            (0xeeececff, 0xb8b6b5ff, 0x989694ff)
        } else {
            (
                crate::ui_theme::tone(0x3a3837ff),
                crate::ui_theme::tone(0x5b5958ff),
                crate::ui_theme::tone(0x4b4a49ff),
            )
        };
        ui.paint(
            ctx,
            &format!("cooldowns.{name}"),
            on,
            cursor,
            colors,
            (
                if selected {
                    0xfdee00ff
                } else {
                    crate::ui_theme::tone(0x6d6c6aff)
                },
                1,
            ),
            if selected { 0x393939ff } else { 0xeeececff },
        );
    }
    pub fn render(
        &mut self,
        ui: &mut SettingsUi,
        ctx: &mut StableClient<'_>,
        y: i32,
        cursor: Option<(f32, f32)>,
        keys: Keys,
    ) {
        self.visible = true;
        self.ensure_name();
        ui.props(ctx, "cooldowns", format!("visible: true; y: {y}px;"));
        let rows = self.rows();
        let present = !self.name.is_empty();
        let c = acquisition::champion(&self.name);
        let custom = cheats::custom(&ui.draft, &self.name);
        let everyone = cheats::everyone(&ui.draft);
        let free = ui.drop.is_none() && ui.pending.is_none() && ui.capture.is_none();
        ui.text(
            ctx,
            "cooldowns.champion",
            if present {
                if c.label.is_empty() {
                    &c.name
                } else {
                    &c.label
                }
            } else {
                tr("No matching champions")
            },
        );
        ui.text(ctx, "cooldowns.id", &c.name);
        ui.text(
            ctx,
            "cooldowns.count",
            &trf(
                "Champions: {count} · rows {first}–{last} / {total}",
                &[
                    ("count", &rows.len()),
                    ("first", &if rows.is_empty() { 0 } else { self.offset + 1 }),
                    ("last", &(self.offset + ROWS).min(rows.len().div_ceil(COLS))),
                    ("total", &rows.len().div_ceil(COLS)),
                ],
            ),
        );
        self.slots.resize(CELLS, String::new());
        self.faces.resize(CELLS, String::new());
        for i in 0..CELLS {
            let name = rows
                .get(self.offset * COLS + i)
                .map(|c| c.name.as_str())
                .unwrap_or("");
            self.render_portrait(ui, ctx, i, name, cursor);
        }
        for (name, selected, on) in [
            ("everyone", everyone, true),
            ("use_global", custom.is_none(), present),
            ("custom", custom.is_some(), present),
            ("reset", false, present && custom.is_some()),
            ("up", false, self.offset > 0),
            ("down", false, self.offset < last_row(rows.len())),
        ] {
            Self::button(ui, ctx, name, selected, on, cursor);
        }
        // All champions.
        let global = ui.draft.number(cheats::GLOBAL_KEY);
        if let Some(n) = Self::slider(ui, ctx, "global_", "cdr_global", global, free, cursor, keys)
        {
            ui.draft.set(cheats::GLOBAL_KEY, n);
        }
        // The label wraps itself: the packaged metrics under-measure CJK
        // glyphs, so a wrap of ours breaks those lines a second time.
        ui.text(
            ctx,
            "cooldowns.urf",
            tr("Every champion in the match on screen gets it, AI included. Welcome to URF."),
        );
        // The chosen champion.
        let chosen = cheats::percent(&ui.draft, &self.name);
        if let Some(n) = Self::slider(
            ui,
            ctx,
            "",
            "cdr_champion",
            chosen,
            free && present && custom.is_some(),
            cursor,
            keys,
        ) {
            cheats::set_custom(&mut ui.draft, &self.name, Some(n));
        }
        let value = format!("{chosen:.0}");
        ui.text(
            ctx,
            "cooldowns.effective",
            &if custom.is_some() {
                trf("{value} % · custom", &[("value", &value)])
            } else {
                trf("{value} % · global", &[("value", &value)])
            },
        );
        let mut note = if custom.is_some() {
            tr("Your custom value overrides the global one for this champion.").to_owned()
        } else {
            tr("This champion uses the global value.").to_owned()
        };
        note.push_str("\n\n");
        note.push_str(tr("Shortens skill and ultimate cooldowns of the athlete you control, on top of items. A cheat: it changes the real match."));
        ui.text(ctx, "cooldowns.note", &note);
        if self.reset {
            ctx.ui_set_text_edit_text(&format!("{PATH}.window.cooldowns.search"), &self.query);
            self.reset = false;
        }
        let path = format!("{PATH}.window.cooldowns.search");
        let editing = ctx
            .ui_state_json(&path)
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("is_editing").and_then(serde_json::Value::as_bool))
            .unwrap_or(false);
        let shown = if self.query.is_empty() {
            tr("Type a champion name…")
        } else {
            self.query.as_str()
        };
        ui.text(
            ctx,
            "cooldowns.search_value",
            &field_text(shown, (GRID_W - 28) as f32),
        );
        ui.props(
            ctx,
            "cooldowns.search_value",
            format!(
                "color: #{};",
                if self.query.is_empty() {
                    "989694ff"
                } else {
                    "eeececff"
                }
            ),
        );
        ui.props(ctx, "cooldowns.search_plate", edit_plate(editing));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steps_and_switches_edit_the_draft_within_range() {
        let mut v = Values::default();
        let mut panel = Panel {
            visible: true,
            name: "ninja".into(),
            slots: vec!["ninja".into()],
            ..Panel::default()
        };
        panel.handle(Action::GlobalStep(-1), &mut v);
        assert_eq!(v.number(cheats::GLOBAL_KEY), 0.);
        v.set(cheats::GLOBAL_KEY, 99.);
        panel.handle(Action::GlobalStep(1), &mut v);
        assert_eq!(v.number(cheats::GLOBAL_KEY), 99.);
        panel.handle(Action::Everyone, &mut v);
        assert!(cheats::everyone(&v));
        panel.handle(Action::Everyone, &mut v);
        assert!(!cheats::everyone(&v));
    }
}
