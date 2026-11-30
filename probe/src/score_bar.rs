//! The top score panel (1.7.7-dev4): while the mod's HUD runs, the game's
//! full-width top bar (`ingame.header`, 1920 x 50) gives way to the mod's
//! compact score panel (design `design/hud/hud-redesign-3.html`).
//!
//! The mod reads the game's own numbers from its labels every frame (kills,
//! gold, the three objectives, the clock) and draws them on its panel; the
//! icons are the game's own pictures in image nodes of the mod's
//! (`lt_score`), tinted per side and dimmed while a count is 0. The game's
//! bar fades out and its parts hide while the panel shows; only its two
//! buff timer boxes stay. Handing the athlete back reverses it all.
//! Positions are the game's `ingame.ui` layout (identical in 0.7.3 and
//! 0.7.4, read from the game's files).
//!
//! 1.7.7-dev3 drew a panel under the game's numbers at z -10: seen in game
//! (author, 2026-11-26), it did not show (rejected: it sat behind the
//! battlefield).
use crate::draw_list::{Align, DrawList, Rect, TextStyle};
use crate::hud_look::{self, Presence};
use mod_api_stable::StableClient;
use std::time::{Duration, Instant};

const HEADER: &str = "ingame.header";
/// The bar's colour in the game's layout, and its fade.
const HEADER_RGB: &str = "161721";
/// Hidden while the panel shows: the team names (with their series pips),
/// logos and side bars, and the score, kills and clock the panel redraws.
const GAME_PARTS: [&str; 8] = [
    "blue_info",
    "red_info",
    "blue_bar",
    "red_bar",
    "blue_stat",
    "red_stat",
    "battle",
    "game_time",
];
/// The mod's icon root and its images.
const ROOT: &str = "ingame.lt_score";
const SIDES: [(&str, u32); 2] = [("blue", hud_look::BLUE), ("red", hud_look::RED)];
/// Each side's objectives from the middle out: their label in the game's
/// `*_stat`, the icon's source.
const OBJECTIVES: [(&str, &str); 3] = [
    ("tower", "asset/base/ui/icons/tower"),
    ("morgard", "asset/base/ui/icons/morgard"),
    ("serpen", "asset/base/ui/icons/serpen"),
];
const GOLD_ICON: &str = "asset/base/ui/icons/gold";
const BATTLE_ICON: &str = "asset/base/ui/ingame/battle";
/// The panel's centre and top; everything is placed from them.
const X: f32 = 960.;
const Y: f32 = 8.;
const PANEL: Rect = (X - 264., Y, 528., 38.);
const CLOCK_TAB: Rect = (X - 44., Y + 28., 88., 36.);
const BLUE_KILLS: Rect = (X - 66., Y, 48., 38.);
const RED_KILLS: Rect = (X + 18., Y, 48., 38.);
/// An objective's centre for `side` (-1 blue, 1 red) and its place out
/// from the middle; the gold coin's.
fn objective_x(side: f32, i: usize) -> f32 {
    X + side * (84. + 88. + 34. * i as f32)
}
fn coin_x(side: f32) -> f32 {
    X + side * 84.
}
const ICON: f32 = 20.;
const ICON_Y: f32 = Y + 9.;
const PANEL_Z: i32 = 1000;
/// How far above the screen the panel starts its slide.
const SLIDE: f32 = 80.;

/// What the panel shows, read from the game's labels this frame.
#[derive(Default, Clone, PartialEq)]
struct Score {
    kills: [String; 2],
    gold: [String; 2],
    /// Per side: tower, morgard, serpen.
    objectives: [[String; 3]; 2],
    clock: String,
}
pub struct ScoreBar {
    presence: Presence,
    /// The bar's background alpha last written (0xff: the game's own).
    alpha: u8,
    /// The game's parts are hidden.
    engaged: bool,
    /// Build B's look at the team parts and records, logged once a match.
    logged: Option<crate::native_timing::MatchKey>,
    spawn_attempted: Option<Instant>,
    /// Each icon's last tint, and the root's last y.
    tints: [[u32; 4]; 2],
    root_y: Option<f32>,
    root_shown: bool,
    pub(crate) list: DrawList,
}
impl Default for ScoreBar {
    fn default() -> Self {
        Self {
            presence: Presence::default(),
            alpha: 0xff,
            engaged: false,
            logged: None,
            spawn_attempted: None,
            tints: [[0; 4]; 2],
            root_y: None,
            root_shown: false,
            list: DrawList::default(),
        }
    }
}
/// The icon root: two sides of tower, morgard, serpen and gold, and the
/// crossed swords between the kill counts (all hidden, tinted later).
fn template() -> String {
    let mut s = String::from(
        "lt_score:empty { x: 0px; y: 0px; width: 1920px; height: 80px; z: 1000; visible: false; ignore_event: true;\n",
    );
    for (k, (side, _)) in SIDES.iter().enumerate() {
        let dir = if k == 0 { -1. } else { 1. };
        for (i, (name, source)) in OBJECTIVES.iter().enumerate() {
            let x = objective_x(dir, i) - ICON / 2.;
            s.push_str(&format!("#{side}_{name}:image {{ x: {x}px; y: {ICON_Y}px; width: {ICON}px; height: {ICON}px; z: 1004; source: \"{source}\"; sample_linear: false; ignore_event: true; }}\n"));
        }
        let x = coin_x(dir) - ICON / 2.;
        s.push_str(&format!("#{side}_gold:image {{ x: {x}px; y: {ICON_Y}px; width: {ICON}px; height: {ICON}px; z: 1004; source: \"{GOLD_ICON}\"; sample_linear: false; ignore_event: true; }}\n"));
    }
    s.push_str(&format!("#battle:image {{ x: {}px; y: {}px; width: 24px; height: 24px; z: 1004; source: \"{BATTLE_ICON}\"; sample_linear: false; ignore_event: true; }}\n", X - 12., Y + 7.));
    s.push_str("}\n");
    s
}
impl ScoreBar {
    /// Every frame: `shown` while the mod's HUD owns the screen (the
    /// battlefield fills it).
    pub fn apply(
        &mut self,
        ctx: &mut StableClient<'_>,
        shown: bool,
        key: Option<crate::native_timing::MatchKey>,
        log: &crate::Logger,
    ) {
        self.list.clear();
        if !ctx.ui_exists(HEADER) {
            // A new match builds a new bar: nothing of ours is on it.
            self.alpha = 0xff;
            self.engaged = false;
            self.presence.set(false);
            self.hide_root(ctx);
            return;
        }
        let p = self.presence.step(shown);
        if shown && key.is_some() && self.logged != key {
            self.logged = key;
            log_team_parts(ctx, log);
            if let Some(key) = key {
                log_records(ctx, key, log);
            }
        }
        // The bar's background fades with the panel's slide.
        let alpha = ((1. - p) * 255.).round() as u8;
        if self.alpha != alpha
            && ctx.ui_set_properties(HEADER, &format!("color: #{HEADER_RGB}{alpha:02x};"))
        {
            self.alpha = alpha;
        }
        let engage = !self.presence.away();
        if engage != self.engaged {
            self.engaged = engage;
            for part in GAME_PARTS {
                ctx.ui_set_visible(&format!("{HEADER}.{part}"), !engage);
            }
        }
        if !engage || !self.ensure_spawned(ctx, log) {
            self.hide_root(ctx);
            return;
        }
        let score = read(ctx);
        let dy = (-SLIDE * (1. - p)).round();
        if !self.root_shown {
            self.root_shown = ctx.ui_set_visible(ROOT, true);
        }
        if self.root_y != Some(dy) && ctx.ui_set_properties(ROOT, &format!("y: {dy}px;")) {
            self.root_y = Some(dy);
        }
        self.tint_icons(ctx, &score);
        self.draw(&score);
        self.list.shift_from(0, (0., dy));
    }
    fn hide_root(&mut self, ctx: &mut StableClient<'_>) {
        if self.root_shown && ctx.ui_exists(ROOT) {
            ctx.ui_set_visible(ROOT, false);
        }
        self.root_shown = false;
    }
    /// Spawn the icon root if it is missing; one try a second.
    fn ensure_spawned(&mut self, ctx: &mut StableClient<'_>, log: &crate::Logger) -> bool {
        if ctx.ui_exists(ROOT) {
            return true;
        }
        if self
            .spawn_attempted
            .is_some_and(|t| crate::clock::since(t) < Duration::from_secs(1))
        {
            return false;
        }
        self.spawn_attempted = Some(crate::clock::now());
        self.tints = [[0; 4]; 2];
        self.root_y = None;
        self.root_shown = false;
        let spawned = ctx.ui_spawn_source("ingame", &template());
        log.write(&format!(
            "SCORE PANEL spawn={spawned} exists={}",
            ctx.ui_exists(ROOT)
        ));
        spawned && ctx.ui_exists(ROOT)
    }
    /// Each icon in its side's colour, dimmed while its count is 0.
    fn tint_icons(&mut self, ctx: &mut StableClient<'_>, score: &Score) {
        for (k, (side, color)) in SIDES.iter().enumerate() {
            for (i, (name, _)) in OBJECTIVES.iter().enumerate() {
                let taken = !matches!(score.objectives[k][i].as_str(), "" | "0");
                let tint = if taken {
                    *color
                } else {
                    (*color & !255) | 0x73
                };
                if self.tints[k][i] != tint
                    && ctx.ui_set_properties(
                        &format!("{ROOT}.{side}_{name}"),
                        &format!("color: #{tint:08x};"),
                    )
                {
                    self.tints[k][i] = tint;
                }
            }
            if self.tints[k][3] != *color
                && ctx.ui_set_properties(
                    &format!("{ROOT}.{side}_gold"),
                    &format!("color: #{color:08x};"),
                )
            {
                self.tints[k][3] = *color;
            }
        }
    }
    fn draw(&mut self, score: &Score) {
        let list = &mut self.list;
        hud_look::slab(list, CLOCK_TAB, PANEL_Z - 3);
        hud_look::slab(list, PANEL, PANEL_Z);
        list.rect(BLUE_KILLS, PANEL_Z + 3, 0., hud_look::BLUE);
        list.rect(RED_KILLS, PANEL_Z + 3, 0., hud_look::RED);
        let kills = TextStyle::pixel(crate::pixel_font::Set::L, Align::Center);
        list.text(&score.kills[0], BLUE_KILLS, PANEL_Z + 5, kills, 0xffffffff);
        list.text(&score.kills[1], RED_KILLS, PANEL_Z + 5, kills, 0xffffffff);
        list.text(
            &score.clock,
            (X - 44., Y + 38., 88., 26.),
            PANEL_Z + 5,
            TextStyle::pixel(crate::pixel_font::Set::ThinM, Align::Center),
            hud_look::PAPER,
        );
        let gold = crate::pixel_font::Set::ThinM;
        list.text(
            &score.gold[0],
            (coin_x(-1.) - 13. - 64., Y, 64., 38.),
            PANEL_Z + 5,
            TextStyle::pixel(gold, Align::End),
            hud_look::PAPER,
        );
        list.text(
            &score.gold[1],
            (coin_x(1.) + 13., Y, 64., 38.),
            PANEL_Z + 5,
            TextStyle::pixel(gold, Align::Start),
            hud_look::PAPER,
        );
        for (k, dir) in [(0, -1.), (1, 1.)] {
            for i in 0..3 {
                let count = &score.objectives[k][i];
                if matches!(count.as_str(), "" | "0") {
                    continue;
                }
                let cx = objective_x(dir, i);
                list.text(
                    count,
                    (cx + 4., Y + 20., 20., 18.),
                    PANEL_Z + 5,
                    TextStyle::pixel(crate::pixel_font::Set::S, Align::Start),
                    hud_look::PAPER,
                );
            }
        }
    }
    /// The panel's click area while it shows (clicks there are not orders).
    pub fn bounds(&self) -> Option<crate::camera::Rect> {
        (!self.presence.away()).then(|| {
            let (x, y, w, h) = hud_look::slab_bounds(PANEL);
            crate::camera::Rect { x, y, w, h }
        })
    }
}
/// The game's numbers this frame, from its own labels (hidden ones keep
/// their text).
fn read(ctx: &StableClient<'_>) -> Score {
    let text = |path: &str| ctx.ui_text(&format!("{HEADER}.{path}")).unwrap_or_default();
    let mut s = Score::default();
    for (k, (side, _)) in SIDES.iter().enumerate() {
        s.kills[k] = text(&format!("{side}_stat.kill"));
        s.gold[k] = text(&format!("{side}_stat.gold.value"));
        for (i, (name, _)) in OBJECTIVES.iter().enumerate() {
            s.objectives[k][i] = text(&format!("{side}_stat.{name}.value"));
        }
    }
    s.clock = text("game_time.value");
    s
}
/// Build B (1.7.7-dev5 research): the match's records and its teams'
/// (logo, name), to find the series score and each team's logo. At most
/// 4,000 characters a record.
fn log_records(ctx: &StableClient<'_>, key: crate::native_timing::MatchKey, log: &crate::Logger) {
    use mod_api_stable::RecordKindV1;
    let cut = |s: String| s.chars().take(4000).collect::<String>();
    let Ok(id) = usize::try_from(key.1) else {
        return;
    };
    let mut teams = Vec::new();
    for kind in [RecordKindV1::MatchNormal, RecordKindV1::Match] {
        let Some(json) = ctx.record_get_json(kind, id, "") else {
            continue;
        };
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) {
            for side in ["team1", "team2"] {
                if let Some(team) = v[side]
                    .as_object()
                    .and_then(|o| o.values().next())
                    .and_then(serde_json::Value::as_u64)
                {
                    teams.push(team as usize);
                }
            }
        }
        log.write(&format!(
            "MATCH RECORD kind={kind:?} id={id} key={key:?} {}",
            cut(json)
        ));
    }
    teams.dedup();
    for team in teams {
        log.write(&format!(
            "TEAM RECORD id={team} name={:?} logo={:?} record={}",
            ctx.team_name(team),
            ctx.record_get_json(RecordKindV1::Team, team, "logo"),
            cut(ctx
                .record_get_json(RecordKindV1::Team, team, "")
                .unwrap_or_default())
        ));
    }
}
/// What the game's team parts hold, once per run: Build B shows the team
/// names, logos and series pips in the Tab panel and reads them from here.
fn log_team_parts(ctx: &StableClient<'_>, log: &crate::Logger) {
    for side in ["blue_info", "red_info"] {
        let base = format!("{HEADER}.{side}");
        let name = ctx.ui_text(&format!("{base}.team_name"));
        let logo = ctx.ui_state_json(&format!("{base}.logo"));
        let sets = format!("{base}.team_name.sets");
        let pips = ctx.ui_child_names(&sets);
        let pip_states = pips
            .iter()
            .take(5)
            .map(|p| {
                let path = format!("{sets}.{p}");
                (
                    p.clone(),
                    ctx.ui_state_json(&path),
                    ctx.ui_runner_name(&path),
                    ctx.ui_child_names(&path),
                )
            })
            .collect::<Vec<_>>();
        log.write(&format!(
            "TEAM PARTS {side} name={name:?} logo_state={logo:?} logo_runner={:?} sets={pips:?} pip_states={pip_states:?}",
            ctx.ui_runner_name(&format!("{base}.logo"))
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_panel_holds_both_sides_and_the_clock_tab_hangs_under_it() {
        let (px, _, pw, _) = PANEL;
        for dir in [-1., 1.] {
            for i in 0..3 {
                let x = objective_x(dir, i);
                assert!(x - ICON / 2. >= px + 6. && x + ICON / 2. <= px + pw - 6.);
            }
        }
        assert!(BLUE_KILLS.0 + BLUE_KILLS.2 < RED_KILLS.0);
        assert_eq!(
            BLUE_KILLS.0 + BLUE_KILLS.2 / 2. + RED_KILLS.0 + RED_KILLS.2 / 2.,
            2. * X
        );
        assert!(
            CLOCK_TAB.1 + CLOCK_TAB.3 + 4. < 96.,
            "clear of the state plate"
        );
        let t = template();
        assert_eq!(t.matches(":image").count(), 9);
        assert!(t.contains("asset/base/ui/icons/serpen"));
    }
}
