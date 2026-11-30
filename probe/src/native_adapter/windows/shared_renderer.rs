//! The unit renderer shared with a known mod (1.7.12-dev2). BoDUD's
//! dense-sprite engine (League Heroes, Dragons & Baron; `hd_engine`) swaps
//! the renderer's first 12 bytes for a jump to a small stub, which jumps to
//! its own function; that one calls the game's renderer. The outline hooks
//! the renderer's callers, so both run: the outline, the engine, the game.
//! Any other change of the renderer's entry still makes the outline step
//! aside.
//!
//! Read from the code (league_dragons.dll 0.6.0, 2026-11-30): the engine
//! writes a denser unit's draw scale (`VIEW_DRAW_SCALE`, the game's scale
//! divided by the art's density) before it calls the game, remembers what it
//! wrote (so drawing a unit again does not shrink it again), and puts the
//! commands that are not its sprites between a canvas transform and its
//! restore. The game draws the whole list at that scale.
use super::*;

/// The engine's name in the panic locations its DLLs carry.
const ENGINE: &[u8] = b"hd_engine";

/// The renderer's entry is the known engine's. Set at install, or at the
/// start of control for a mod that loaded after this one.
static SHARED_RENDERER: AtomicBool = AtomicBool::new(false);

/// The target of `mov rax, target; jmp rax`.
fn jump_target(code: &[u8]) -> Option<usize> {
    let target = code.get(2..10)?;
    (code[..2] == [0x48, 0xb8] && code.get(10..12)? == [0xff, 0xe0])
        .then(|| usize::from_le_bytes(target.try_into().unwrap()))
}
/// `code` (the renderer's entry) is the jump, then the game's own bytes.
fn entry_jump(code: &[u8; 16]) -> Option<usize> {
    (code[12..] == OUTLINE_PROLOGUE[12..])
        .then(|| jump_target(code))
        .flatten()
}
/// The stub's target: `mov r9, rsp` (its function may look at its caller;
/// neither it nor the game's renderer takes an argument in r9), then the
/// jump. Read off the running game, 2026-11-30.
fn stub_target(code: &[u8; 15]) -> Option<usize> {
    (code[..3] == [0x49, 0x89, 0xe1])
        .then(|| jump_target(&code[3..]))
        .flatten()
}
fn names_engine(bytes: &[u8]) -> bool {
    bytes.windows(ENGINE.len()).any(|w| w == ENGINE)
}
/// The loaded module `address` lies in.
unsafe fn module_of(address: usize) -> Option<usize> {
    let mut module = std::ptr::null_mut();
    // From an address, leaving the module's reference count alone.
    (GetModuleHandleExW(0x06, address as *const u16, &mut module) != 0).then_some(module as usize)
}
/// A loaded module's read-only data.
unsafe fn read_only_data(module: usize) -> Option<&'static [u8]> {
    let u32_at = |a: usize| std::ptr::read_unaligned(a as *const u32) as usize;
    let u16_at = |a: usize| std::ptr::read_unaligned(a as *const u16) as usize;
    if !tooltips::accessible(module, 0x1000, false) {
        return None;
    }
    let pe = module + u32_at(module + 0x3c);
    if pe - module > 0x800 || u32_at(pe) != 0x4550 {
        return None;
    }
    let sections = pe + 24 + u16_at(pe + 20);
    let count = u16_at(pe + 6).min(16);
    (0..count)
        .map(|i| sections + i * 40)
        .filter(|s| s + 40 <= module + 0x1000)
        .find(|s| std::slice::from_raw_parts(*s as *const u8, 8) == b".rdata\0\0")
        .map(|s| (module + u32_at(s + 12), u32_at(s + 8)))
        .filter(|(start, size)| tooltips::accessible(*start, *size, false))
        .map(|(start, size)| std::slice::from_raw_parts(start as *const u8, size))
}
/// The file of the known engine's mod that holds the renderer's entry, or
/// why there is none.
pub(super) unsafe fn known_owner(base: usize) -> Result<String, &'static str> {
    let entry = std::ptr::read_unaligned((base + OUTLINE_ORIGINAL) as *const [u8; 16]);
    let stub = entry_jump(&entry).ok_or("not the known jump")?;
    // The field the engine writes must be where this version reads it.
    let scale = std::slice::from_raw_parts(
        (base + OUTLINE_SCALE_SITE) as *const u8,
        OUTLINE_SCALE_BYTES.len(),
    );
    if scale != OUTLINE_SCALE_BYTES {
        return Err("the draw scale's read changed");
    }
    if !tooltips::accessible(stub, 15, false) {
        return Err("the stub is unreadable");
    }
    let function = stub_target(&std::ptr::read_unaligned(stub as *const [u8; 15]))
        .ok_or("not the known stub")?;
    let module = module_of(function)
        .filter(|m| *m != base)
        .ok_or("the stub leads to no mod")?;
    if !read_only_data(module).is_some_and(names_engine) {
        return Err("the mod does not name the known engine");
    }
    let mut name = [0u16; 512];
    let length = GetModuleFileNameW(module as *mut c_void, name.as_mut_ptr(), 512) as usize;
    let path = OsString::from_wide(&name[..length.min(512)]);
    Ok(std::path::Path::new(&path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned())
}
pub(super) fn share(owner: &str) {
    SHARED_RENDERER.store(true, Ordering::Release);
    if let Some(shared) = SHARED.get() {
        shared.logger.write(&format!(
            "NATIVE OUTLINE shares the unit renderer with {owner}: outlines drawn through it, their thickness follows the unit's draw scale"
        ));
    }
}
/// Client, when control on the battlefield starts: a mod that loaded after
/// this one has hooked the renderer by now.
pub(in crate::native_adapter) fn look_again() {
    if SHARED_RENDERER.load(Ordering::Acquire) {
        return;
    }
    if let Some(Ok(owner)) = family_base(family::OUTLINE).map(|base| unsafe { known_owner(base) }) {
        share(&owner);
    }
}
/// The scale the game draws a unit's command list at, while the renderer is
/// shared (1 otherwise: the outline is then as it always was). Read after
/// the renderer ran, which is when the engine has written it.
pub(super) unsafe fn draw_scale(view: usize) -> f32 {
    if !SHARED_RENDERER.load(Ordering::Acquire) || view < 0x10000 {
        return 1.;
    }
    usable_scale(std::ptr::read_unaligned(
        (view + VIEW_DRAW_SCALE) as *const f32,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn jump(target: usize) -> [u8; 12] {
        let mut code = [0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xe0];
        code[2..10].copy_from_slice(&target.to_le_bytes());
        code
    }
    #[test]
    fn only_the_known_jump_over_the_games_entry_is_recognised() {
        let mut entry = OUTLINE_PROLOGUE;
        assert_eq!(entry_jump(&entry), None);
        entry[..12].copy_from_slice(&jump(0x1234_5678_9abc));
        assert_eq!(entry_jump(&entry), Some(0x1234_5678_9abc));
        // Another jump form, or other bytes after it.
        let mut other = entry;
        other[11] = 0xe1;
        assert_eq!(entry_jump(&other), None);
        let mut other = entry;
        other[15] ^= 1;
        assert_eq!(entry_jump(&other), None);
    }
    #[test]
    fn the_engines_own_bytes_lead_to_its_function() {
        // Read off the running game (0.7.4, league_dragons.dll 0.6.0).
        let mut entry = OUTLINE_PROLOGUE;
        entry[..12].copy_from_slice(&[0x48, 0xb8, 0, 0, 0x58, 0xc0, 0x5d, 0x01, 0, 0, 0xff, 0xe0]);
        assert_eq!(entry_jump(&entry), Some(0x15d_c058_0000));
        let stub = [
            0x49, 0x89, 0xe1, 0x48, 0xb8, 0x50, 0xb6, 0xd0, 0x55, 0xf9, 0x7f, 0, 0, 0xff, 0xe0,
        ];
        assert_eq!(stub_target(&stub), Some(0x7ff9_55d0_b650));
        // A stub that does anything else first is not the known one.
        let mut other = stub;
        other[2] = 0xe2;
        assert_eq!(stub_target(&other), None);
    }
    #[test]
    fn only_a_module_that_names_the_engine_is_known() {
        assert!(names_engine(b"src\\hd_engine\\src\\hd.rs"));
        assert!(!names_engine(b"hd_ engine"));
        assert!(!names_engine(b""));
        // This test's own module: found, and its data read whole.
        unsafe {
            let module = module_of(jump as *const () as usize).unwrap();
            assert!(!read_only_data(module).unwrap().is_empty());
        }
    }
    #[test]
    fn the_draw_scale_counts_only_while_the_renderer_is_shared() {
        let mut view = vec![0u8; VIEW_DRAW_SCALE + 4];
        view[VIEW_DRAW_SCALE..].copy_from_slice(&(1f32 / 1.8).to_le_bytes());
        // Not shared in a test build: the unit's own scale is left alone.
        assert_eq!(unsafe { draw_scale(view.as_ptr() as usize) }, 1.);
        assert_eq!(usable_scale(-0.5), 0.5);
        assert_eq!(usable_scale(0.), 1.);
        assert_eq!(usable_scale(f32::NAN), 1.);
    }
}
