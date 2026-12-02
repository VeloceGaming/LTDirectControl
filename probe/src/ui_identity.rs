//! Pixel-identity tests for the mod's per-frame windows (1.6.0-perf).
//!
//! Each test drives a fixed sequence of frames (control start, cooldowns
//! ticking, a purchase, a death and respawn, hover and press on a skill,
//! pause, AI control, the low-health tint, Tab open and closed) through a
//! window on the fake UI tree (`fake_ui.rs`) with a stopped clock, and
//! compares every write the game would receive, in order, with the record
//! saved from 1.5.3 under `probe/testdata/ui_identity/`. The record was
//! made by running these tests on the unchanged 1.5.3 window code; the
//! 1.6.0 code must reproduce it byte for byte.
//!
//! To write a new record after a deliberate change to what a window shows:
//!     LT_UPDATE_UI_RECORDS=1 cargo test --release ui_identity
//! and review the record's diff like any other change.
//!
//! 1.6.0-perf-dev3: the fake tree lays nodes out from their templates
//! (`fake_layout.rs`) instead of answering the whole screen, the cursor
//! points sit on the real controls, and the records note the hover and
//! click sound requests. The records were made again on the unchanged
//! 1.6.0-perf-dev2 windows with this rig, then shrunk to the nodes that stay
//! in the tree (CHANGELOG, 1.6.0-perf-dev3). `LT_UI_EXPORT_DIR=<folder>`
//! also writes each record with every template it spawned, for the pixel
//! comparison (`tools/compare_draw_review.cjs`) and the HUD preview
//! (`tools/hud_preview.cjs`, which also sets `LT_UI_PREVIEW` to skip the
//! comparison with the saved records).
use crate::{
    abilities::HudSkills,
    clock::test_clock,
    fake_ui,
    native_timing::Phase,
    player_hud::{self, Artwork, HudUi, PlayerHud, Snapshot, StatePlate},
};
use std::path::PathBuf;
use std::time::Duration;

const FRAME: Duration = Duration::from_micros(16_667);

fn record_path(folder: &str, name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(folder)
        .join(format!("{name}.txt"))
}
/// Compare `lines` with the saved write record `name` (or save it).
pub(crate) fn check_record(name: &str, lines: &[String]) {
    if let Some(dir) = std::env::var_os("LT_UI_EXPORT_DIR") {
        let dir = PathBuf::from(dir).join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("record.txt"), lines.join("\n") + "\n").unwrap();
        for (hash, source) in fake_ui::with(|u| u.sources.clone()) {
            std::fs::write(dir.join(format!("{hash}.ui")), source).unwrap();
        }
    }
    check_saved("ui_identity", name, lines);
}
/// A draw record with every frame that draws exactly what the one before
/// drew saved as one line, `= as before`.
fn compact(lines: &[String]) -> Vec<String> {
    let mut frames: Vec<(&String, Vec<&String>)> = Vec::new();
    for line in lines {
        match frames.last_mut() {
            _ if line.starts_with("## ") => frames.push((line, Vec::new())),
            Some((_, body)) => body.push(line),
            None => {}
        }
    }
    let mut out = Vec::new();
    for (k, (header, body)) in frames.iter().enumerate() {
        out.push((*header).clone());
        if k > 0 && !body.is_empty() && *body == frames[k - 1].1 {
            out.push("= as before".to_owned());
        } else {
            out.extend(body.iter().map(|l| (*l).clone()));
        }
    }
    out
}
/// Compare `lines` with the saved draw record `name` (1.6.0-perf-dev3),
/// made in the same run as the write record `window`.
pub(crate) fn check_draw_record(window: &str, name: &str, lines: &[String]) {
    let compact = compact(lines);
    let lines = &compact;
    if let Some(dir) = std::env::var_os("LT_UI_EXPORT_DIR") {
        let dir = PathBuf::from(dir).join(window);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("draw_{name}.txt")),
            lines.join("\n") + "\n",
        )
        .unwrap();
    }
    check_saved("ui_draw", name, lines);
}
fn check_saved(folder: &str, name: &str, lines: &[String]) {
    // The HUD preview (tools/hud_preview.cjs) only exports: it renders what
    // the code draws now, whether or not the saved record agrees.
    if std::env::var_os("LT_UI_PREVIEW").is_some() {
        return;
    }
    let path = record_path(folder, name);
    let text = lines.join("\n") + "\n";
    if std::env::var_os("LT_UPDATE_UI_RECORDS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let saved = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("no saved record {}: {e}", path.display()));
    let saved = saved.replace("\r\n", "\n");
    if saved != text {
        let actual = path.with_extension("actual.txt");
        std::fs::write(&actual, &text).unwrap();
        let first = saved
            .lines()
            .zip(text.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(saved.lines().count().min(text.lines().count()));
        panic!(
            "{folder}/{name}: the record differs at line {}:\n  saved:  {:?}\n  actual: {:?}\n(full output in {})",
            first + 1,
            saved.lines().nth(first),
            text.lines().nth(first),
            actual.display()
        );
    }
}
/// What `lists` draw this frame, as `post_render` sends them.
fn drawn(lists: &[&crate::draw_list::DrawList]) -> Vec<String> {
    crate::fake_draw::take_log();
    crate::fake_draw::frame(|ctx| {
        for list in lists {
            list.submit(ctx);
        }
    });
    crate::fake_draw::take_log()
}

/// One HUD frame's inputs, as `Client::apply_windows` passes them.
#[derive(Clone)]
struct HudFrame {
    active: bool,
    playing: bool,
    phase: Option<Phase>,
    snapshot: Option<Snapshot>,
    artwork: Option<Artwork>,
    skills: HudSkills,
    chip: Option<crate::hud_draw::Chip>,
    cursor: Option<(f32, f32)>,
    pressed: bool,
    recalling: bool,
    /// The cooldown cheat is on (the island's cheat tab).
    cheat: bool,
    /// Settings › Background colour (None: the default).
    background: Option<u32>,
    /// The mod's language (None: English).
    language: Option<usize>,
    /// Milliseconds to the next frame.
    step_ms: u64,
}
fn athlete() -> Snapshot {
    Snapshot {
        key: (1, 2, 3),
        player: 7,
        champion: "hammerer".into(),
        level: 1,
        hp: Some((900, 1000)),
        alive: true,
        respawn: 0,
        gold: 100,
        kda: (0, 0, 0),
        cs: 0,
        cooldowns: [0, 0, 0],
        items: vec!["iron_blade".into()],
        build: Some(vec![
            "ironsword".into(),
            "dagger".into(),
            "steel_armor".into(),
            "iron_blade".into(),
        ]),
    }
}
/// Skills as the abilities module reports them for cooldowns in ticks.
fn skills(cooldowns: [usize; 3], period: usize) -> HudSkills {
    HudSkills {
        available: [Some(true); 3],
        ready: cooldowns.map(|c| Some(c == 0)),
        wait: cooldowns.map(Some),
        period: [Some(period); 3],
        ..HudSkills::default()
    }
}
// The HUD root's rectangle on screen: the strip is 146 px high at the bottom.
const HUD_TOP: f32 = 1080. - 146.;
fn skill_point(slot: usize) -> (f32, f32) {
    (832. + 88. * slot as f32 + 40., HUD_TOP + 4. + 40.)
}
fn next_point() -> (f32, f32) {
    (1390. + 18., HUD_TOP + 100. + 18.)
}
/// The strip's shop button on screen (strip x 1386, y 90, 148 x 52).
const SHOP_HIT: (f32, f32, f32, f32) = (1386., HUD_TOP + 90., 148., 52.);

/// The HUD while the pointer hovers and presses, and while items are
/// bought and casts are refused.
fn pointer_and_purchase_frames(playing: &HudFrame, frames: &mut Vec<HudFrame>) {
    // Hover on Q (tooltip), a press and release on it, then on the next
    // purchase tile and off again.
    for t in 0..40 {
        let mut f = playing.clone();
        f.cursor = Some(skill_point(0));
        f.pressed = (10..14).contains(&t);
        frames.push(f);
    }
    for _ in 0..20 {
        let mut f = playing.clone();
        f.cursor = Some(next_point());
        frames.push(f);
    }
    for _ in 0..10 {
        let mut f = playing.clone();
        f.cursor = Some((300., 300.));
        frames.push(f);
    }
    // A press and release on the strip's shop button.
    for t in 0..12 {
        let mut f = playing.clone();
        f.cursor = Some((SHOP_HIT.0 + 10., SHOP_HIT.1 + 10.));
        f.pressed = (3..6).contains(&t);
        frames.push(f);
    }
    // A purchase: the gold drops, a second item appears; a level-up.
    for t in 0..30 {
        let mut f = playing.clone();
        let s = f.snapshot.as_mut().unwrap();
        s.gold = 490 - (t * 2).min(30);
        s.items = vec!["iron_blade".into(), "dagger".into()];
        s.level = if t > 10 { 3 } else { 1 };
        // A refused W (not learned yet): its tile's chip (1.7.9-dev9).
        f.chip = (t < 8).then_some(crate::hud_draw::Chip {
            slot: 1,
            kind: crate::hud_draw::ChipKind::Level(3),
        });
        frames.push(f);
    }
    // A cast refused (red feedback), a multi-use R with a refill, aiming W.
    let denied = crate::clock::now();
    for t in 0..40 {
        let mut f = playing.clone();
        let s = f.snapshot.as_mut().unwrap();
        s.level = 5;
        s.items = vec!["iron_blade".into(), "dagger".into()];
        f.skills.denied_at[0] = (t < 20).then_some(denied);
        f.skills.uses[2] = Some(if t < 25 { 1 } else { 2 });
        f.skills.uses_max[2] = Some(2);
        f.skills.refill[2] = (t < 25).then_some(60 - t);
        f.skills.aiming = (t > 30).then_some(1);
        frames.push(f);
    }
}

/// Death, recall, a theme and language change, pause, AI control and the
/// cheat tab, then the HUD closing.
fn health_and_session_frames(playing: &HudFrame, rest: &HudFrame, frames: &mut Vec<HudFrame>) {
    // Low health, then a death with its respawn countdown, a recall, and
    // the respawn.
    for t in 0..20usize {
        let mut f = playing.clone();
        let s = f.snapshot.as_mut().unwrap();
        s.hp = Some((900 - t * 40, 1000));
        s.level = 5;
        frames.push(f);
    }
    for t in 0..50usize {
        let mut f = playing.clone();
        let s = f.snapshot.as_mut().unwrap();
        s.hp = Some((0, 1000));
        s.alive = false;
        s.respawn = 300 - t * 6;
        s.kda = (0, 1, 0);
        s.level = 5;
        frames.push(f);
    }
    for t in 0..30usize {
        let mut f = playing.clone();
        let s = f.snapshot.as_mut().unwrap();
        s.hp = Some((1000, 1000));
        s.kda = (1, 1, 0);
        s.level = 5;
        f.recalling = (5..20).contains(&t);
        frames.push(f);
    }
    // A new background colour, then another mod language: the HUD is
    // rebuilt each time (ui_theme::refresh) and every write follows.
    for t in 0..25 {
        let mut f = playing.clone();
        f.snapshot.as_mut().unwrap().level = 5;
        f.background = Some(0x151720);
        f.language = (t > 12).then_some(3);
        f.cursor = (t > 18).then(|| skill_point(1));
        frames.push(f);
    }
    // Pause, then AI control (HUD up, not playing), then back.
    for _ in 0..20 {
        frames.push(HudFrame {
            phase: Some(Phase::Paused),
            ..playing.clone()
        });
    }
    for _ in 0..20 {
        frames.push(HudFrame {
            playing: false,
            phase: Some(Phase::Ai),
            ..playing.clone()
        });
    }
    for _ in 0..10 {
        frames.push(playing.clone());
    }
    // The cooldown cheat is on: the cheat tab (1.7.11-dev6).
    for _ in 0..10 {
        frames.push(HudFrame {
            cheat: true,
            ..playing.clone()
        });
    }
    // Control returns to the AI for good; the HUD closes.
    for _ in 0..5 {
        frames.push(rest.clone());
    }
}

fn hud_frames() -> Vec<HudFrame> {
    let rest = HudFrame {
        active: false,
        playing: false,
        phase: None,
        snapshot: None,
        artwork: None,
        skills: HudSkills::default(),
        chip: None,
        cursor: None,
        pressed: false,
        recalling: false,
        cheat: false,
        background: None,
        language: None,
        step_ms: 17,
    };
    let mut frames = Vec::new();
    // Before control: nothing is spawned.
    for _ in 0..3 {
        frames.push(rest.clone());
    }
    // Champion locked, waiting for Start: HUD up, not playing, artwork only.
    let artwork = Artwork {
        identity: ((1, 2, 3), 7),
        champion: "hammerer".into(),
        items: vec!["iron_blade".into()],
    };
    for _ in 0..4 {
        frames.push(HudFrame {
            active: true,
            phase: Some(Phase::Ready),
            artwork: Some(artwork.clone()),
            ..rest.clone()
        });
    }
    // Control starts before the first sample arrives.
    for _ in 0..3 {
        frames.push(HudFrame {
            active: true,
            playing: true,
            phase: Some(Phase::Running),
            artwork: Some(artwork.clone()),
            ..rest.clone()
        });
    }
    let playing = HudFrame {
        active: true,
        playing: true,
        phase: Some(Phase::Running),
        snapshot: Some(athlete()),
        skills: skills([0, 0, 0], 120),
        ..rest.clone()
    };
    for _ in 0..5 {
        frames.push(playing.clone());
    }
    // Q and W used: their cooldowns tick down to ready (the chime), one
    // tick per frame, with the gold rising.
    for t in 0..130usize {
        let mut f = playing.clone();
        let q = 120usize.saturating_sub(t);
        let w = 90usize.saturating_sub(t);
        let s = f.snapshot.as_mut().unwrap();
        s.cooldowns = [q, w, 0];
        s.gold = 100 + t * 3;
        s.cs = t / 20;
        f.skills = skills([q, w, 0], 120);
        frames.push(f);
    }
    pointer_and_purchase_frames(&playing, &mut frames);
    health_and_session_frames(&playing, &rest, &mut frames);
    frames
}

struct HudRig {
    hud: PlayerHud,
    ui: HudUi,
    plate: StatePlate,
    log: crate::Logger,
    /// The draw records: the HUD strip's and the state plate's commands.
    draws: [Vec<String>; 2],
    frames: usize,
}
impl HudRig {
    fn new() -> Self {
        Self {
            hud: PlayerHud::default(),
            ui: HudUi::default(),
            plate: StatePlate::default(),
            log: crate::test_support::logger("ui-identity-hud"),
            draws: Default::default(),
            frames: 0,
        }
    }
    /// The HUD part of `Client::apply_windows`, in its order.
    fn frame(&mut self, f: &HudFrame) -> Vec<String> {
        let chimes = crate::ui_sound::READY_CALLS.with(|n| n.get());
        crate::ui_theme::TEST_BACKGROUND.with(|b| b.set(f.background));
        crate::lang::set_for_test(f.language);
        crate::cheats::set_for_test(f.cheat.then_some((50., true)));
        self.ui.paused = f.phase == Some(Phase::Paused);
        let (hovered, bounds, shop_click) = fake_ui::frame(|ctx| {
            crate::ui_theme::refresh(ctx, player_hud::PATH);
            self.ui.apply(
                ctx,
                f.active,
                f.playing,
                f.snapshot.as_ref(),
                f.artwork.as_ref(),
                f.skills,
                f.chip,
                f.cursor,
                f.pressed,
                &self.hud,
                &self.log,
            );
            let alive = f.snapshot.as_ref().is_some_and(|s| s.alive);
            let hovered = (f.active && alive)
                .then(|| self.ui.hovered_skill(ctx, f.cursor))
                .flatten();
            crate::client::write_recall_progress(ctx, &mut self.ui, f.recalling, f.active && alive);
            self.plate.apply(
                ctx,
                f.phase.filter(|_| f.active),
                f.snapshot.as_ref(),
                &self.log,
            );
            let mut bounds = Vec::new();
            self.ui.bounds(ctx, &mut bounds);
            (hovered, bounds, self.ui.take_shop_click())
        });
        let mut lines = fake_ui::take_log();
        for (record, list) in self.draws.iter_mut().zip([&self.ui.list, &self.plate.list]) {
            record.push(format!("## {}", self.frames));
            record.extend(drawn(&[list]));
        }
        self.frames += 1;
        let chimes = crate::ui_sound::READY_CALLS.with(|n| n.get()) - chimes;
        let bounds: Vec<String> = bounds
            .iter()
            .map(|r| format!("{:.1},{:.1},{:.1},{:.1}", r.x, r.y, r.w, r.h))
            .collect();
        lines.push(format!(
            "# hovered={hovered:?} chimes={chimes} shop_click={shop_click} bounds=[{}]",
            bounds.join(" ")
        ));
        lines
    }
}

mod hud;
mod panels;
mod previews;
mod session;
use hud::{lanes, rects};
use previews::{export_only, shop_scene};
use session::{game_header, team_player};
