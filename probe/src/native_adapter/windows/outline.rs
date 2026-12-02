//! Hover/target sprite outlines: the native render-command hook and extra
//! outline passes.
use super::*;

pub(crate) static ORIGINAL_SHADER: AtomicUsize = AtomicUsize::new(0);
pub(crate) static ORIGINAL_OUTLINE: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_READY: AtomicBool = AtomicBool::new(false);
pub(crate) static OUTLINE_TARGETS: std::sync::Mutex<OutlineTargets> =
    std::sync::Mutex::new(OutlineTargets {
        hover: None,
        attack: None,
        click: None,
    });
pub(crate) static OUTLINE_MATCHES: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_HOVER_DRAWS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_TARGET_DRAWS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_CLICK_DRAWS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_ID_MISSES: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_UNSUPPORTED: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_MIXED: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_BAD_VEC: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_NO_SPRITE: AtomicUsize = AtomicUsize::new(0);
pub(crate) static OUTLINE_TAG_COUNTS: [AtomicUsize; 20] = [const { AtomicUsize::new(0) }; 20];
pub(crate) static OUTLINE_UNKNOWN_TAG: AtomicUsize = AtomicUsize::new(usize::MAX);
pub(crate) fn clear_outline_targets() {
    if let Ok(mut targets) = OUTLINE_TARGETS.lock() {
        *targets = OutlineTargets::default();
    }
}
pub(crate) fn set_outline_targets(targets: OutlineTargets) {
    // Publish both identities, positions and teams together with no
    // intermediate empty target. Rendering copies and releases the lock
    // before calling any native renderer or command setter.
    if let Ok(mut current) = OUTLINE_TARGETS.lock() {
        *current = targets;
    }
}
pub(crate) fn outline_status(logger: &Logger) {
    let tags = OUTLINE_TAG_COUNTS
        .iter()
        .enumerate()
        .filter_map(|(tag, counter)| {
            let count = counter.swap(0, Ordering::Relaxed);
            (count != 0).then(|| {
                if tag == 19 {
                    format!(
                        "Unknown({:#x}):{count}",
                        OUTLINE_UNKNOWN_TAG.load(Ordering::Relaxed)
                    )
                } else {
                    format!("{}:{count}", outline_command_name(tag))
                }
            })
        })
        .collect::<Vec<_>>()
        .join(",");
    logger.write(&format!(
        "OUTLINE status={} hover_offset=1.2 drawn={} hover_drawn={} target_drawn={} click_drawn={} near_id_misses={} unsupported={} mixed={} bad_vec={} no_sprite={} commands=[{}]",
        OUTLINE_READY.load(Ordering::Relaxed),
        OUTLINE_MATCHES.swap(0, Ordering::Relaxed),
        OUTLINE_HOVER_DRAWS.swap(0, Ordering::Relaxed),
        OUTLINE_TARGET_DRAWS.swap(0, Ordering::Relaxed),
        OUTLINE_CLICK_DRAWS.swap(0, Ordering::Relaxed),
        OUTLINE_ID_MISSES.swap(0, Ordering::Relaxed),
        OUTLINE_UNSUPPORTED.swap(0, Ordering::Relaxed),
        OUTLINE_MIXED.swap(0, Ordering::Relaxed),
        OUTLINE_BAD_VEC.swap(0, Ordering::Relaxed),
        OUTLINE_NO_SPRITE.swap(0, Ordering::Relaxed),
        tags,
    ));
}
pub(crate) type ShaderFn = unsafe extern "system" fn(usize, usize, *const u8, usize) -> usize;
pub(crate) type OutlineRenderFn =
    unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize) -> usize;
pub(crate) type FloatParamFn =
    unsafe extern "system" fn(usize, usize, *const u8, usize, f32) -> usize;
pub(crate) type ColorParamFn =
    unsafe extern "system" fn(usize, usize, *const u8, usize, usize) -> usize;

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(crate) struct NativeCommandVec {
    pub(crate) capacity: usize,
    pub(crate) pointer: usize,
    pub(crate) length: usize,
}
// Source type and 0xd0-byte stride are checked against the game's own
// Vec grow sites. The alignment also satisfies the temporary command ABI.
#[repr(C, align(16))]
pub(crate) struct NativeCommand(pub(crate) [u8; 0xd0]);
pub(crate) const COMMAND_SIZE: usize = std::mem::size_of::<NativeCommand>();
pub(crate) const MAX_BODY_COMMANDS: usize = 64;
pub(crate) type DropCommandFn = unsafe extern "system" fn(usize);

pub(crate) fn outline_command_name(tag: usize) -> &'static str {
    [
        "SetCamera",
        "SetImageScale",
        "Svg",
        "Sprite",
        "NinePatch",
        "Mesh",
        "SpriteInstance",
        "Text",
        "DrawLine",
        "DrawLineEx",
        "RoundingBox",
        "FogOverlay",
        "Circle",
        "AnnularSector",
        "FilledPath",
        "StartMaskingLayer",
        "ApplyMaskingLayer",
        "AdjustCanvas",
        "RestoreCanvas",
    ]
    .get(tag)
    .copied()
    .unwrap_or("Unknown")
}

pub(crate) unsafe fn command_tag(command: *const u8) -> u64 {
    let raw = std::ptr::read_unaligned(command as *const u64);
    if raw & (1 << 63) != 0 {
        raw ^ (1 << 63)
    } else {
        7
    }
}
pub(crate) unsafe fn valid_command_vec(vector: NativeCommandVec) -> bool {
    vector.length <= MAX_BODY_COMMANDS
        && vector.capacity >= vector.length
        && vector.capacity <= 128
        && (vector.capacity == 0 || (vector.pointer >= 0x10000 && vector.pointer.is_multiple_of(8)))
}
/// A canvas transform (move, mirror, rotate, scale) and the restore that
/// ends it: read from the drawing backend's jump table (0.7.4 handlers
/// 0xf60b6 and 0xf6929, 2026-11-26). Neither owns memory. A mod may draw a
/// unit's sprites between them (2026-11-27: Summoner's Rift scales its own
/// minion and monster art so); the outline passes keep them around their
/// sprites, so each pass is drawn in the same canvas.
const TAG_TRANSFORM: u64 = 18;
const TAG_RESTORE: u64 = 19;
pub(crate) unsafe fn supported_outline_commands(vector: NativeCommandVec) -> bool {
    (0..vector.length)
        .all(|i| command_tag((vector.pointer + i * COMMAND_SIZE) as *const u8) <= TAG_RESTORE)
}
pub(crate) unsafe fn record_outline_commands(vector: NativeCommandVec) {
    for i in 0..vector.length {
        let tag = command_tag((vector.pointer + i * COMMAND_SIZE) as *const u8) as usize;
        if tag > 18 {
            OUTLINE_UNKNOWN_TAG.store(tag, Ordering::Relaxed);
        }
        OUTLINE_TAG_COUNTS[tag.min(19)].fetch_add(1, Ordering::Relaxed);
    }
}
pub(crate) unsafe fn sprite_count(vector: NativeCommandVec) -> usize {
    (0..vector.length)
        .filter(|i| command_tag((vector.pointer + i * COMMAND_SIZE) as *const u8) == 3)
        .count()
}
/// Consume an independently rendered pass: move sprites, and the canvas
/// transforms and restores around them, to the supplied destination and
/// drop every other known command through the game. With no destination,
/// drop all commands for a normal-drawing fallback (a restore owns nothing
/// and is left as it is).
/// Unknown tags are never passed to a destructor that may interpret them
/// incorrectly. The caller disables the prototype on such a layout fault.
pub(crate) unsafe fn take_outline_commands(
    vector: NativeCommandVec,
    destination: Option<*mut u8>,
    drop_command: DropCommandFn,
) -> usize {
    let mut moved = 0;
    for i in 0..vector.length {
        let source = (vector.pointer + i * COMMAND_SIZE) as *const u8;
        let tag = command_tag(source);
        let kept = matches!(tag, 3 | TAG_TRANSFORM | TAG_RESTORE);
        if let Some(destination) = destination.filter(|_| kept) {
            std::ptr::copy_nonoverlapping(
                source,
                destination.add(moved * COMMAND_SIZE),
                COMMAND_SIZE,
            );
            moved += 1;
        } else if tag <= TAG_TRANSFORM {
            drop_command(source as usize);
        }
    }
    moved
}
pub(crate) unsafe fn free_command_buffer(vector: &mut NativeCommandVec, heap: *mut c_void) {
    if vector.capacity != 0 && HeapFree(heap, 0, vector.pointer as *mut c_void) == 0 {
        OUTLINE_READY.store(false, Ordering::Release);
    }
    *vector = NativeCommandVec::default();
}
pub(crate) unsafe fn discard_extra_passes(
    copies: &mut [NativeCommandVec],
    heap: *mut c_void,
    drop_command: DropCommandFn,
) {
    for copy in copies {
        // A malformed native Vec cannot be read or freed safely. Other
        // independently produced, valid passes are still released.
        if valid_command_vec(*copy) {
            take_outline_commands(*copy, None, drop_command);
            free_command_buffer(copy, heap);
        }
    }
}
pub(crate) unsafe fn rewrite_command(
    command: *mut u8,
    shader: &[u8],
    float_parameters: &[(&[u8], f32)],
    color: Option<[f32; 4]>,
) {
    let base = GetModuleHandleW(std::ptr::null()) as usize;
    let shader_fn: ShaderFn = std::mem::transmute(base + SHADER_ORIGINAL);
    let float_fn: FloatParamFn = std::mem::transmute(base + OUTLINE_FLOAT_PARAM);
    let color_fn: ColorParamFn = std::mem::transmute(base + OUTLINE_COLOR_PARAM);
    // Each setter consumes an owned command and writes its replacement.
    // Copying bytes to a temporary is a move here: the former source slot
    // is immediately overwritten and the temporary is never dropped.
    let mut temporary = std::mem::MaybeUninit::<NativeCommand>::uninit();
    let mut apply = |setter: unsafe extern "system" fn(usize, usize, *const u8, usize) -> usize,
                     name: &[u8]| {
        std::ptr::copy_nonoverlapping(command, temporary.as_mut_ptr() as *mut u8, COMMAND_SIZE);
        setter(
            command as usize,
            temporary.as_ptr() as usize,
            name.as_ptr(),
            name.len(),
        );
    };
    apply(shader_fn, shader);
    for (key, value) in float_parameters {
        std::ptr::copy_nonoverlapping(command, temporary.as_mut_ptr() as *mut u8, COMMAND_SIZE);
        float_fn(
            command as usize,
            temporary.as_ptr() as usize,
            key.as_ptr(),
            key.len(),
            *value,
        );
    }
    if let Some(color) = color {
        std::ptr::copy_nonoverlapping(command, temporary.as_mut_ptr() as *mut u8, COMMAND_SIZE);
        color_fn(
            command as usize,
            temporary.as_ptr() as usize,
            b"flash_color".as_ptr(),
            11,
            color.as_ptr() as usize,
        );
    }
}
/// A drawing scale's size, or 1 for one the outline cannot divide by.
pub(crate) fn usable_scale(v: f32) -> f32 {
    if v.is_finite() && v.abs() >= 0.05 {
        v.abs()
    } else {
        1.
    }
}
pub(crate) unsafe fn restyle_outline(
    vector: NativeCommandVec,
    pass: usize,
    weight: f32,
    color: [f32; 4],
) {
    // The scale of the canvas a sprite is drawn in: a transform's scale at
    // +0x24/+0x28 (read from the 0.7.4 handler, 2026-11-26), until its
    // restore. The nudge is divided by it, so the outline is as thick on
    // screen as on a sprite drawn in the plain canvas.
    let mut scale = (1f32, 1f32);
    for i in 0..vector.length {
        let command = (vector.pointer + i * COMMAND_SIZE) as *mut u8;
        match command_tag(command) {
            3 => {}
            TAG_TRANSFORM => {
                scale = (
                    usable_scale(*(command.add(0x24) as *const f32)),
                    usable_scale(*(command.add(0x28) as *const f32)),
                );
                continue;
            }
            TAG_RESTORE => {
                scale = (1., 1.);
                continue;
            }
            _ => continue,
        }
        rewrite_command(
            command,
            b"asset/base/shader/flash",
            &[(b"flash", 1.)],
            Some(color),
        );
        let (wx, wy) = (weight / scale.0, weight / scale.1);
        let (dx, dy) = [(-wx, 0.), (wx, 0.), (0., -wy), (0., wy)][pass];
        let x = command.add(0x78) as *mut f32;
        let y = command.add(0x7c) as *mut f32;
        *x += dx;
        *y += dy;
    }
}
/// An extra outline pass the renderer produced is usable: a valid vector of
/// supported commands with at least one sprite. A broken vector or an
/// unsupported command turns the outline off; each failure is counted.
unsafe fn extra_pass_usable(copy: NativeCommandVec) -> bool {
    if !valid_command_vec(copy) {
        OUTLINE_BAD_VEC.fetch_add(1, Ordering::Relaxed);
        OUTLINE_READY.store(false, Ordering::Release);
        return false;
    }
    if !supported_outline_commands(copy) {
        record_outline_commands(copy);
        OUTLINE_UNSUPPORTED.fetch_add(1, Ordering::Relaxed);
        OUTLINE_READY.store(false, Ordering::Release);
        return false;
    }
    if sprite_count(copy) == 0 {
        OUTLINE_NO_SPRITE.fetch_add(1, Ordering::Relaxed);
        return false;
    }
    true
}
pub(crate) unsafe extern "system" fn outline_hook(
    out: usize,
    view: usize,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
    a7: usize,
    a8: usize,
) -> usize {
    let _profile = crate::perf::work(crate::perf::Work::OutlineInclusive);
    let original: OutlineRenderFn = std::mem::transmute(ORIGINAL_OUTLINE.load(Ordering::Acquire));
    let result = original(out, view, a3, a4, a5, a6, a7, a8);
    crate::perf::hook(crate::perf::Hook::Outline);
    // Only while selection can use the draws (an atomic, before any lock),
    // and only a unit drawn at its art's size: a sprite's place in a list
    // another mod draws smaller is not its place on screen.
    let scale = shared_renderer::draw_scale(view);
    if OUTLINE_READY.load(Ordering::Acquire)
        && SELECTION_DRAWS.load(Ordering::Acquire)
        && (scale - 1.).abs() < 0.001
    {
        let _ = catch_unwind(AssertUnwindSafe(|| record_draw(out, view)));
    }
    if !OUTLINE_READY.load(Ordering::Acquire) || view < 0x10000 {
        return result;
    }
    let Ok(targets) = OUTLINE_TARGETS.lock().map(|t| *t) else {
        return result;
    };
    if targets.hover.is_none() && targets.attack.is_none() {
        return result;
    }
    // The view's own id (`VIEW_UNIT_ID`): the hash-map key at view-8 is
    // only valid for the map-owned instance, not every champion-specific
    // view copy.
    let x = std::ptr::read_unaligned((view + VIEW_UNIT_CENTER) as *const f32);
    let y = std::ptr::read_unaligned((view + VIEW_UNIT_CENTER + 4) as *const f32);
    let near = |unit: crate::combat::Unit| {
        x.is_finite()
            && y.is_finite()
            && (x - unit.position.0 as f32 / 1000.).abs() < 8.
            && (y - unit.position.1 as f32 / 1000.).abs() < 8.
    };
    if ![targets.hover, targets.attack]
        .into_iter()
        .flatten()
        .any(near)
    {
        return result;
    }
    let id = std::ptr::read_unaligned((view + VIEW_UNIT_ID) as *const usize);
    let Some((unit, role, weight)) = targets.for_unit(id, std::time::Instant::now()) else {
        OUTLINE_ID_MISSES.fetch_add(1, Ordering::Relaxed);
        return result;
    };
    if !near(unit) {
        return result;
    }
    let normal = std::ptr::read_unaligned(out as *const NativeCommandVec);
    if !valid_command_vec(normal) {
        OUTLINE_BAD_VEC.fetch_add(1, Ordering::Relaxed);
        OUTLINE_UNSUPPORTED.fetch_add(1, Ordering::Relaxed);
        return result;
    }
    record_outline_commands(normal);
    if !supported_outline_commands(normal) {
        OUTLINE_UNSUPPORTED.fetch_add(1, Ordering::Relaxed);
        return result;
    }
    let sprites = sprite_count(normal);
    if sprites == 0 {
        OUTLINE_NO_SPRITE.fetch_add(1, Ordering::Relaxed);
        return result;
    }
    if sprites < normal.length {
        OUTLINE_MIXED.fetch_add(1, Ordering::Relaxed);
    }
    let base = GetModuleHandleW(std::ptr::null()) as usize;
    let drop_command: DropCommandFn = std::mem::transmute(base + OUTLINE_DROP_COMMAND);
    let rgba = crate::combat::hover_color(unit);
    let color = [24, 16, 8, 0].map(|shift| ((rgba >> shift) & 255) as f32 / 255.);
    let count = 4;
    // Reserve for the bounded maximum BEFORE producing any owned extra
    // commands. No allocation/reallocation can then strand a valid pass.
    let capacity = normal.length + MAX_BODY_COMMANDS * count;
    let expected_bytes = capacity * COMMAND_SIZE;
    let heap = GetProcessHeap();
    let merged = HeapAlloc(heap, 0, expected_bytes) as *mut u8;
    if merged.is_null() {
        return result;
    }
    let mut copies = [NativeCommandVec::default(); 4];
    let mut failed = false;
    for copy in &mut copies {
        original(copy as *mut _ as usize, view, a3, a4, a5, a6, a7, a8);
        if !extra_pass_usable(*copy) {
            failed = true;
            break;
        }
    }
    if failed {
        // Original vector and commands have not been moved or altered.
        // Release independently owned extras instead of drawing duplicates.
        discard_extra_passes(&mut copies, heap, drop_command);
        HeapFree(heap, 0, merged as *mut c_void);
        return result;
    }
    let mut offset = 0;
    for (pass, copy) in copies.iter_mut().enumerate() {
        restyle_outline(*copy, pass, weight / scale, color);
        offset +=
            take_outline_commands(*copy, Some(merged.add(offset * COMMAND_SIZE)), drop_command);
        free_command_buffer(copy, heap);
    }
    std::ptr::copy_nonoverlapping(
        normal.pointer as *const u8,
        merged.add(offset * COMMAND_SIZE),
        normal.length * COMMAND_SIZE,
    );
    if normal.capacity != 0 && HeapFree(heap, 0, normal.pointer as *mut c_void) == 0 {
        OUTLINE_READY.store(false, Ordering::Release);
    }
    std::ptr::write_unaligned(
        out as *mut NativeCommandVec,
        NativeCommandVec {
            capacity,
            pointer: merged as usize,
            length: offset + normal.length,
        },
    );
    OUTLINE_MATCHES.fetch_add(1, Ordering::Relaxed);
    match role {
        OutlineRole::Click => &OUTLINE_CLICK_DRAWS,
        OutlineRole::Hover => &OUTLINE_HOVER_DRAWS,
        OutlineRole::Attack => &OUTLINE_TARGET_DRAWS,
    }
    .fetch_add(1, Ordering::Relaxed);
    result
}
/// Each unit's latest drawn placement for selection (crate::sprite_art):
/// drawn centre and up to four body sprites. Written on the render thread.
pub(crate) type DrawRecord = (
    usize,
    (f32, f32),
    Vec<crate::sprite_art::Drawn>,
    std::time::Instant,
);
pub(crate) static SPRITE_DRAWS: std::sync::Mutex<Vec<DrawRecord>> =
    std::sync::Mutex::new(Vec::new());
unsafe fn record_draw(out: usize, view: usize) {
    if view < 0x10000 {
        return;
    }
    let commands = std::ptr::read_unaligned(out as *const NativeCommandVec);
    if !valid_command_vec(commands) {
        return;
    }
    let f32_at = |a: usize| std::ptr::read_unaligned(a as *const f32);
    // Up to four sprites, on the stack; the unit's slot reuses its buffer.
    let mut sprites = [crate::sprite_art::Drawn {
        uv: [0.; 4],
        corner: (0., 0.),
    }; 4];
    let mut count = 0;
    for drawn in (0..commands.length)
        .map(|i| commands.pointer + i * COMMAND_SIZE)
        .filter(|c| command_tag(*c as *const u8) == 3)
        .take(4)
        .map(|c| crate::sprite_art::Drawn {
            uv: [
                f32_at(c + 0x68),
                f32_at(c + 0x6c),
                f32_at(c + 0x70),
                f32_at(c + 0x74),
            ],
            corner: (f32_at(c + 0x78), f32_at(c + 0x7c)),
        })
        .filter(|d| {
            d.uv.iter()
                .chain([d.corner.0, d.corner.1].iter())
                .all(|v| v.is_finite())
        })
    {
        sprites[count] = drawn;
        count += 1;
    }
    let sprites = &sprites[..count];
    let id = std::ptr::read_unaligned((view + VIEW_UNIT_ID) as *const usize);
    let center = (
        f32_at(view + VIEW_UNIT_CENTER),
        f32_at(view + VIEW_UNIT_CENTER + 4),
    );
    if sprites.is_empty() || !center.0.is_finite() || !center.1.is_finite() {
        return;
    }
    if let Ok(mut draws) = SPRITE_DRAWS.lock() {
        let now = std::time::Instant::now();
        let refill = |slot: &mut DrawRecord| {
            slot.0 = id;
            slot.1 = center;
            slot.2.clear();
            slot.2.extend_from_slice(sprites);
            slot.3 = now;
        };
        if let Some(slot) = draws.iter_mut().find(|d| d.0 == id) {
            refill(slot);
        } else if draws.len() < 512 {
            draws.push((id, center, sprites.to_vec(), now));
        } else if let Some(oldest) = draws.iter_mut().min_by_key(|d| d.3) {
            refill(oldest);
        }
    }
}
