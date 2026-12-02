//! Hook tests (run once per game version): movement.
use super::*;
#[test]
fn identical_move_does_not_suppress_changed_goals_holds_busy_or_forced_actions() {
    let mut bytes = [0u8; UNIT_TEST_SIZE];
    bytes[UNIT_KIND..UNIT_KIND + 0x4].copy_from_slice(&15u32.to_le_bytes());
    bytes[UNIT_ACTION..UNIT_ACTION + 0x8].copy_from_slice(&2usize.to_le_bytes());
    bytes[UNIT_ACTION + 8..UNIT_ACTION + 8 + 0x8].copy_from_slice(&300_000u64.to_le_bytes());
    bytes[UNIT_ACTION + 0x10..UNIT_ACTION + 0x10 + 0x8].copy_from_slice(&400_000u64.to_le_bytes());
    let address = bytes.as_ptr() as usize;
    assert!(unsafe { repeated_move(address, 300_000, 400_000, false) });
    assert!(!unsafe { repeated_move(address, 300_001, 400_000, false) });
    assert!(!unsafe { repeated_move(address, 300_000, 400_000, true) });
    for action in [0usize, 1, 3, 4, 5, 6] {
        bytes[UNIT_ACTION..UNIT_ACTION + 0x8].copy_from_slice(&action.to_le_bytes());
        assert!(!unsafe { repeated_move(address, 300_000, 400_000, false) });
    }
    bytes[UNIT_ACTION..UNIT_ACTION + 0x8].copy_from_slice(&2usize.to_le_bytes());
    let mut effect = [0u8; 0x28];
    effect[..4].copy_from_slice(&10u32.to_le_bytes());
    bytes[UNIT_EFFECTS..UNIT_EFFECTS + 0x8]
        .copy_from_slice(&(effect.as_ptr() as usize).to_le_bytes());
    bytes[UNIT_EFFECTS + 8..UNIT_EFFECTS + 8 + 0x8].copy_from_slice(&1usize.to_le_bytes());
    assert!(!unsafe { repeated_move(address, 300_000, 400_000, false) });
}
#[test]
fn stop_gate_preserves_nonmovement_actions_and_forced_movement() {
    let mut actor = vec![0u64; UNIT_TEST_SIZE / 8];
    let address = actor.as_mut_ptr() as usize;
    let mut effects = [0u64; 5];
    unsafe {
        std::ptr::write_unaligned((address + UNIT_KIND) as *mut u32, 15);
        for action in 0..7 {
            std::ptr::write_unaligned((address + UNIT_ACTION) as *mut usize, action);
            assert_eq!(can_stop_movement(address), action == 2);
        }
        std::ptr::write_unaligned((address + UNIT_ACTION) as *mut usize, 2);
        std::ptr::write_unaligned(
            (address + UNIT_EFFECTS) as *mut usize,
            effects.as_mut_ptr() as usize,
        );
        std::ptr::write_unaligned((address + UNIT_EFFECTS + 8) as *mut usize, 1);
        std::ptr::write_unaligned(effects.as_mut_ptr(), 6);
        assert!(!can_stop_movement(address));
        std::ptr::write_unaligned(effects.as_mut_ptr(), 3);
        assert!(can_stop_movement(address));
        std::ptr::write_unaligned((address + UNIT_KIND) as *mut u32, 0);
        assert!(!can_stop_movement(address));
    }
}
#[test]
fn stop_emits_native_event_once_and_clears_only_movement() {
    unsafe extern "system" fn notify(events: usize, actor: usize) {
        let seen = &mut *(events as *mut Vec<usize>);
        seen.push(actor);
    }
    let mut entity = vec![0u64; UNIT_TEST_SIZE / 8];
    let address = entity.as_mut_ptr() as usize;
    let mut seen = Vec::<usize>::new();
    let events = &mut seen as *mut Vec<usize> as usize;
    unsafe {
        std::ptr::write_unaligned((address + UNIT_KIND) as *mut u32, 15);
        std::ptr::write_unaligned((address + UNIT_ACTION) as *mut usize, 2);
        assert!(stop_movement(address, 17, events, notify));
        assert_eq!(
            std::ptr::read_unaligned((address + UNIT_ACTION) as *const usize),
            0
        );
        assert_eq!(seen, vec![17]);
        assert!(stop_movement(address, 17, events, notify));
        assert_eq!(seen, vec![17]);
        for action in 3..7 {
            std::ptr::write_unaligned((address + UNIT_ACTION) as *mut usize, action);
            assert!(!stop_movement(address, 17, events, notify));
            assert_eq!(
                std::ptr::read_unaligned((address + UNIT_ACTION) as *const usize),
                action
            );
        }
        assert_eq!(seen, vec![17]);
    }
}
#[test]
fn stop_ticket_is_single_use_and_scoped_to_actor_and_match() {
    let key = (1, 2, 3);
    arm_stop(key, Some(17), false, true, false);
    assert!(take_stop_ticket((1, 2, 4), 17).is_none());
    assert!(take_stop_ticket(key, 18).is_none());
    assert!(take_stop_ticket(key, 17).unwrap().cancel_recall);
    assert!(take_stop_ticket(key, 17).is_none());
    arm_stop(key, Some(17), false, false, true);
    arm_stop(key, None, false, false, false);
    assert!(take_stop_ticket(key, 17).is_none());
}
#[test]
fn a_started_attack_tells_a_locking_champion_from_one_free_to_move() {
    let mut bytes = [0u8; UNIT_TEST_SIZE];
    let mut queue = [0usize; 7];
    queue[2] = 14;
    let entity = bytes.as_ptr() as usize;
    let mut set = |offset: usize, value: usize| {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    };
    set(UNIT_QUEUE, 1);
    set(UNIT_QUEUE + 8, queue.as_ptr() as usize);
    // Gunner as traced: still moving (action 2), one effect queued, cooldown set.
    set(UNIT_ACTION, 2);
    set(UNIT_QUEUE + 0x10, 1);
    set(UNIT_COOLDOWNS, 40);
    assert_eq!(unsafe { started_attack_locks(entity, 0, 0) }, Some(false));
    // The same call while the cooldown did not rise started no attack.
    assert_eq!(unsafe { started_attack_locks(entity, 0, 40) }, None);
    // Ninja as traced: action 3, nothing queued.
    set(UNIT_ACTION, 3);
    set(UNIT_QUEUE + 0x10, 0);
    assert_eq!(unsafe { started_attack_locks(entity, 0, 0) }, Some(true));
    // Cooldown rose but neither locked nor queued: no evidence either way.
    set(UNIT_ACTION, 2);
    assert_eq!(unsafe { started_attack_locks(entity, 0, 0) }, None);
}
#[test]
fn recall_stop_emits_once_and_preserves_timer_effects_and_other_actions() {
    unsafe extern "system" fn notify(events: usize, actor: usize) {
        (&mut *(events as *mut Vec<usize>)).push(actor);
    }
    let mut entity = vec![0xccu8; UNIT_TEST_SIZE];
    let addr = entity.as_mut_ptr() as usize;
    entity[UNIT_KIND..UNIT_KIND + 0x4].copy_from_slice(&15u32.to_le_bytes());
    entity[UNIT_ACTION..UNIT_ACTION + 0x8].copy_from_slice(&1usize.to_le_bytes());
    let before = entity.clone();
    let mut seen = Vec::<usize>::new();
    let events = &mut seen as *mut Vec<usize> as usize;
    unsafe {
        assert!(stop_recall(addr, 17, events, notify));
        assert_eq!(seen, vec![17]);
        assert_eq!(
            usize::from_le_bytes(entity[UNIT_ACTION..UNIT_ACTION + 0x8].try_into().unwrap()),
            0
        );
        assert_eq!(&entity[..UNIT_ACTION], &before[..UNIT_ACTION]);
        assert_eq!(&entity[UNIT_ACTION + 8..], &before[UNIT_ACTION + 8..]);
        assert!(!stop_recall(addr, 17, events, notify));
        for action in [2usize, 3, 4, 5, 6] {
            std::ptr::write_unaligned((addr + UNIT_ACTION) as *mut usize, action);
            assert!(!stop_recall(addr, 17, events, notify));
            assert_eq!(
                std::ptr::read_unaligned((addr + UNIT_ACTION) as *const usize),
                action
            );
        }
        assert_eq!(seen, vec![17]);
    }
}
#[test]
fn an_inline_cancel_event_is_built_the_way_the_game_builds_it() {
    let Some(event) = CANCEL_RECALL_INLINE else {
        // This version calls the game's own cancel-recall function.
        return;
    };
    // The game's stop event, as it behaves: one entry of tag 0x12 with the
    // actor at +4, appended to the (capacity, pointer, length) list.
    unsafe extern "system" fn append(events: usize, actor: usize) {
        let list = std::ptr::read_unaligned(events as *const usize);
        let length = std::ptr::read_unaligned((list + 0x10) as *const usize);
        let stride = CANCEL_RECALL_INLINE.map_or(0, |e| e.entry);
        let entry = std::ptr::read_unaligned((list + 8) as *const usize) + length * stride;
        std::ptr::write(entry as *mut u8, 0x12);
        std::ptr::write_unaligned((entry + 4) as *mut u32, actor as u32);
        std::ptr::write_unaligned((list + 0x10) as *mut usize, length + 1);
    }
    unsafe extern "system" fn append_nothing(_: usize, _: usize) {}
    // The event list's entry: 0x70 bytes on Beta 2, 0x90 on 0.7.0, 0.7.2 and
    // 0.7.3 (read from the stop event and the game's own inline builds; on
    // 0.7.3 the move, attack, Q, W and R builders and the stop event are
    // 0.7.2's instruction for instruction apart from relocations).
    assert!(
        matches!(GAME, "0.7.3" | "0.7.4"),
        "no entry measurement for {GAME}"
    );
    assert_eq!(event.entry, 0x90);
    let mut entries = vec![0xabu8; 4 * event.entry];
    let mut list = [4usize, entries.as_mut_ptr() as usize, 1];
    let holder = list.as_mut_ptr() as usize;
    let events = &holder as *const usize as usize;
    unsafe {
        NOTIFY_STOP.store(append as *const () as usize, Ordering::Release);
        push_inline_cancel(events, 17);
        assert_eq!(list[2], 2);
        let entry = &entries[event.entry..2 * event.entry];
        assert_eq!(entry[0], 0, "tag 0");
        let payload = usize::from_le_bytes(entry[8..16].try_into().unwrap()) as *mut u64;
        assert_eq!(
            [payload.read(), payload.add(1).read(), payload.add(2).read()],
            [event.kind, 0, 17]
        );
        HeapFree(GetProcessHeap(), 0, payload as *mut c_void);
        // The first entry is left alone.
        assert!(entries[..event.entry].iter().all(|b| *b == 0xab));
        // Nothing appended: nothing changed.
        NOTIFY_STOP.store(append_nothing as *const () as usize, Ordering::Release);
        push_inline_cancel(events, 17);
        assert_eq!(list[2], 2);
        // No list: no call at all.
        let none = 0usize;
        push_inline_cancel(&none as *const usize as usize, 17);
        NOTIFY_STOP.store(0, Ordering::Release);
    }
}
#[test]
fn a_status_that_blocks_moving_stops_the_mod_too() {
    let mut entity = vec![0u8; UNIT_TEST_SIZE];
    let addr = entity.as_mut_ptr() as usize;
    entity[UNIT_KIND..UNIT_KIND + 0x4].copy_from_slice(&15u32.to_le_bytes());
    entity[UNIT_ACTION..UNIT_ACTION + 0x8].copy_from_slice(&2usize.to_le_bytes());
    let Some(status) = MOVE_BLOCK_STATUS else {
        assert!(unsafe { !move_blocked(addr) && can_stop_movement(addr) });
        return;
    };
    let mut list = vec![0u8; 2 * status.entry];
    let second = &mut list[status.entry..];
    second[..4].copy_from_slice(&status.kind.to_le_bytes());
    second[4..4 + status.name.len()].copy_from_slice(status.name);
    let put = |entity: &mut Vec<u8>, pointer: usize, count: usize| {
        entity[status.list..status.list + 8].copy_from_slice(&pointer.to_le_bytes());
        entity[status.list + 8..status.list + 16].copy_from_slice(&count.to_le_bytes());
    };
    put(&mut entity, list.as_ptr() as usize, 2);
    unsafe {
        assert!(move_blocked(addr) && !can_stop_movement(addr));
        // Only the first entry counted: not blocked.
        put(&mut entity, list.as_ptr() as usize, 1);
        assert!(!move_blocked(addr) && can_stop_movement(addr));
        // Another kind, or another name: not blocked.
        put(&mut entity, list.as_ptr() as usize, 2);
        list[status.entry] ^= 1;
        assert!(!move_blocked(addr));
        list[status.entry] ^= 1;
        list[status.entry + 4] ^= 1;
        assert!(!move_blocked(addr));
    }
}
