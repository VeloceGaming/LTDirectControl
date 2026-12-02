//! Hook tests (run once per game version): combat.
use super::*;
#[test]
fn aim_copy_preserves_cursor_and_native_rng_and_seven_argument_abi() {
    unsafe extern "system" fn correct(
        a: usize,
        b: usize,
        c: usize,
        d: usize,
        e: usize,
        f: usize,
        target: usize,
    ) {
        let seen = &mut *(a as *mut Vec<usize>);
        seen.extend([b, c, d, e, f]);
        let input = &mut *(target as *mut [usize; 3]);
        seen.extend(*input);
        input[1] = 999;
        input[2] = 555;
    }
    let mut seen = Vec::new();
    let mut target = [1usize, (-47_291i64) as usize, (-125_996i64) as usize];
    let cursor = target;
    let args = [
        &mut seen as *mut Vec<usize> as usize,
        2,
        3,
        4,
        468,
        6,
        target.as_mut_ptr() as usize,
    ];
    unsafe {
        assert_eq!(evaluate_aim(correct, args, true), Some([1, 999, 555]));
    }
    assert_eq!(target, cursor);
    assert_eq!(seen, [2, 3, 4, 468, 6, cursor[0], cursor[1], cursor[2]]);
    seen.clear();
    // Same relay mechanism as the installed hook; exercises args 5-7
    // on the Windows stack, not just a direct Rust call.
    let address =
        unsafe { relay(correct as *const () as usize, correct as *const () as usize) }.unwrap();
    let relayed: AimFn = unsafe { std::mem::transmute(address) };
    unsafe {
        assert_eq!(evaluate_aim(relayed, args, false), None);
    }
    assert_eq!(target, [1, 999, 555]);
    assert_eq!(seen.len(), 8);
    let shared = owned_fixture("aim-worker-scope");
    assert!(owned_key(&shared, 7).is_some());
    assert!(owned_key(&shared, 8).is_none());
    for kind in 0usize..5 {
        let words = [kind | (0xaabbccddusize << 32), 30, 40];
        let result = unsafe { manual_aim_words(&shared, 7, words.as_ptr() as usize) };
        assert_eq!(result.is_some(), matches!(kind, 1 | 2));
        assert!(unsafe { manual_aim_words(&shared, 8, words.as_ptr() as usize) }.is_none());
    }
    assert!(unsafe { manual_aim_words(&shared, 7, 0) }.is_none());
    // Foreign workers must fail before touching even an aligned invalid pointer.
    let worker = std::thread::spawn(move || unsafe { manual_aim_words(&shared, 7, 8) });
    assert_eq!(worker.join().unwrap(), None);
}
#[test]
fn reused_actor_on_background_worker_cannot_replace_live_charge_state() {
    let shared = Arc::new(owned_fixture("owned-native-36"));
    let charges = Some(crate::abilities::Charges {
        capacity: 300,
        cost: 100,
        uses: 3,
    });
    shared.abilities.observe_native((1, 33, 1), 7, 2);
    shared
        .abilities
        .observe_charges((1, 33, 1), 7, [charges; 3]);
    let other = shared.clone();
    std::thread::spawn(move || {
        let mut bytes = owned_bytes();
        bytes[UNIT_ACTION..UNIT_ACTION + 0x8].copy_from_slice(&5usize.to_le_bytes());
        let entity = bytes.as_ptr() as usize;
        assert!(unsafe { owned_entity(&other, entity) }.is_none());
        assert!(!unsafe { observe_owned_abilities(&other, entity, (1, 33, 1), 7) });
    })
    .join()
    .unwrap();
    assert_eq!(shared.abilities.hud_skills().uses, [Some(3); 3]);
    let bytes = owned_bytes();
    assert!(unsafe { observe_owned_abilities(&shared, bytes.as_ptr() as usize, (1, 33, 1), 7) });
    // The live hook refreshes the cooldowns (all 0) but never the charges:
    // those come from the game's cooldown read only, so all three are ready.
    assert_eq!(shared.abilities.hud_skills().ready, [Some(true); 3]);
    assert!(owned_key(&shared, 8).is_none());
    shared
        .abilities
        .observe_actor((1, 33, 2), Some(7), Some((200_000, 200_000)), [0; 3]);
    assert!(owned_key(&shared, 7).is_none());
}
#[test]
fn attack_commit_observer_rejects_unaccepted_attacks_and_preserves_entity() {
    let mut bytes = [0u8; UNIT_TEST_SIZE];
    let mut queue = [0usize; 7];
    queue[2] = 5;
    bytes[UNIT_KIND..UNIT_KIND + 0x4].copy_from_slice(&15u32.to_le_bytes());
    bytes[UNIT_ACTION..UNIT_ACTION + 0x8].copy_from_slice(&3usize.to_le_bytes());
    bytes[UNIT_QUEUE..UNIT_QUEUE + 0x8].copy_from_slice(&1usize.to_le_bytes());
    bytes[UNIT_QUEUE + 8..UNIT_QUEUE + 8 + 0x8]
        .copy_from_slice(&(queue.as_ptr() as usize).to_le_bytes());
    bytes[UNIT_QUEUE + 0x10..UNIT_QUEUE + 0x10 + 0x8].copy_from_slice(&1usize.to_le_bytes());
    // Queued-branch entry: delay readable, but it is not a locked attack.
    let actor = bytes.as_ptr() as usize;
    assert_eq!(unsafe { queued_attack_delay(actor, 0) }, Some(5));
    assert_eq!(unsafe { locked_attack_hit_tick(actor, 0) }, None);
    // Locked branch as traced for Ninja: no new entry, start 13, factor 100.
    bytes[UNIT_QUEUE + 0x10..UNIT_QUEUE + 0x10 + 0x8].copy_from_slice(&0usize.to_le_bytes());
    bytes[UNIT_ACTION + 0x10..UNIT_ACTION + 0x10 + 0x8].copy_from_slice(&100usize.to_le_bytes());
    bytes[UNIT_ATTACK + 0x20..UNIT_ATTACK + 0x20 + 0x8].copy_from_slice(&13usize.to_le_bytes());
    let before = bytes;
    assert_eq!(unsafe { locked_attack_hit_tick(actor, 0) }, Some(13));
    bytes[UNIT_ACTION + 0x10..UNIT_ACTION + 0x10 + 0x8].copy_from_slice(&130usize.to_le_bytes());
    assert_eq!(unsafe { locked_attack_hit_tick(actor, 0) }, Some(10));
    bytes[UNIT_ACTION + 0x10..UNIT_ACTION + 0x10 + 0x8].copy_from_slice(&100usize.to_le_bytes());
    assert_eq!(bytes, before);
    assert!(unsafe { can_stop_action(actor, 3) });
    // Not BaseAttack, absent declared timing, zero factor, started
    // earlier (elapsed != 0) or a queue entry from this call: no proof.
    for (range, value) in [
        (
            UNIT_ATTACK + 0x2c..UNIT_ATTACK + 0x2c + 0x4,
            1u32.to_le_bytes().to_vec(),
        ),
        (
            UNIT_ATTACK + 0x30..UNIT_ATTACK + 0x30 + 0x4,
            (-1i32).to_le_bytes().to_vec(),
        ),
        (
            UNIT_ACTION + 0x10..UNIT_ACTION + 0x10 + 0x8,
            0usize.to_le_bytes().to_vec(),
        ),
        (
            UNIT_ACTION + 8..UNIT_ACTION + 8 + 0x8,
            1usize.to_le_bytes().to_vec(),
        ),
        (
            UNIT_QUEUE + 0x10..UNIT_QUEUE + 0x10 + 0x8,
            1usize.to_le_bytes().to_vec(),
        ),
    ] {
        let mut changed = before;
        changed[range].copy_from_slice(&value);
        let entity = changed.as_ptr() as usize;
        assert_eq!(unsafe { locked_attack_hit_tick(entity, 0) }, None);
    }
    bytes[UNIT_ACTION + 8..UNIT_ACTION + 8 + 0x8].copy_from_slice(&1usize.to_le_bytes());
    let mut effect = [0u8; 0x28];
    effect[..4].copy_from_slice(&10u32.to_le_bytes());
    bytes[UNIT_EFFECTS..UNIT_EFFECTS + 0x8]
        .copy_from_slice(&(effect.as_ptr() as usize).to_le_bytes());
    bytes[UNIT_EFFECTS + 8..UNIT_EFFECTS + 8 + 0x8].copy_from_slice(&1usize.to_le_bytes());
    assert!(!unsafe { can_stop_action(actor, 3) });
}
#[test]
fn native_observer_refreshes_spent_cooldown_before_charge_readiness() {
    // Charges come from the game's cooldown read (a 360-tick cycle, three
    // uses); the hook's own cooldown sample decides readiness right after a
    // consumer spends it.
    let shared = owned_fixture("owned-cooldown-36");
    let mut bytes = owned_bytes();
    shared.abilities.observe_charges(
        (1, 33, 1),
        7,
        [Some(crate::abilities::Charges {
            capacity: 360,
            cost: 120,
            uses: 3,
        }); 3],
    );
    let before = bytes;
    assert!(unsafe { observe_owned_abilities(&shared, bytes.as_ptr() as usize, (1, 33, 1), 7) });
    assert_eq!(shared.abilities.hud_skills().uses[0], Some(3));
    assert_eq!(bytes, before);
    bytes[UNIT_COOLDOWNS + 8..UNIT_COOLDOWNS + 8 + 0x8].copy_from_slice(&360usize.to_le_bytes());
    let after = bytes;
    assert!(unsafe { observe_owned_abilities(&shared, bytes.as_ptr() as usize, (1, 33, 1), 7) });
    assert_eq!(shared.abilities.hud_skills().uses[0], Some(0));
    assert_eq!(shared.abilities.hud_skills().ready[0], Some(false));
    assert_eq!(bytes, after);
}
#[test]
fn native_effect_reader_uses_three_skill_slots_and_rejects_absent_effects() {
    let mut bytes = [0xccu8; UNIT_TEST_SIZE];
    // Set distinct metadata with deliberately meaningless Arc/vtable
    // bytes: the reader must never dereference or clone those fields.
    bytes[UNIT_LEVEL..UNIT_LEVEL + 0x8].copy_from_slice(&3u64.to_le_bytes());
    bytes[UNIT_LEVEL_BONUS..UNIT_LEVEL_BONUS + 0x8].copy_from_slice(&2_000u64.to_le_bytes());
    for (slot, offset) in [0, 1, 2]
        .map(|i| UNIT_SKILLS + UNIT_SKILL_STRIDE * i)
        .into_iter()
        .enumerate()
    {
        bytes[offset + 0x10..offset + 0x18]
            .copy_from_slice(&(70_000u64 + slot as u64 * 10_000).to_le_bytes());
        bytes[offset + 0x18..offset + 0x20].copy_from_slice(&5_000u64.to_le_bytes());
        bytes[offset + 0x28..offset + 0x2c].copy_from_slice(&(6u32 + slot as u32).to_le_bytes());
        bytes[offset + 0x30..offset + 0x34].copy_from_slice(&(slot as u32).to_le_bytes());
    }
    let values = unsafe { read_ability_metadata(bytes.as_ptr() as usize) };
    for (slot, value) in values.into_iter().enumerate() {
        assert_eq!(
            value.unwrap(),
            crate::abilities::Descriptor {
                casting: slot as u32,
                target: 6 + slot as u32,
                range: 82_000 + slot as u64 * 10_000
            }
        );
    }
    bytes[UNIT_SKILLS + 0x30..UNIT_SKILLS + 0x30 + 0x4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(unsafe { read_ability_metadata(bytes.as_ptr() as usize) }[0].is_none());
}
#[test]
fn basic_attack_metadata_uses_current_effect_growth_and_bonus_without_pointer_calls() {
    let mut bytes = [0xccu8; UNIT_TEST_SIZE];
    bytes[UNIT_LEVEL..UNIT_LEVEL + 0x8].copy_from_slice(&3u64.to_le_bytes());
    bytes[UNIT_LEVEL_BONUS..UNIT_LEVEL_BONUS + 0x8].copy_from_slice(&2_000u64.to_le_bytes());
    bytes[UNIT_ATTACK + 0x10..UNIT_ATTACK + 0x10 + 0x8].copy_from_slice(&60_000u64.to_le_bytes());
    bytes[UNIT_ATTACK + 0x18..UNIT_ATTACK + 0x18 + 0x8].copy_from_slice(&5_000u64.to_le_bytes());
    bytes[UNIT_ATTACK + 0x28..UNIT_ATTACK + 0x28 + 0x4].copy_from_slice(&6u32.to_le_bytes());
    bytes[UNIT_ATTACK + 0x30..UNIT_ATTACK + 0x30 + 0x4].copy_from_slice(&0u32.to_le_bytes());
    let entity = bytes.as_ptr() as usize;
    assert_eq!(
        unsafe { read_effect_metadata(entity, UNIT_ATTACK) }
            .unwrap()
            .range,
        72_000
    );
    assert_eq!(
        unsafe { read_attack_maximum(entity, Some(12)) },
        Some(115_000)
    );
    assert_eq!(unsafe { read_attack_maximum(entity, None) }, None);
    bytes[UNIT_ATTACK + 0x10..UNIT_ATTACK + 0x10 + 0x8].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(unsafe { read_effect_metadata(bytes.as_ptr() as usize, UNIT_ATTACK) }.is_none());
    bytes[UNIT_ATTACK + 0x10..UNIT_ATTACK + 0x10 + 0x8].copy_from_slice(&60_000u64.to_le_bytes());
    bytes[UNIT_ATTACK + 0x30..UNIT_ATTACK + 0x30 + 0x4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(unsafe { read_effect_metadata(bytes.as_ptr() as usize, UNIT_ATTACK) }.is_none());
}
#[test]
fn the_cast_rules_read_the_effects_name_and_keep_their_exceptions() {
    let Some(rule) = CAST_RULE else {
        return;
    };
    let name = b"goblin_skill2";
    let mut effect = vec![0u8; rule.name_len + 8];
    let put = |effect: &mut Vec<u8>, pointer: usize, len: usize| {
        effect[rule.name_ptr..rule.name_ptr + 8].copy_from_slice(&pointer.to_le_bytes());
        effect[rule.name_len..rule.name_len + 8].copy_from_slice(&len.to_le_bytes());
    };
    put(&mut effect, name.as_ptr() as usize, name.len());
    let addr = effect.as_ptr() as usize;
    unsafe {
        assert_eq!(effect_name(&rule, addr), Some(&name[..]));
        // No effect, no name, or an implausible length: the game decides.
        assert_eq!(effect_name(&rule, 0), None);
        put(&mut effect, 0, name.len());
        assert_eq!(effect_name(&rule, addr), None);
        put(&mut effect, name.as_ptr() as usize, 0);
        assert_eq!(effect_name(&rule, addr), None);
        put(&mut effect, name.as_ptr() as usize, 65);
        assert_eq!(effect_name(&rule, addr), None);
    }
    // The kept rules: Skeleton's R, Witch's Q and Ferryman's R.
    for kept in ["skeleton_ult", "witch_skill1", "ferryman_ult"] {
        assert!(rule.kept.contains(&kept), "{kept}");
    }
    assert!(!rule.kept.contains(&"goblin_skill2"));
}
