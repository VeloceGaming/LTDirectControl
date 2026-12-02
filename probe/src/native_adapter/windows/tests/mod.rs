//! Hook tests, run once per supported game version; one file per topic, shared fakes here.
mod combat;
mod install;
mod movement;
mod outline;
mod view;
use super::*;
/// A unit record long enough for every field the hook code reads.
const UNIT_TEST_SIZE: usize = UNIT_POSITION + 0x68;
unsafe fn fake_ui_any(data: usize) -> (usize, usize) {
    let pair = std::ptr::read(data as *const [usize; 2]);
    (pair[0], pair[1])
}
unsafe extern "system" fn fake_ui_type_id(out: *mut [u64; 2], _: usize) {
    std::ptr::write(out, INGAME_UI_TYPE_ID);
}
unsafe extern "system" fn fake_other_type_id(out: *mut [u64; 2], _: usize) {
    std::ptr::write(out, [0, 0]);
}
thread_local! {
    static DROPPED_COMMANDS: std::cell::RefCell<Vec<(u64, u8)>> = const { std::cell::RefCell::new(Vec::new()) };
}
unsafe extern "system" fn spy_drop_command(command: usize) {
    let pointer = command as *const u8;
    DROPPED_COMMANDS.with(|d| {
        d.borrow_mut()
            .push((command_tag(pointer), *pointer.add(0x90)))
    });
}
fn fake_commands<const N: usize>(tags: [u64; N]) -> [NativeCommand; N] {
    std::array::from_fn(|i| {
        let mut command = NativeCommand([0; COMMAND_SIZE]);
        // Text uses the String capacity niche, rather than an enum tag.
        let raw = if tags[i] == 7 {
            16
        } else {
            tags[i] | (1 << 63)
        };
        command.0[..8].copy_from_slice(&raw.to_le_bytes());
        command.0[0x90] = i as u8 + 10;
        command
    })
}
fn owned_fixture(name: &str) -> Shared {
    let key = (1, 33, 1);
    let shared = Shared {
        timing: Arc::new(NativeTiming::running_test_worker(key)),
        logger: Arc::new(crate::test_support::logger(name)),
        movement: Arc::new(crate::movement::Movement::new(true)),
        camera: Arc::new(crate::camera::CameraControl::default()),
        abilities: Arc::new(crate::abilities::Abilities::default()),
    };
    shared
        .abilities
        .observe_actor(key, Some(7), Some((200_000, 200_000)), [0; 3]);
    shared.abilities.update(
        crate::platform_input::Keys {
            focused: true,
            ..Default::default()
        },
        true,
        &shared.camera,
        &shared.logger,
    );
    shared
}
fn owned_bytes() -> [u8; UNIT_TEST_SIZE] {
    let mut bytes = [0u8; UNIT_TEST_SIZE];
    bytes[UNIT_KIND..UNIT_KIND + 0x4].copy_from_slice(&15u32.to_le_bytes());
    bytes[UNIT_ID..UNIT_ID + 0x8].copy_from_slice(&7usize.to_le_bytes());
    bytes[UNIT_LEVEL..UNIT_LEVEL + 0x8].copy_from_slice(&1usize.to_le_bytes());
    bytes
}
static RECEIVED: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
unsafe extern "system" fn fake_worker(a: usize, b: usize, c: usize, d: usize) {
    *RECEIVED.lock().unwrap() = vec![a as u64, b as u64, c as u64, d as u64];
    // Model send's sret output so forwarding verifies output memory too.
    std::ptr::write(a as *mut usize, usize::MAX);
}
unsafe extern "system" fn fake_move(a: usize, b: u64, c: u64, d: usize) {
    *RECEIVED.lock().unwrap() = vec![a as u64, b, c, d as u64];
}
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn fake_steer(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
    h: u64,
    i: u64,
    j: usize,
) {
    *RECEIVED.lock().unwrap() = vec![
        a as u64, b as u64, c as u64, d as u64, e as u64, f as u64, g as u64, h, i, j as u64,
    ];
}
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn fake_step(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: u64,
    g: u64,
    h: usize,
) {
    *RECEIVED.lock().unwrap() = vec![
        a as u64, b as u64, c as u64, d as u64, e as u64, f, g, h as u64,
    ];
}
unsafe extern "system" fn fake_attack(a: usize, b: usize, c: usize) {
    *RECEIVED.lock().unwrap() = vec![a as u64, b as u64, c as u64];
}
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn fake_view(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
    h: usize,
    i: f32,
) {
    *RECEIVED.lock().unwrap() = vec![
        a as u64,
        b as u64,
        c as u64,
        d as u64,
        e as u64,
        f as u64,
        g as u64,
        h as u64,
        i.to_bits() as u64,
    ];
}
unsafe extern "system" fn fake_input(
    a: usize,
    b: usize,
    c: usize,
    dt: f32,
    e: usize,
    f: usize,
    g: usize,
) {
    *RECEIVED.lock().unwrap() = vec![
        a as u64,
        b as u64,
        c as u64,
        dt.to_bits() as u64,
        e as u64,
        f as u64,
        g as u64,
    ];
}
