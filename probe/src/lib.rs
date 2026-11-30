//! LT Takeover (open-source direct control): League-style direct control for Teamfight Manager 2.
//!
//! Two entry points are registered with the game's mod SDK:
//! - [`Client`]: the client extension. Each frame it reads input, drives the
//!   session (Start/Pause/Return to AI), the HUD, Tab, settings, shop and
//!   cursor, and draws battlefield feedback. Runs on the client thread.
//! - [`Simulation`]: the per-player AI callback. On the viewed match's
//!   simulation worker it binds the session, samples HUD/roster data, answers
//!   the shop and returns the controlled athlete's input.
//!
//! Native game hooks (game 0.7.2 and 0.7.3) live in `native_adapter`; the session and
//! frame pacing between the two threads in `native_timing`.

/// Which build this is (step 4 of the preview plan, stage C): a research
/// build (`--features research`) also records skill shapes and numbers; a
/// public one only draws. The tools read this marker from the DLL.
#[cfg(feature = "research")]
const VARIANT: &str = "variant=research";
#[cfg(not(feature = "research"))]
const VARIANT: &str = "variant=public";
mod abilities;
mod acquisition;
mod ai_handback;
mod athlete_rules;
mod attack_trace;
mod battlefield;
mod camera;
mod camera_margin;
mod cheats;
mod client;
mod clock;
mod combat;
mod cursor;
mod draw_list;
mod draw_probe;
mod drawn_glyphs;
mod effect_draw;
mod emote_library;
mod emotes;
mod gold_watch;
mod hud_draw;
mod hud_exp;
mod hud_icons;
mod hud_look;
mod hud_motion;
// motion: pass
mod attack_ring;
#[cfg(test)]
mod fake_draw;
#[cfg(test)]
mod fake_layout;
#[cfg(test)]
mod fake_ui;
mod game_bundle;
mod game_picture;
mod ground_ring;
mod hud_motion_pass;
mod hud_nodes;
mod hud_style;
mod input_delay;
mod input_trace;
mod inventory;
mod item_progress;
mod key_cap;
mod key_names;
mod lang;
mod live_rating;
mod logging;
mod map_edge;
mod map_path;
mod minimap;
mod mouse_presses;
mod movement;
mod native_adapter;
mod native_items;
#[cfg(all(windows, target_arch = "x86_64"))]
mod native_profile;
mod native_timing;
mod native_tooltips;
mod own_selection;
#[cfg(feature = "research")]
mod patch_fields;
mod perf;
mod pings;
mod pixel_font;
mod plan_call;
mod plate_draw;
mod platform_input;
mod player_hud;
mod pointer_clip;
mod practice;
mod preview_style;
mod preview_table;
mod prewarm;
mod purchase_tracker;
mod result_audit;
mod runtime_storage;
mod score_bar;
mod screen_effect;
mod series;
mod session_deck;
mod session_draw;
mod session_row;
mod session_ui;
mod settings;
mod settings_ui;
mod settings_writer;
mod shape_json;
#[cfg(feature = "research")]
mod shape_record;
mod shop;
mod shop_builds;
mod shop_recipe;
mod shop_trace;
mod shop_ui;
mod simulation;
mod skill_preview;
mod sprite_art;
mod sprite_picking;
mod stat_icons;
mod state_plate;
mod stats_draw;
mod stats_panel;
mod stats_ui;
#[cfg(feature = "research")]
mod strategy_probe;
mod team_draw;
mod team_info;
mod team_status;
#[cfg(test)]
mod test_support;
mod tooltip_layout;
mod tooltips;
mod ui_click;
mod ui_graphics;
#[cfg(test)]
mod ui_identity;
mod ui_root;
mod ui_sound;
mod ui_state;
mod ui_theme;
mod ui_writes;
mod wheel;
mod worker_watch;

use client::Client;
use mod_api_stable::{
    declare_stable_mod, InputV1, LogLevel, StableAiContext, StableAiInit, StableClient,
    StableExtension, StableHost, StableMod, StablePlayerAi,
};
use simulation::Simulation;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MOD_ID: &str = "lt_direct_control";
const LINE_LIMIT: usize = 12_000;
const LOG_BYTES_LIMIT: usize = 4 * 1024 * 1024;

struct LogState {
    file: Option<File>,
    directory: Option<PathBuf>,
    lines: usize,
    background_lines: usize,
    bytes: usize,
    rotating: bool,
}

struct Logger(Mutex<LogState>);

impl Logger {
    fn directory(&self) -> Option<PathBuf> {
        self.0.lock().ok()?.directory.clone()
    }
    fn next_session(&self) {
        if let Ok(mut s) = self.0.lock() {
            s.lines = 0;
            s.background_lines = 0;
        }
    }
    fn write(&self, text: &str) {
        self.write_sample(text, false);
    }
    fn verbose(&self, make: impl FnOnce() -> String) {
        if logging::verbose() {
            self.write(&make());
        }
    }

    /// For the panic hook: never waits for the log (the panic may have
    /// happened while it was held) and applies no level or line limit.
    fn write_unblocked(&self, text: &str) {
        let Ok(mut state) = self.0.try_lock() else {
            return;
        };
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        let record = format!("{stamp} {text}\n");
        if let Some(file) = state.file.as_mut() {
            let _ = file.write_all(record.as_bytes());
            state.bytes = state.bytes.saturating_add(record.len());
        }
    }

    fn write_sample(&self, text: &str, background: bool) {
        if !logging::enabled(text) {
            return;
        }
        let since = std::time::Instant::now();
        let Ok(mut state) = self.0.lock() else { return };
        perf::waited(perf::Wait::Logger, since);
        if state.file.is_none() {
            return;
        }
        let _io = perf::work(perf::Work::LogIo);
        if background {
            if state.background_lines >= 200 {
                return;
            }
            state.background_lines += 1;
        }
        if state.rotating && state.bytes.saturating_add(text.len() + 32) >= LOG_BYTES_LIMIT {
            let directory = state.directory.clone().unwrap();
            if runtime_storage::rotate_log(state.file.as_mut().unwrap(), &directory).is_err() {
                return;
            }
            state.bytes = 0;
            let marker = "LOG SEGMENT continued; prior records in probe.segment.log and probe.segment.previous.log\n";
            let _ = state.file.as_mut().unwrap().write_all(marker.as_bytes());
            state.bytes += marker.len();
        } else if !state.rotating && state.lines >= LINE_LIMIT {
            return;
        }
        // Clock is diagnostic annotation only, never a simulation input.
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        let record = format!("{stamp} {text}\n");
        let _ = state.file.as_mut().unwrap().write_all(record.as_bytes());
        state.bytes = state.bytes.saturating_add(record.len());
        perf::logged(record.len());
        state.lines += 1;
        if !state.rotating && state.lines == LINE_LIMIT {
            let _ = writeln!(
                state.file.as_mut().unwrap(),
                "LOG LIMIT REACHED; session continues with startup/heartbeat recovery guards"
            );
        }
    }
}

/// The game's mod interface catches a panic in a mod callback and carries on
/// without a word, so record where it happened. Only the first few: a panic
/// in per-frame code repeats every frame.
fn log_panics(logger: Arc<Logger>) {
    static LOGGED: AtomicUsize = AtomicUsize::new(0);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if LOGGED.fetch_add(1, Ordering::Relaxed) < 20 {
            let text = info.to_string().replace(['\r', '\n'], " ");
            logger.write_unblocked(&format!("PANIC {text}"));
        }
        previous(info);
    }));
}

fn init(host: &StableHost) -> StableMod {
    let mut declaration = StableMod::new(MOD_ID);
    let (file, directory) = match runtime_storage::open_log() {
        Ok((file, directory)) => (Some(file), Some(directory)),
        Err(reason) => {
            host.log(
                LogLevel::Warn,
                &format!(
                    "LT Takeover cannot open a diagnostic log: {reason}; control remains available"
                ),
            );
            (None, None)
        }
    };
    let logger = Arc::new(Logger(Mutex::new(LogState {
        file,
        directory: directory.clone(),
        lines: 0,
        background_lines: 0,
        bytes: 0,
        rotating: directory.is_some(),
    })));
    log_panics(logger.clone());
    let version = host.game_version();
    logger.write(&format!(
        "INIT game={}.{}.{} abi={} probe={} {VARIANT}",
        version.major,
        version.minor,
        version.patch,
        host.abi_level(),
        env!("CARGO_PKG_VERSION")
    ));
    let game = format!("{}.{}.{}", version.major, version.minor, version.patch);
    #[cfg(feature = "research")]
    shape_record::set_game(game.clone());
    sprite_picking::initialize(&logger);
    preview_style::load(&logger);
    acquisition::initialize(&logger);
    skill_preview::initialize(&logger, &game);
    logger.write(
        "TIMING native_enabled=true wait=after_frame_publication bootstrap=one_frame explicit_start=true full_match=true loading_guard_seconds=15 heartbeat_guard_seconds=2 maximum_frame_lead=4 movement_enabled=true"
    );
    let timing = Arc::new(native_timing::NativeTiming::new(true));
    let movement = Arc::new(movement::Movement::new(true));
    let camera = Arc::new(camera::CameraControl::default());
    let cast_on_release = runtime_storage::cast_on_release(directory.as_deref());
    let settings = Arc::new(settings::Settings::new(directory.as_deref()));
    let _ = settings::GLOBAL.set(settings.clone());
    emote_library::initialize(directory.as_deref(), &logger);
    let cursor = cursor::Cursor::new(settings.clone());
    logging::set(settings.number("log_level"));
    athlete_rules::configure(
        settings.number("athlete_stat_rules") == 1.,
        settings.number("stat_reaction_floor") as u32,
        settings.number("stat_reaction_ceiling") as u32,
        settings.number("stat_collision_margin") as u32,
    );
    logger.write(&format!("CONTROLS cast_on_release={cast_on_release}; default quickcast; Shift normal cast; Alt self cast"));
    let abilities = Arc::new(abilities::Abilities::new(cast_on_release));
    let hud = Arc::new(player_hud::PlayerHud::default());
    let team = Arc::new(team_status::TeamStatus::default());
    let session_gate = Arc::new(RwLock::new(()));
    let native_enabled = match native_adapter::configure(
        timing.clone(),
        logger.clone(),
        movement.clone(),
        camera.clone(),
        abilities.clone(),
    ) {
        Ok(()) => {
            native_adapter::start_fingerprint();
            true
        }
        Err(reason) => {
            timing.installed(false, reason, &logger);
            false
        }
    };
    host.log(
        LogLevel::Info,
        &directory.map_or_else(
            || "LT Takeover enabled; file diagnostics unavailable".to_owned(),
            |root| {
                format!(
                    "LT Takeover enabled; recording to {}",
                    root.join("probe.log").display()
                )
            },
        ),
    );
    declaration.set_extension(Client {
        logger: logger.clone(),
        observations: Mutex::default(),
        timing: timing.clone(),
        movement: movement.clone(),
        camera,
        cursor,
        settings,
        abilities: abilities.clone(),
        hud: hud.clone(),
        team: team.clone(),
        native_enabled,
        install_attempted: AtomicBool::new(false),
        management_seen: AtomicBool::new(false),
        session_gate: session_gate.clone(),
        rings: Mutex::default(),
    });
    declaration.set_match_hook(cheats::CooldownHook {
        movement: movement.clone(),
        logger: logger.clone(),
        applied: Mutex::default(),
    });
    declaration.add_item_build_hook(purchase_tracker::BuildObserver(hud.clone()));
    // Practice tool: the lineup the AI drafts while it is on (practice.rs).
    declaration.add_draft_score_hook(practice::LineupDraft);
    declaration.set_map_customizer(map_path::MapObserver(movement.clone(), logger.clone()));
    declaration.add_player_input_ai(Simulation {
        session_gate,
        logger,
        last_sample: None,
        timing,
        movement,
        abilities,
        hud,
        team,
        last_manual: false,
        last_manual_mode: None,
        cooldown_reads: Default::default(),
    });
    declaration
}

declare_stable_mod!(init, requires = 6);
