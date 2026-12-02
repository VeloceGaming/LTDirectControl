//! The viewer (client) and worker (simulation) hooks: frame pacing,
//! camera control and the full-screen layout lease.
use super::*;

pub(crate) static ORIGINAL_WORKER: AtomicUsize = AtomicUsize::new(0);
pub(crate) static ORIGINAL_VIEW: AtomicUsize = AtomicUsize::new(0);
// Sender::send: output Result pointer, sender pointer, owned frame pointer.
// The native caller inspects the output memory, not RAX, after return.
/// The worker send: (result, sender, ...). 0.7.3 passes the sender as two
/// words (rdx, r8) and the frame in r9; 0.7.2 the sender in rdx and the frame
/// in r8. The hook forwards all four registers on both (a fourth is ignored
/// by 0.7.2's send) and keys the session on rdx only.
pub(crate) type WorkerFn = unsafe extern "system" fn(usize, usize, usize, usize);
// Verified: four GP arguments, four stack pointer/usize arguments, then
// stack f32 dt. Native caller ignores the result (update returns unit).
pub(crate) type ViewFn =
    unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize, f32);
/// The viewer's eighth argument is the live `ingame` UiNode (cdcbf6..
/// cdcce0), also consumed by b9cfc5..b9d02c. Use the same checked downcast
/// as native code; do not retain a registry lookup or dereference an old UI.
pub(crate) unsafe fn ingame_ui_from_node(node: usize, config: usize) -> Option<usize> {
    if node == 0 {
        return None;
    }
    let data = std::ptr::read_unaligned((node + 0x230) as *const usize);
    let table = std::ptr::read_unaligned((node + 0x238) as *const usize);
    if data == 0 || table == 0 {
        return None;
    }
    // Native Rust Option<&mut dyn Any> returns its two words in RAX/RDX,
    // unlike a Win64 C aggregate return, which would require a hidden sret.
    let get: unsafe fn(usize) -> (usize, usize) =
        std::mem::transmute(std::ptr::read_unaligned((table + 0x50) as *const usize));
    let (object, any_table) = get(data);
    if object == 0 || any_table == 0 {
        return None;
    }
    let type_id: unsafe extern "system" fn(*mut [u64; 2], usize) =
        std::mem::transmute(std::ptr::read_unaligned((any_table + 0x18) as *const usize));
    let mut identity = [0u64; 2];
    type_id(&mut identity, object);
    // The type id is this game version's (`layout::INGAME_UI_TYPE_ID`).
    if identity != INGAME_UI_TYPE_ID {
        return None;
    }
    ingame_matches_config(object, config).then_some(object)
}
pub(crate) unsafe fn ingame_matches_config(ingame: usize, config: usize) -> bool {
    ingame != 0
        && config >= 0x18
        && std::ptr::read_unaligned((ingame + INGAME_CONFIG_LINK) as *const usize) == config - 0x18
}
pub(crate) struct CameraLease {
    view: usize,
    config: usize,
    ingame: usize,
    original: [u8; 16],
    original_vision: u8,
    original_full_width: u8,
    original_ui_full_width: u8,
    effective_vision: u8,
    ai_camera: bool,
}
impl CameraLease {
    pub(crate) unsafe fn capture(view: usize, config: usize, ingame: usize) -> Self {
        let mut original = [0u8; 16];
        std::ptr::copy_nonoverlapping(
            (config + CONFIG_CAMERA) as *const u8,
            original.as_mut_ptr(),
            16,
        );
        Self {
            view,
            config,
            ingame,
            original,
            original_vision: std::ptr::read((config + CONFIG_VISION) as *const u8),
            original_full_width: std::ptr::read((config + CONFIG_FULL_WIDTH) as *const u8),
            original_ui_full_width: std::ptr::read((ingame + INGAME_FULL_WIDTH) as *const u8),
            effective_vision: u8::MAX,
            ai_camera: false,
        }
    }
    fn matches(&self, view: usize, config: usize) -> bool {
        self.view == view && self.config == config
    }
    unsafe fn layout_matches(&self, view: usize, config: usize, ingame: usize) -> bool {
        self.matches(view, config) && self.ingame == ingame && ingame_matches_config(ingame, config)
    }
    pub(crate) unsafe fn full_width(&self, view: usize, config: usize, ingame: usize) -> bool {
        if !self.layout_matches(view, config, ingame) {
            return false;
        }
        // Native toggle 7b4de5..7b4df1 changes both flags. UI layout reads
        // +9234 separately to position announcements, kills and controls.
        std::ptr::write((ingame + INGAME_FULL_WIDTH) as *mut u8, 1);
        std::ptr::write((config + CONFIG_FULL_WIDTH) as *mut u8, 1);
        true
    }
    pub(crate) unsafe fn restore(&self, view: usize, config: usize, ingame: usize) -> bool {
        if !self.layout_matches(view, config, ingame) {
            return false;
        }
        std::ptr::copy_nonoverlapping(
            self.original.as_ptr(),
            (config + CONFIG_CAMERA) as *mut u8,
            16,
        );
        std::ptr::write((config + CONFIG_VISION) as *mut u8, self.original_vision);
        // Released from AI control: the layout is the spectator's already
        // (they may have toggled it, e.g. to reach "view result").
        if !self.ai_camera {
            std::ptr::write(
                (config + CONFIG_FULL_WIDTH) as *mut u8,
                self.original_full_width,
            );
            std::ptr::write(
                (ingame + INGAME_FULL_WIDTH) as *mut u8,
                self.original_ui_full_width,
            );
        }
        true
    }
}
pub(crate) static CAMERA_LEASE: std::sync::Mutex<Option<CameraLease>> = std::sync::Mutex::new(None);
pub(crate) fn reset_session() {
    if let Ok(mut lease) = CAMERA_LEASE.lock() {
        *lease = None;
    }
    // A new session starts with the game's own window and margins: the
    // last owned viewer may have left them at the mod's (1.7.7-dev3).
    // SAFETY: the client thread, the one that runs every viewer update.
    unsafe { set_margins(false) };
}
pub(crate) unsafe fn camera_frame(
    view: usize,
    config: usize,
) -> Option<crate::camera::CameraFrame> {
    use crate::camera::{CameraFrame, Rect};
    if std::ptr::read((view + VIEW_HIDDEN) as *const u8) != 0 {
        return None;
    }
    let f = |offset| std::ptr::read_unaligned((view + offset) as *const f32);
    let wide = std::ptr::read((config + CONFIG_FULL_WIDTH) as *const u8) != 0;
    let left = std::ptr::read((config + CONFIG_COMPACT_SIDE) as *const u8) != 0;
    // Viewport follows the renderer's full-width window (`battlefield`): the
    // game's 1920 x 974 at y 50, or the whole screen while the mod holds it.
    // Minimap geometry matches the reviewed render/input operand plan,
    // including custom placement.
    let viewport = if wide {
        crate::battlefield::viewport(BATTLEFIELD_FULL.load(Ordering::Acquire))
    } else {
        Rect {
            x: if left { f(0xf8) } else { 942. },
            y: f(0xfc),
            w: f(0x100),
            h: f(0x104),
        }
    };
    let custom = (std::ptr::read_unaligned((view + VIEW_MINIMAP_PLACEMENT) as *const u32) == 1)
        .then(|| (f(VIEW_MINIMAP_PLACEMENT + 4), f(VIEW_MINIMAP_PLACEMENT + 8)));
    let minimap = crate::minimap::content_rect(wide, left, custom);
    let frame = CameraFrame {
        viewport,
        minimap,
        center: (f(VIEW_CENTER), f(VIEW_CENTER + 4)),
        extent: (f(VIEW_EXTENT), f(VIEW_EXTENT + 4)),
        zoom: f(VIEW_ZOOM),
    };
    frame.valid().then_some(frame)
}
pub(crate) unsafe fn restore_camera(
    view: usize,
    config: usize,
    ingame: Option<usize>,
    shared: &Shared,
) {
    let Some(ingame) = ingame else { return };
    if let Ok(mut lease) = CAMERA_LEASE.lock() {
        if lease
            .as_ref()
            .is_some_and(|l| l.layout_matches(view, config, ingame))
        {
            let saved = lease.take().unwrap();
            saved.restore(view, config, ingame);
            shared.logger.write(&format!(
                "VISION restored original={} on release; LAYOUT restored full_width={} ui_full_width={}",
                saved.original_vision, saved.original_full_width, saved.original_ui_full_width
            ));
            // Keys released while owned must not revive an old pan velocity.
            std::ptr::write_unaligned((view + VIEW_PAN_VELOCITY) as *mut u64, 0);
            shared.camera.reset();
            shared
                .logger
                .write("CAMERA native camera selection restored on release");
        }
    }
}
/// The camera in the game's follow mode (2) on the champion of (side,
/// lane), as the camera update looks him up in the viewer (1.7.2-dev8; the
/// same write as until 1.7.2-dev3), and the view's snap flag set so the
/// update takes his drawn position as the centre: read from the code, the
/// update copies `[view + VIEW_FOLLOW_SNAP]` at its start and, in follow
/// mode, skips the easing (and its 3-unit dead zone) when it is set
/// (0.7.1 `0x2c6d67f`, 0.7.0 `0x2f24a9f`: `or bpl, r8b; jne`); the game
/// rewrites the flag itself at the end of the update.
pub(crate) unsafe fn set_follow_config(view: usize, config: usize, side: usize, lane: u32) {
    // CURRENT 1fcfd5d reads +20 team and +1c lane to look up its player map.
    // Native own-mid shortcut cb020e writes the same pair (team, lane=2).
    std::ptr::write_unaligned((config + CONFIG_CAMERA) as *mut u32, 2);
    std::ptr::write_unaligned((config + CONFIG_CAMERA + 4) as *mut u32, lane);
    std::ptr::write_unaligned((config + CONFIG_CAMERA + 8) as *mut usize, side);
    std::ptr::write((view + VIEW_FOLLOW_SNAP) as *mut u8, 1);
}
/// The camera in the game's free mode (1), centred on `at`, kept on the map
/// (`camera::on_map`). Free mode takes the target as the centre with no
/// easing. Superseded 2026-11-05 (1.7.2-dev8): 1.7.2-dev4 to dev7 followed
/// through this too, with the simulation's position, which jittered.
pub(crate) unsafe fn set_free_config(config: usize, at: (f32, f32)) {
    let (x, y) = crate::camera::on_map(at);
    std::ptr::write_unaligned((config + CONFIG_CAMERA) as *mut u32, 1);
    std::ptr::write_unaligned((config + CONFIG_CAMERA + 4) as *mut f32, x);
    std::ptr::write_unaligned((config + CONFIG_CAMERA + 8) as *mut f32, y);
}
/// The addresses of the game's two map-edge numbers (`MAP_EDGE_WRITES`),
/// once the camera family is installed and their instructions held the
/// expected bytes.
pub(crate) static MAP_EDGE_AT: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
/// The minimap's writable map-scale block and its reviewed values, once the
/// minimap family is installed (`minimap::native::scale_block`).
pub(crate) static MINIMAP_SCALES: OnceLock<(usize, Vec<[f32; 4]>)> = OnceLock::new();
/// Reads the game's map edge (`map_edge`). Another mod may change the
/// numbers at any time before a match (Summoner's Rift does when it
/// loads), so it is read every frame: two reads of the game's code.
unsafe fn refresh_map_edge(shared: &Shared) {
    let [a, b] = [&MAP_EDGE_AT[0], &MAP_EDGE_AT[1]].map(|at| at.load(Ordering::Acquire));
    if a == 0 || b == 0 {
        return;
    }
    let [x, y] = [a, b].map(|at| std::ptr::read_volatile(at as *const i32));
    // A square map: both numbers agree, or neither is believed.
    if x != y || x <= 0 {
        return;
    }
    if crate::map_edge::set(x as u64) {
        if let Some((block, scales)) = MINIMAP_SCALES.get() {
            let bytes = crate::minimap::native::scale_block(scales, crate::map_edge::world());
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), *block as *mut u8, bytes.len());
        }
        shared.logger.write(&format!(
            "MAP EDGE world={} (base {}): clicks, minimap, aim and pings use it; the mod's wall grid only on the base map",
            crate::map_edge::world(),
            crate::map_edge::BASE
        ));
    }
}
/// The address of the mod's two camera margin floats, once the camera
/// family is installed (`camera_margin`).
pub(crate) static CAMERA_MARGINS: AtomicUsize = AtomicUsize::new(0);
/// The camera update's map margin for this viewer update: the game's own
/// unless the mod owns the camera (a bound lease outside AI control).
/// Written on the client thread, the only one that runs the camera update.
pub(crate) unsafe fn set_margins(owned: bool) {
    set_battlefield(owned);
    let block = CAMERA_MARGINS.load(Ordering::Acquire);
    if block == 0 {
        return;
    }
    for (i, value) in crate::camera_margin::values(owned).into_iter().enumerate() {
        std::ptr::write_volatile((block + 4 * i) as *mut f32, value);
    }
}
/// Whether viewer `view` may write the margins and the battlefield window:
/// the lease's viewer while a lease is held, any viewer otherwise.
fn owns_window(view: usize) -> bool {
    CAMERA_LEASE
        .lock()
        .map_or(true, |l| l.as_ref().is_none_or(|l| l.view == view))
}
/// The address of the mod's battlefield window block, once the camera
/// family is installed (`battlefield`).
pub(crate) static BATTLEFIELD: AtomicUsize = AtomicUsize::new(0);
/// The block holds the whole screen (read by `camera_frame` and the HUD).
pub(crate) static BATTLEFIELD_FULL: AtomicBool = AtomicBool::new(false);
/// Writes the window's size and top into the block (`battlefield`).
pub(crate) unsafe fn write_battlefield(block: usize, full: bool) {
    let v = crate::battlefield::values(full);
    for (offset, values) in [
        (crate::battlefield::SIZE_OFFSET, v.size),
        (crate::battlefield::TOP_OFFSET, v.top),
    ] {
        for (i, value) in values.into_iter().enumerate() {
            std::ptr::write_volatile((block + offset + 4 * i) as *mut f32, value);
        }
    }
}
/// The battlefield window for this viewer update: the whole screen while
/// the mod owns the camera, else the game's own. Client thread only, like
/// `set_margins`.
pub(crate) unsafe fn set_battlefield(owned: bool) {
    let block = BATTLEFIELD.load(Ordering::Acquire);
    if block == 0 {
        return;
    }
    if BATTLEFIELD_FULL.swap(owned, Ordering::AcqRel) != owned {
        write_battlefield(block, owned);
    }
}
/// `set_free_config`, remembered for `recentre_at_border`.
unsafe fn keep_free(config: usize, at: (f32, f32)) {
    set_free_config(config, at);
    if let Ok(mut target) = FREE_TARGET.lock() {
        *target = Some(crate::camera::on_map(at));
    }
}
/// The followed champion's entity id for this viewer update (0: none).
static FOLLOW_ACTOR: AtomicUsize = AtomicUsize::new(0);
/// The free camera's centre the mod set for this viewer update.
static FREE_TARGET: std::sync::Mutex<Option<(f32, f32)>> = std::sync::Mutex::new(None);
/// After the viewer update, while the mod drives the camera: the camera
/// where the mod put it. A map mod may clamp the camera to its map after
/// the game's update (2026-11-27: Summoner's Rift keeps the whole view on
/// its map, and writes the clamped centre into the free camera's target),
/// which undoes the mod's margin (`camera_margin`): a locked camera left
/// the champion off centre along every border, and unlocking snapped the
/// camera back. A free centre the mod set is put back, with the target.
/// Following, only an axis on which the champion stands within half a view
/// of the border is set, from his drawn position (`sprite_draw`: the last
/// frame's drawing, one frame behind); elsewhere the game's own follow is
/// left as it is. On the base map both writes change nothing.
pub(crate) unsafe fn recentre_at_border(view: usize, config: usize) {
    let free = FREE_TARGET.lock().ok().and_then(|mut t| t.take());
    if let Some((x, y)) = free {
        std::ptr::write_unaligned((view + VIEW_CENTER) as *mut f32, x);
        std::ptr::write_unaligned((view + VIEW_CENTER + 4) as *mut f32, y);
        if std::ptr::read_unaligned((config + CONFIG_CAMERA) as *const u32) == 1 {
            std::ptr::write_unaligned((config + CONFIG_CAMERA + 4) as *mut f32, x);
            std::ptr::write_unaligned((config + CONFIG_CAMERA + 8) as *mut f32, y);
        }
    }
    let actor = FOLLOW_ACTOR.swap(0, Ordering::Relaxed);
    if actor == 0 {
        return;
    }
    let Some(frame) = camera_frame(view, config) else {
        return;
    };
    let Some((drawn, _)) = crate::native_adapter::sprite_draw(actor) else {
        return;
    };
    let half = (
        frame.viewport.w / 2. * frame.extent.0 / 2048.,
        frame.viewport.h / 2. * frame.extent.1 / 2048.,
    );
    let edge = crate::map_edge::units();
    let near = |v: f32, half: f32| v.is_finite() && (v < half + 1. || v > edge - half - 1.);
    if near(drawn.0, half.0) {
        std::ptr::write_unaligned((view + VIEW_CENTER) as *mut f32, drawn.0);
    }
    if near(drawn.1, half.1) {
        std::ptr::write_unaligned((view + VIEW_CENTER + 4) as *mut f32, drawn.1);
    }
}
pub(crate) unsafe fn prepare_camera(
    view: usize,
    config: usize,
    ingame: usize,
    mode: ViewMode,
    dt: f32,
    shared: &Shared,
) {
    FOLLOW_ACTOR.store(0, Ordering::Relaxed);
    if let Ok(mut target) = FREE_TARGET.lock() {
        *target = None;
    }
    // Bind before reading the viewport, including the bootstrap frame. The
    // spectator's compact preference can survive into a different match.
    if let Ok(mut lease) = CAMERA_LEASE.lock() {
        if lease.is_none() {
            let saved = CameraLease::capture(view, config, ingame);
            shared.logger.write(&format!(
                "CAMERA BOUND; LAYOUT original_full_width={} original_ui_full_width={} owned_full_width=1 owned_ui_full_width=1; native full-screen UI layout retained",
                saved.original_full_width, saved.original_ui_full_width
            ));
            *lease = Some(saved);
            // The zoom the player last chose, at every match's start.
            let zoom = crate::settings::option("camera_zoom") as f32;
            if (0.5..=3.).contains(&zoom) {
                std::ptr::write_unaligned((view + VIEW_ZOOM) as *mut f32, zoom);
                shared
                    .logger
                    .write(&format!("CAMERA ZOOM remembered={zoom}"));
            }
        }
        let Some(saved) = lease.as_mut() else {
            return;
        };
        if shared.timing.phase() == Some(crate::native_timing::Phase::Ai) {
            // AI control: the spectator's camera, vision and layout come
            // back once, then the game's own toggles (full screen F and its
            // button) work; full screen is forced again on taking control.
            if saved.layout_matches(view, config, ingame) && !saved.ai_camera {
                std::ptr::copy_nonoverlapping(
                    saved.original.as_ptr(),
                    (config + CONFIG_CAMERA) as *mut u8,
                    16,
                );
                std::ptr::write((config + CONFIG_VISION) as *mut u8, saved.original_vision);
                std::ptr::write(
                    (config + CONFIG_FULL_WIDTH) as *mut u8,
                    saved.original_full_width,
                );
                std::ptr::write(
                    (ingame + INGAME_FULL_WIDTH) as *mut u8,
                    saved.original_ui_full_width,
                );
                saved.ai_camera = true;
                saved.effective_vision = u8::MAX;
            }
            return;
        }
        if !saved.full_width(view, config, ingame) {
            return;
        }
        saved.ai_camera = false;
    } else {
        return;
    }
    if mode == ViewMode::Bootstrap {
        return;
    }
    let notches = crate::wheel::take();
    if notches != 0 {
        let current = std::ptr::read_unaligned((view + VIEW_ZOOM) as *const f32);
        if let Some(zoom) = crate::wheel::zoom(current, notches) {
            std::ptr::write_unaligned((view + VIEW_ZOOM) as *mut f32, zoom);
            crate::settings::set_option("camera_zoom", f64::from(zoom));
            shared.logger.write(&format!(
                "CAMERA WHEEL notches={notches} zoom={current}->{zoom}"
            ));
        }
    }
    let Some((target, champion)) = shared.movement.camera_target() else {
        return;
    };
    let Some(frame) = camera_frame(view, config) else {
        return;
    };
    if let Ok(mut lease) = CAMERA_LEASE.lock() {
        if !lease.as_ref().is_some_and(|l| l.matches(view, config)) {
            return;
        }
        if let Some(value) = shared.camera.vision().native(target.side) {
            let saved = lease.as_mut().expect("camera lease bound");
            if saved.effective_vision != value {
                shared.logger.write(&format!(
                    "VISION controlled_side={} original={} mode={:?} effective={value}",
                    target.side,
                    saved.original_vision,
                    shared.camera.vision()
                ));
                saved.effective_vision = value;
            }
            std::ptr::write((config + CONFIG_VISION) as *mut u8, value);
        }
    } else {
        return;
    }
    std::ptr::write_unaligned((view + VIEW_PAN_VELOCITY) as *mut u64, 0);
    let native_mode = std::ptr::read_unaligned((config + CONFIG_CAMERA) as *const u32);
    // In free mode +4/+8 are the target the game last centred on.
    let native = crate::camera::NativeCamera {
        mode: native_mode,
        target: (native_mode == 1).then(|| {
            (
                std::ptr::read_unaligned((config + CONFIG_CAMERA + 4) as *const f32),
                std::ptr::read_unaligned((config + CONFIG_CAMERA + 8) as *const f32),
            )
        }),
    };
    let request = shared.camera.step(
        frame,
        native,
        crate::platform_input::poll(),
        target.player,
        champion,
        mode == ViewMode::Running,
        dt,
        &shared.logger,
    );
    match request {
        Some(crate::camera::Request::Free(at)) => keep_free(config, at),
        Some(crate::camera::Request::Follow(player, _)) => {
            if champion.is_none() || player != target.player {
                return;
            }
            set_follow_config(view, config, target.side, target.lane as u32);
            FOLLOW_ACTOR.store(shared.abilities.observed_actor(), Ordering::Relaxed);
        }
        // Nothing to change; a free target is still kept on the map.
        None if native_mode == 1 => {
            if let Some(at) = native.target {
                keep_free(config, at);
            }
        }
        None => {}
    }
}

pub(crate) unsafe extern "system" fn worker_hook(
    output: usize,
    sender: usize,
    third: usize,
    fourth: usize,
) {
    STOP_TICKET.set(None);
    WORKER_ENTRIES.fetch_add(1, Ordering::Relaxed);
    let original: WorkerFn = std::mem::transmute(ORIGINAL_WORKER.load(Ordering::Acquire));
    // Publish before counting or waiting. This call site is AFTER runner,
    // highlights and highlight-segments write guards have been released.
    crate::perf::worker_thread();
    let tick = crate::perf::time(crate::perf::Section::WorkerSend);
    let send = crate::worker_watch::hook(crate::worker_watch::Step::Send);
    original(output, sender, third, fourth);
    drop(send);
    drop(tick);
    let _after = crate::perf::time(crate::perf::Section::WorkerAfterSend);
    if let Some(shared) = SHARED.get() {
        if catch_unwind(AssertUnwindSafe(|| {
            let (accepted, trace) = shared.timing.hook_entry(true, &shared.logger);
            if trace {
                capture_trace("native worker entrance", &shared.logger);
            }
            if accepted {
                // Native be4710 checks the same niche sentinel: -1 means
                // successful send; other values carry the unsent frame.
                let sent = std::ptr::read_unaligned(output as *const usize) == usize::MAX;
                if sent {
                    shared.timing.after_publication(sender, &shared.logger);
                } else {
                    shared
                        .timing
                        .cancel("Native frame send failed", &shared.logger);
                }
            }
        }))
        .is_err()
        {
            shared.timing.cancel("Worker adapter panic", &shared.logger);
        }
    }
}

/// Snapshot only these playback fields; their borrow belongs to the
/// native caller and spans this call. Restore before that borrow is released.
/// Only the fields the plan overwrote are put back, so a value the game
/// writes to a field left alone (the speed in AI control) is kept.
pub(crate) struct PlaybackOverride {
    config: usize,
    plan: crate::native_timing::PlaybackPlan,
    pub(crate) sync: u8,
    pub(crate) mode: u32,
    pub(crate) speed: u32,
    pub(crate) paused: u8,
}
/// The four playback fields as the game has them (sync, mode, speed bits,
/// paused), read only.
pub(crate) unsafe fn playback_fields(config: usize) -> (u8, u32, u32, u8) {
    (
        std::ptr::read(config as *const u8),
        std::ptr::read_unaligned((config + 0x10) as *const u32),
        std::ptr::read_unaligned((config + 0x14) as *const u32),
        std::ptr::read((config + CONFIG_PAUSED) as *const u8),
    )
}
impl PlaybackOverride {
    pub(crate) unsafe fn apply(config: usize, plan: crate::native_timing::PlaybackPlan) -> Self {
        let (sync, mode, speed, paused) = playback_fields(config);
        let snapshot = Self {
            config,
            plan,
            sync,
            mode,
            speed,
            paused,
        };
        // Sync off and mode 0 in every phase; mode 0 keeps the game's
        // highlight button dead in AI control (the author, 2026-10-22).
        std::ptr::write(config as *mut u8, 0);
        std::ptr::write_unaligned((config + 0x10) as *mut u32, 0);
        // AI control follows the game's speed buttons (1.5.1-dev1); control
        // always plays at 1x.
        if plan.force_speed {
            std::ptr::write_unaligned((config + 0x14) as *mut f32, 1.0);
        }
        // AI spectator pause remains usable. On reclaim, the coordinator's
        // own Running/Paused phase drives playback even if AI was paused.
        if plan.clear_pause {
            std::ptr::write((config + CONFIG_PAUSED) as *mut u8, 0);
        }
        snapshot
    }
}
impl Drop for PlaybackOverride {
    fn drop(&mut self) {
        unsafe {
            std::ptr::write(self.config as *mut u8, self.sync);
            std::ptr::write_unaligned((self.config + 0x10) as *mut u32, self.mode);
            if self.plan.force_speed {
                std::ptr::write_unaligned((self.config + 0x14) as *mut u32, self.speed);
            }
            if self.plan.clear_pause {
                std::ptr::write((self.config + CONFIG_PAUSED) as *mut u8, self.paused);
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe extern "system" fn view_hook(
    view: usize,
    ui: usize,
    system: usize,
    config: usize,
    assets: usize,
    systems: usize,
    tps: usize,
    ingame_node: usize,
    dt: f32,
) {
    // Includes the native view update itself (0.65 timing).
    let _t = crate::perf::time(crate::perf::Section::Viewer);
    view_hook_body(
        view,
        ui,
        system,
        config,
        assets,
        systems,
        tps,
        ingame_node,
        dt,
    );
    if let Some(shared) = SHARED.get() {
        refresh_map_edge(shared);
        // Native text is resolved after the original update, while this
        // viewer's Assets borrow is still live. The adapter owns no pointers.
        if installed(family::TOOLTIPS) {
            tooltips::resolve_pending(view, assets, shared);
            tooltips::resolve_items(view, assets, shared);
        }
    }
}
/// The session's entrance check for this viewer update (a diagnostic
/// trace when asked); a panic in it cancels control and refuses it.
fn entrance_accepted(shared: &Shared) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let (accepted, trace) = shared.timing.hook_entry(false, &shared.logger);
        if trace {
            capture_trace("native viewer entrance", &shared.logger);
        }
        accepted
    }))
    .unwrap_or_else(|_| {
        shared
            .timing
            .cancel("Viewer entrance diagnostic panic", &shared.logger);
        false
    })
}
/// What this viewer update does (native, bootstrap, paused or running),
/// from the played and queued counts; a panic cancels control (native).
fn view_mode(shared: &Shared, view: usize, played: usize, queued: usize) -> ViewMode {
    catch_unwind(AssertUnwindSafe(|| {
        shared
            .timing
            .before_view(view, played, queued, &shared.logger)
    }))
    .unwrap_or_else(|_| {
        shared.timing.cancel("Viewer adapter panic", &shared.logger);
        ViewMode::Native
    })
}
/// AI control: the speed field becomes the pacing multiplier, and each
/// change of the four raw fields (sync, mode, speed, paused) is logged
/// at Verbose; a panic cancels control.
fn note_spectator_fields(shared: &Shared, fields: (u8, u32, u32, u8)) {
    let (sync, playback_mode, speed, paused) = fields;
    if catch_unwind(AssertUnwindSafe(|| {
        shared
            .timing
            .spectator_fields(sync, playback_mode, speed, paused, &shared.logger)
    }))
    .is_err()
    {
        shared
            .timing
            .cancel("Spectator speed diagnostic panic", &shared.logger);
    }
}
/// After the viewer's update: what it played and what is left queued go
/// to the session; a panic cancels control.
fn acknowledge_view(
    shared: &Shared,
    mode: ViewMode,
    queued: usize,
    remaining: usize,
    played_after: usize,
) {
    if catch_unwind(AssertUnwindSafe(|| {
        shared
            .timing
            .after_view(mode, queued, remaining, played_after, &shared.logger)
    }))
    .is_err()
    {
        shared
            .timing
            .cancel("Viewer acknowledgement panic", &shared.logger);
    }
}
/// The dt of this viewer update, and the viewer's frame clock: zero while
/// bootstrapping or paused; while running, the time the last frames could
/// not play comes back a little each frame and dt follows the pacing lead.
unsafe fn frame_dt(
    view: usize,
    mode: ViewMode,
    untouched: bool,
    tps: usize,
    dt: f32,
    shared: &Shared,
) -> f32 {
    match mode {
        ViewMode::Bootstrap => {
            std::ptr::write_unaligned((view + VIEW_FRAME_CLOCK) as *mut f32, 0.0);
            1.0 / tps as f32
        }
        ViewMode::Paused => {
            std::ptr::write_unaligned((view + VIEW_FRAME_CLOCK) as *mut f32, 0.0);
            0.0
        }
        // Untouched: the frame is only timed for the PACING line (the lead
        // stays fixed); the clock and dt are the game's.
        ViewMode::Running if untouched => {
            shared.timing.frame_time(tps, &shared.logger);
            dt
        }
        // The viewer plays what is queued; the worker's lead follows the
        // frame rate so that a slow client still plays every tick.
        ViewMode::Running => {
            let lead = shared.timing.frame_time(tps, &shared.logger);
            // Time the last frames could not play (the queue ran empty)
            // comes back a little each frame, not two ticks at once.
            let clock = (view + VIEW_FRAME_CLOCK) as *mut f32;
            let ticks = std::ptr::read_unaligned(clock) * tps as f32;
            std::ptr::write_unaligned(clock, shared.timing.smooth_clock(ticks) / tps as f32);
            dt.min(lead.max(2) as f32 / tps as f32)
        }
        ViewMode::Native => dt,
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn view_hook_body(
    view: usize,
    ui: usize,
    system: usize,
    config: usize,
    assets: usize,
    systems: usize,
    tps: usize,
    ingame_node: usize,
    dt: f32,
) {
    VIEW_ENTRIES.fetch_add(1, Ordering::Relaxed);
    let original: ViewFn = std::mem::transmute(ORIGINAL_VIEW.load(Ordering::Acquire));
    // The game's own update for this viewer, with the frame's dt.
    let run = |dt: f32| {
        original(
            view,
            ui,
            system,
            config,
            assets,
            systems,
            tps,
            ingame_node,
            dt,
        )
    };
    let Some(shared) = SHARED.get() else {
        run(dt);
        return;
    };
    let accepted = entrance_accepted(shared);
    // The game's own camera margin and battlefield window unless this
    // update's camera is owned (set again after `prepare_camera`). While a
    // camera lease is held, only its viewer writes them: a match left
    // mid-way keeps running its own viewer in the background, and its reset
    // won the frame (seen in game 2026-11-25: the second match lost the full
    // screen; that the game draws after every viewer has run is a guess that
    // fits the log). With no lease every viewer resets them, as before.
    let writes_window = owns_window(view);
    if writes_window {
        set_margins(false);
    }
    // Camera, vision and the full-screen layout lease are their own family:
    // without it the viewer only paces frames and leaves the spectator's
    // camera and layout alone.
    let camera = installed(family::CAMERA);
    let ingame = if camera {
        ingame_ui_from_node(ingame_node, config)
    } else {
        None
    };
    let capture = |shared: &Shared| {
        if camera {
            if let Some(frame) = camera_frame(view, config) {
                shared.camera.capture(frame);
            }
        }
    };
    if !accepted {
        restore_camera(view, config, ingame, shared);
        run(dt);
        capture(shared);
        return;
    }
    let played = std::ptr::read_unaligned((view + VIEW_PLAYED) as *const usize);
    let queued = std::ptr::read_unaligned((view + 0x70) as *const usize);
    let mode = view_mode(shared, view, played, queued);
    if mode == ViewMode::Native {
        restore_camera(view, config, ingame, shared);
        run(dt);
        capture(shared);
        return;
    }
    if tps != 60 || queued > 10000 {
        shared.timing.cancel(
            "Unexpected viewer frame rate or queue layout",
            &shared.logger,
        );
        restore_camera(view, config, ingame, shared);
        run(dt);
        return;
    }
    let Some(ingame_ui) = ingame.or((!camera).then_some(0)) else {
        shared.timing.cancel(
            "Native full-screen UI/config identity unavailable",
            &shared.logger,
        );
        restore_camera(view, config, ingame, shared);
        run(dt);
        return;
    };
    // `perf_pacing_off` (a diagnosis switch, latched per match): a running
    // frame goes to the game's update as the game has it, with no
    // playback-field override, no frame-clock write and its own dt.
    let untouched = shared.timing.untouched(mode);
    let snapshot =
        (!untouched).then(|| PlaybackOverride::apply(config, shared.timing.playback_plan()));
    let (sync, playback_mode, speed, paused) = match &snapshot {
        Some(s) => (s.sync, s.mode, s.speed, s.paused),
        None => playback_fields(config),
    };
    note_spectator_fields(shared, (sync, playback_mode, speed, paused));
    if camera
        && catch_unwind(AssertUnwindSafe(|| {
            prepare_camera(view, config, ingame_ui, mode, dt, shared)
        }))
        .is_err()
    {
        shared.timing.cancel("Camera adapter panic", &shared.logger);
        restore_camera(view, config, ingame, shared);
    }
    if camera && writes_window {
        set_margins(
            CAMERA_LEASE
                .lock()
                .is_ok_and(|l| l.as_ref().is_some_and(|l| !l.ai_camera)),
        );
    }
    let actual_dt = frame_dt(view, mode, untouched, tps, dt, shared);
    run(actual_dt);
    drop(snapshot);
    if camera && catch_unwind(AssertUnwindSafe(|| recentre_at_border(view, config))).is_err() {
        shared.timing.cancel("Camera adapter panic", &shared.logger);
    }
    // Reassert after the viewer too, before render/camera capture, without
    // recapturing our own forced value as the spectator's preference.
    if camera {
        if let Ok(lease) = CAMERA_LEASE.lock() {
            if let Some(saved) = lease.as_ref().filter(|l| !l.ai_camera) {
                saved.full_width(view, config, ingame_ui);
            }
        }
    }
    capture(shared);
    let remaining = std::ptr::read_unaligned((view + 0x70) as *const usize);
    let played_after = std::ptr::read_unaligned((view + VIEW_PLAYED) as *const usize);
    if mode != ViewMode::Running {
        std::ptr::write_unaligned((view + VIEW_FRAME_CLOCK) as *mut f32, 0.0);
    }
    acknowledge_view(shared, mode, queued, remaining, played_after);
}
