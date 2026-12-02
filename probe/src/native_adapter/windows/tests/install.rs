//! Hook tests (run once per game version): install.
use super::*;
/// Every call or jump the hooks replace still points at its original, and
/// each byte rewrite keeps its instruction length.
fn call_sites_match_their_originals(on: impl Fn(u32) -> bool) {
    use crate::native_profile::family;
    assert_eq!(
        asset_digest(b"abc").unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        relative_call(WORKER_SITE, WORKER_ORIGINAL).unwrap(),
        WORKER_BYTES
    );
    // A delay rewrite keeps the instruction's length and replaces the
    // settings load with `xor edx, edx` and a nop.
    for (rva, expected, replacement) in VIEW_DELAY_SITES {
        assert!(*rva > 0x1000);
        assert_ne!(expected, replacement);
        assert_eq!(replacement[..2], [0x31, 0xd2]);
        assert_eq!(replacement[2..], [0x0f, 0x1f, 0x44, 0x00, 0x00]);
    }
    // Every further worker send calls the same original as the main one.
    for (rva, bytes) in WORKER_EXTRA_SITES {
        assert_eq!(relative_call(*rva, WORKER_ORIGINAL).unwrap(), *bytes);
        assert_ne!(*rva, WORKER_SITE);
    }
    assert_eq!(relative_call(VIEW_SITE, VIEW_ORIGINAL).unwrap(), VIEW_BYTES);
    if on(family::MOVEMENT) {
        assert_eq!(relative_jump(MOVE_SITE, MOVE_ORIGINAL).unwrap(), MOVE_BYTES);
    }
    assert_eq!(
        relative_call(INPUT_SITE, INPUT_ORIGINAL).unwrap(),
        INPUT_BYTES
    );
    if on(family::COMBAT) {
        assert_eq!(
            relative_call(ATTACK_SITE, ATTACK_ORIGINAL).unwrap(),
            ATTACK_BYTES
        );
        assert_eq!(
            relative_call(AUTO_ATTACK_SITE, ATTACK_ORIGINAL).unwrap(),
            AUTO_ATTACK_BYTES
        );
        for slot in 0..3 {
            assert_eq!(
                relative_call(SKILL_SITES[slot], SKILL_ORIGINALS[slot]).unwrap(),
                SKILL_BYTES[slot]
            );
        }
    }
}
#[test]
fn windows_hash_rel32_and_forwarding_abi() {
    // The steering table is the movement family's: checked where that
    // family is reviewed (0.7.2 carries it later, 1.7.4-dev1).
    let on = |family: u32| ENABLED & family != 0;
    use crate::native_profile::family;
    if on(family::MOVEMENT) {
        assert_eq!(
            relative_call(STEER_SITE, STEER_ORIGINAL).unwrap(),
            STEER_BYTES
        );
    }
    ORIGINAL_STEER.store(fake_steer as *const () as usize, Ordering::Release);
    unsafe {
        steer_hook(1, 2, 3, 4, 5, 6, 7, 8, 9, 10);
    }
    assert_eq!(
        *RECEIVED.lock().unwrap(),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    );
    let step: DirectStepFn = fake_step;
    unsafe {
        step(1, 2, 3, 4, 5, 6, 7, 8);
    }
    assert_eq!(*RECEIVED.lock().unwrap(), vec![1, 2, 3, 4, 5, 6, 7, 8]);
    call_sites_match_their_originals(on);
    ORIGINAL_ATTACK.store(fake_attack as *const () as usize, Ordering::Release);
    unsafe {
        attack_hook(11, 22, 33);
    }
    assert_eq!(*RECEIVED.lock().unwrap(), vec![11, 22, 33]);
    unsafe {
        auto_attack_hook(44, 55, 66);
    }
    assert_eq!(*RECEIVED.lock().unwrap(), vec![44, 55, 66]);
    for (slot, original) in ORIGINAL_SKILLS.iter().enumerate() {
        original.store(fake_attack as *const () as usize, Ordering::Release);
        unsafe {
            skill_hook(slot, 11, 22, 33);
        }
        assert_eq!(*RECEIVED.lock().unwrap(), vec![11, 22, 33]);
    }
    let attack_relay = unsafe {
        relay(
            fake_attack as *const () as usize,
            fake_attack as *const () as usize,
        )
    }
    .unwrap();
    let relay_attack: AttackFn = unsafe { std::mem::transmute(attack_relay) };
    unsafe {
        relay_attack(44, 55, 66);
    }
    assert_eq!(*RECEIVED.lock().unwrap(), vec![44, 55, 66]);
    ORIGINAL_INPUT.store(fake_input as *const () as usize, Ordering::Release);
    unsafe {
        input_hook(1, 2, 3, 0.0125, 5, 6, 7);
    }
    assert_eq!(
        *RECEIVED.lock().unwrap(),
        vec![1, 2, 3, 0.0125f32.to_bits() as u64, 5, 6, 7]
    );
    let input_relay = unsafe {
        relay(
            fake_input as *const () as usize,
            fake_input as *const () as usize,
        )
    }
    .unwrap();
    let relay_input: NativeInputFn = unsafe { std::mem::transmute(input_relay) };
    unsafe {
        relay_input(7, 6, 5, 0.025, 3, 2, 1);
    }
    assert_eq!(
        *RECEIVED.lock().unwrap(),
        vec![7, 6, 5, 0.025f32.to_bits() as u64, 3, 2, 1]
    );
    assert!(relative_call(0, usize::MAX).is_err());
    ORIGINAL_WORKER.store(fake_worker as *const () as usize, Ordering::Release);
    ORIGINAL_VIEW.store(fake_view as *const () as usize, Ordering::Release);
    ORIGINAL_MOVE.store(fake_move as *const () as usize, Ordering::Release);
    unsafe {
        move_hook(11, 22, 33, 44);
    }
    assert_eq!(*RECEIVED.lock().unwrap(), vec![11, 22, 33, 44]);
    unsafe {
        let mut sent = 0usize;
        worker_hook(&mut sent as *mut usize as usize, 22, 33, 44);
        assert_eq!(sent, usize::MAX);
        assert_eq!(
            *RECEIVED.lock().unwrap(),
            vec![&mut sent as *mut usize as u64, 22, 33, 44]
        );
    }
    let worker_relay = unsafe {
        relay(
            fake_worker as *const () as usize,
            fake_worker as *const () as usize,
        )
    }
    .unwrap();
    let relay_worker: WorkerFn = unsafe { std::mem::transmute(worker_relay) };
    unsafe {
        let mut sent = 0usize;
        relay_worker(&mut sent as *mut usize as usize, 55, 66, 77);
        assert_eq!(sent, usize::MAX);
        assert_eq!(
            *RECEIVED.lock().unwrap(),
            vec![&mut sent as *mut usize as u64, 55, 66, 77]
        );
    }
    // SHARED is intentionally absent: passthrough preserves all nine
    // arguments, including the fifth pointer and ninth stack f32 slot.
    unsafe {
        view_hook(1, 2, 3, 4, 5, 6, 60, 8, 0.0125);
    }
    assert_eq!(
        *RECEIVED.lock().unwrap(),
        vec![1, 2, 3, 4, 5, 6, 60, 8, 0.0125f32.to_bits() as u64]
    );
    let view_relay = unsafe {
        relay(
            fake_view as *const () as usize,
            fake_view as *const () as usize,
        )
    }
    .unwrap();
    let relay_view: ViewFn = unsafe { std::mem::transmute(view_relay) };
    unsafe {
        relay_view(9, 8, 7, 6, 5, 4, 60, 2, 0.025);
    }
    assert_eq!(
        *RECEIVED.lock().unwrap(),
        vec![9, 8, 7, 6, 5, 4, 60, 2, 0.025f32.to_bits() as u64]
    );
}
#[test]
fn stack_capture_is_available_and_logs_module_relative_frames() {
    let log = crate::test_support::logger("native-stack");
    capture_trace("test stack", &log);
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-native-stack.log");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("NATIVE STACK"));
    assert!(text.contains(".exe+0x"));
    assert!(!text.contains("frames=[]"));
}
#[test]
fn the_assets_check_covers_the_fields_each_version_reads() {
    // Before asking for champion text, the tooltip reader checks that this
    // much of the game's Assets context is readable. Beta 2's context grew:
    // its sheet getter reads +0x368..+0x388 and the callee up to +0x4b8
    // (0.6.4/0.6.5: +0x30..+0x50). Hand checks, docs/migration-0.7.0b2.md.
    // 0.7.0: the getter and its callee are Beta 2's instruction for
    // instruction, so the same fields (docs/migration-0.7.0.md).
    // 0.7.1 and 0.7.2: the getter and its callee are 0.7.0's instruction for
    // instruction, field offsets included (docs/migration-0.7.2.md); 0.7.3:
    // 0.7.2's, the same fields (docs/migration-0.7.3.md); 0.7.4's and
    // 0.8.0 Beta 1's too (docs/migration-0.8.0.md).
    // A version whose tooltips are off never reads the context.
    if ENABLED & crate::native_profile::family::TOOLTIPS == 0 {
        return;
    }
    let furthest_getter_field = match GAME {
        "0.7.3" | "0.7.4" | "0.8.0b1" => 0x4b8,
        other => panic!("no Assets measurement for {other}"),
    };
    let size = TOOLTIP_ASSETS_READ_SIZE;
    assert!(size >= furthest_getter_field + 8 && size <= 0x1000);
}
#[test]
fn every_shop_table_address_lies_in_the_image_when_the_shop_is_enabled() {
    // 1.7.4-dev3 crashed at a match start: the buyer report read a placeholder
    // (`usize::MAX - n`) the 0.7.2 table still held. An enabled family's
    // addresses must all be real ones.
    if ENABLED & crate::native_profile::family::SHOP == 0 {
        return;
    }
    let size = IMAGE_SIZE as usize;
    let mut addresses: Vec<usize> = BUYER_CODE.iter().map(|(_, rva, _)| *rva).collect();
    addresses.extend(
        BUYER_SLOTS
            .iter()
            .flat_map(|(_, slot, thunk)| [*slot, *thunk]),
    );
    addresses.extend(SHOP_SLOTS.iter().flat_map(|(slot, thunk)| [*slot, *thunk]));
    addresses.extend([
        SHOP_SLOT_GATE,
        SHOP_SLOT_GATE + SHOP_SLOT_JA,
        GOLD_GETTER,
        BUILD_LEN_SITE,
        BUILD_PTR_SITE,
    ]);
    for rva in addresses {
        assert!(
            (0x1000..size).contains(&rva),
            "{GAME}: {rva:#x} outside the image"
        );
    }
}
