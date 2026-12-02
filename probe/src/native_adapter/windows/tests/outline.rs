//! Hook tests (run once per game version): outline.
use super::*;
#[test]
fn outline_roles_merge_same_unit_and_keep_target_thinner_than_hover() {
    let enemy = crate::combat::Unit {
        id: 29,
        position: (200_000, 200_000),
        radius: 20_000,
        is_champion: true,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: None,
    };
    let other = crate::combat::Unit { id: 30, ..enemy };
    let targets = OutlineTargets {
        hover: Some(enemy),
        attack: Some(other),
        click: None,
    };
    let now = std::time::Instant::now();
    assert_eq!(
        targets.for_unit(enemy.id, now).unwrap().1,
        OutlineRole::Hover
    );
    assert_eq!(
        targets.for_unit(other.id, now).unwrap().1,
        OutlineRole::Attack
    );
    assert!(targets.for_unit(31, now).is_none());
    let merged = OutlineTargets {
        hover: Some(enemy),
        attack: Some(enemy),
        click: None,
    };
    assert_eq!(
        merged.for_unit(enemy.id, now).unwrap().1,
        OutlineRole::Hover
    );
    let target_only = OutlineTargets {
        hover: None,
        attack: Some(enemy),
        click: None,
    };
    assert_eq!(
        target_only.for_unit(enemy.id, now).unwrap().1,
        OutlineRole::Attack
    );
    let ally = crate::combat::Unit {
        friendly: true,
        ..enemy
    };
    assert!(OutlineTargets {
        hover: None,
        attack: Some(ally),
        click: Some((ally.id, now)),
    }
    .for_unit(ally.id, now)
    .is_none());
    assert!(OutlineRole::Attack.offset() < OutlineRole::Hover.offset());
    assert_eq!(OutlineRole::Attack.offset(), 2. / 3.);
    assert_eq!(OutlineRole::Hover.offset(), 1.2);
    assert!(OutlineTargets::default().for_unit(enemy.id, now).is_none());
}
#[test]
fn click_pulse_wins_once_then_settles_to_hover_or_target() {
    use std::time::{Duration, Instant};
    let unit = crate::combat::Unit {
        id: 29,
        position: (200_000, 200_000),
        radius: 20_000,
        is_champion: true,
        is_minion: false,
        friendly: false,
        in_cc: false,
        is_tower: false,
        body: None,
    };
    let at = Instant::now();
    for hovered in [false, true] {
        let targets = OutlineTargets {
            hover: hovered.then_some(unit),
            attack: Some(unit),
            click: Some((unit.id, at)),
        };
        let first = targets.for_unit(unit.id, at).unwrap();
        assert_eq!((first.1, first.2), (OutlineRole::Click, 3.));
        let middle = targets
            .for_unit(unit.id, at + Duration::from_millis(60))
            .unwrap();
        assert_eq!(middle.1, OutlineRole::Click);
        let end = targets
            .for_unit(unit.id, at + crate::movement::ATTACK_CLICK_DURATION)
            .unwrap();
        assert_eq!(
            end.1,
            if hovered {
                OutlineRole::Hover
            } else {
                OutlineRole::Attack
            }
        );
        assert!(first.2 > middle.2 && middle.2 > end.2);
        // A repeated click restarts even on the same identity.
        let repeated = OutlineTargets {
            click: Some((unit.id, at + Duration::from_secs(1))),
            ..targets
        };
        assert_eq!(
            repeated
                .for_unit(unit.id, at + Duration::from_secs(1))
                .unwrap()
                .2,
            3.
        );
        // A stale click cannot pulse another attack, an ally, or
        // a hovered unit after its attack order was cancelled.
        let cancelled = OutlineTargets {
            attack: None,
            ..targets
        };
        let role = cancelled.for_unit(unit.id, at).map(|(_, r, _)| r);
        assert_eq!(role, hovered.then_some(OutlineRole::Hover));
        let replaced = OutlineTargets {
            click: Some((30, at)),
            ..targets
        };
        assert_eq!(replaced.for_unit(unit.id, at).unwrap().1, end.1);
    }
}
#[test]
fn spectator_layout_lease_switches_and_restores_both_native_flags() {
    for (original_wide, original_ui_wide) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let mut config = [0x55u8; 0x60];
        config[CONFIG_FULL_WIDTH] = original_wide;
        config[CONFIG_COMPACT_SIDE] = 1;
        let original = config;
        let addr = config.as_mut_ptr() as usize;
        let mut ui = vec![0x33u8; INGAME_FULL_WIDTH + 0x1c];
        let live = ui.as_mut_ptr() as usize;
        unsafe {
            std::ptr::write_unaligned((live + INGAME_CONFIG_LINK) as *mut usize, addr - 0x18);
            ui[INGAME_FULL_WIDTH] = original_ui_wide;
            let original_ui = ui.clone();
            let lease = CameraLease::capture(101, addr, live);
            assert!(lease.full_width(101, addr, live));
            assert_eq!((config[CONFIG_FULL_WIDTH], ui[INGAME_FULL_WIDTH]), (1, 1));
            config[CONFIG_CAMERA..CONFIG_CAMERA + 16].fill(2);
            config[CONFIG_VISION] = 2;
            ui[INGAME_FULL_WIDTH] = 0;
            assert!(lease.full_width(101, addr, live));
            let overridden = config;
            let overridden_ui = ui.clone();
            let mut other = [0x33u8; 0x60];
            let other_before = other;
            let other_addr = other.as_mut_ptr() as usize;
            let mut other_ui = ui.clone();
            let other_live = other_ui.as_mut_ptr() as usize;
            for (v, c, u) in [
                (102, addr, live),
                (101, other_addr, live),
                (101, addr, other_live),
                (101, addr, 0),
            ] {
                assert!(!lease.full_width(v, c, u));
                assert!(!lease.restore(v, c, u));
            }
            assert_eq!(config, overridden);
            assert_eq!(ui, overridden_ui);
            assert_eq!(other, other_before);
            assert_eq!(other_ui, overridden_ui);
            // Even an identical UI address must still link to this config.
            std::ptr::write_unaligned((live + INGAME_CONFIG_LINK) as *mut usize, other_addr - 0x18);
            assert!(!lease.full_width(101, addr, live));
            assert!(!lease.restore(101, addr, live));
            assert_eq!(config, overridden);
            assert_eq!(ui[INGAME_FULL_WIDTH], 1);
            std::ptr::write_unaligned((live + INGAME_CONFIG_LINK) as *mut usize, addr - 0x18);
            assert!(lease.restore(101, addr, live));
            assert_eq!(config, original);
            assert_eq!(ui, original_ui);
            other[CONFIG_FULL_WIDTH] = 1 - original_wide;
            other_ui[INGAME_FULL_WIDTH] = 1 - original_ui_wide;
            std::ptr::write_unaligned(
                (other_live + INGAME_CONFIG_LINK) as *mut usize,
                other_addr - 0x18,
            );
            let fresh_original = other;
            let fresh_ui = other_ui.clone();
            let fresh = CameraLease::capture(102, other_addr, other_live);
            assert!(fresh.full_width(102, other_addr, other_live));
            assert!(fresh.restore(102, other_addr, other_live));
            assert_eq!(other, fresh_original);
            assert_eq!(other_ui, fresh_ui);
        }
    }
}
#[test]
fn live_ingame_downcast_checks_type_and_shared_config_before_layout_access() {
    let config = [0u8; 0x60];
    let addr = config.as_ptr() as usize;
    let mut ui = vec![0u8; INGAME_FULL_WIDTH + 0x1c];
    let object = ui.as_mut_ptr() as usize;
    let mut any_table = [0usize; 4];
    any_table[3] = fake_ui_type_id as *const () as usize;
    let mut pair = [object, any_table.as_ptr() as usize];
    let mut table = [0usize; 11];
    table[10] = fake_ui_any as *const () as usize;
    let mut node = [0usize; 0x240 / 8];
    node[0x230 / 8] = pair.as_ptr() as usize;
    node[0x238 / 8] = table.as_ptr() as usize;
    let node_addr = node.as_ptr() as usize;
    unsafe {
        assert_eq!(ingame_ui_from_node(0, addr), None);
        assert_eq!(ingame_ui_from_node(node_addr, addr), None);
        std::ptr::write_unaligned((object + INGAME_CONFIG_LINK) as *mut usize, addr - 0x18);
        assert_eq!(ingame_ui_from_node(node_addr, addr), Some(object));
        std::ptr::write(
            any_table.as_mut_ptr().add(3),
            fake_other_type_id as *const () as usize,
        );
        assert_eq!(ingame_ui_from_node(node_addr, addr), None);
        std::ptr::write(pair.as_mut_ptr(), 0);
        assert_eq!(ingame_ui_from_node(node_addr, addr), None);
        std::ptr::write(node.as_mut_ptr().add(0x238 / 8), 0);
        assert_eq!(ingame_ui_from_node(node_addr, addr), None);
    }
}
#[test]
fn mixed_sprite_circle_text_pass_moves_sprites_and_drops_auxiliaries_once() {
    let commands = fake_commands([3, 4, 7, 8, 3]);
    let vector = NativeCommandVec {
        capacity: commands.len(),
        pointer: commands.as_ptr() as usize,
        length: commands.len(),
    };
    let before = commands.each_ref().map(|c| c.0);
    let mut destination = fake_commands([0, 0]);
    DROPPED_COMMANDS.with(|d| d.borrow_mut().clear());
    unsafe {
        assert!(valid_command_vec(vector));
        assert!(supported_outline_commands(vector));
        assert_eq!(sprite_count(vector), 2);
        assert_eq!(
            take_outline_commands(
                vector,
                Some(destination.as_mut_ptr() as *mut u8),
                spy_drop_command
            ),
            2
        );
    }
    assert_eq!(destination[0].0, before[0]);
    assert_eq!(destination[1].0, before[4]);
    assert_eq!(commands.each_ref().map(|c| c.0), before);
    DROPPED_COMMANDS.with(|d| assert_eq!(*d.borrow(), [(4, 11), (7, 12), (8, 13)]));
}
#[test]
fn fallback_drops_every_known_command_once_without_moving_original() {
    let commands = fake_commands([3, 4, 7, 8, 3]);
    let vector = NativeCommandVec {
        capacity: commands.len(),
        pointer: commands.as_ptr() as usize,
        length: commands.len(),
    };
    let before = commands.each_ref().map(|c| c.0);
    DROPPED_COMMANDS.with(|d| d.borrow_mut().clear());
    unsafe {
        assert_eq!(take_outline_commands(vector, None, spy_drop_command), 0);
    }
    assert_eq!(commands.each_ref().map(|c| c.0), before);
    DROPPED_COMMANDS
        .with(|d| assert_eq!(*d.borrow(), [(3, 10), (4, 11), (7, 12), (8, 13), (3, 14)]));
}
#[test]
fn canvas_transforms_stay_around_their_sprites_in_an_outline_pass() {
    // A mod drawing a unit inside a moved and scaled canvas (tags 18, 19).
    let commands = fake_commands([4, 18, 3, 19, 7]);
    let vector = NativeCommandVec {
        capacity: commands.len(),
        pointer: commands.as_ptr() as usize,
        length: commands.len(),
    };
    assert!(unsafe { supported_outline_commands(vector) });
    let mut out = fake_commands([0, 0, 0, 0, 0]);
    DROPPED_COMMANDS.with(|d| d.borrow_mut().clear());
    let moved = unsafe {
        take_outline_commands(vector, Some(out.as_mut_ptr() as *mut u8), spy_drop_command)
    };
    assert_eq!(moved, 3);
    let tags: Vec<u64> = out[..3]
        .iter()
        .map(|c| unsafe { command_tag(c as *const _ as *const u8) })
        .collect();
    assert_eq!(tags, [18, 3, 19]);
    DROPPED_COMMANDS.with(|d| assert_eq!(*d.borrow(), [(4, 10), (7, 14)]));
}
#[test]
fn unknown_commands_are_rejected_and_never_given_to_native_destructor() {
    let commands = fake_commands([4, 20, 7]);
    let vector = NativeCommandVec {
        capacity: commands.len(),
        pointer: commands.as_ptr() as usize,
        length: commands.len(),
    };
    assert!(!unsafe { supported_outline_commands(vector) });
    DROPPED_COMMANDS.with(|d| d.borrow_mut().clear());
    unsafe {
        take_outline_commands(vector, None, spy_drop_command);
    }
    DROPPED_COMMANDS.with(|d| assert_eq!(*d.borrow(), [(4, 10), (7, 12)]));
}
#[test]
fn all_native_command_variants_are_accepted_with_bounded_pass_size() {
    let commands = fake_commands(std::array::from_fn::<_, 19, _>(|i| i as u64));
    let mut vector = NativeCommandVec {
        capacity: commands.len(),
        pointer: commands.as_ptr() as usize,
        length: commands.len(),
    };
    assert!(unsafe { supported_outline_commands(vector) });
    vector.capacity = MAX_BODY_COMMANDS + 1;
    vector.length = MAX_BODY_COMMANDS + 1;
    assert!(!unsafe { valid_command_vec(vector) });
}
#[test]
fn steering_uses_current_borrow_without_previous_command_or_saved_address() {
    let shared = owned_fixture("owned-steering-36");
    STOP_TICKET.set(None);
    let first = owned_bytes();
    let second = owned_bytes();
    for bytes in [&first, &second] {
        let entity = bytes.as_ptr() as usize;
        assert_eq!(
            unsafe {
                owned_steering(
                    &shared,
                    7,
                    entity + UNIT_POSITION,
                    entity + UNIT_POSITION + 8,
                )
            },
            Some((1, 33, 1))
        );
        assert!(unsafe {
            owned_steering(
                &shared,
                7,
                entity + UNIT_POSITION,
                entity + UNIT_POSITION + 0x10,
            )
        }
        .is_none());
        assert!(unsafe {
            owned_steering(
                &shared,
                8,
                entity + UNIT_POSITION,
                entity + UNIT_POSITION + 8,
            )
        }
        .is_none());
    }
    let mut wrong = owned_bytes();
    wrong[UNIT_KIND..UNIT_KIND + 0x4].copy_from_slice(&12u32.to_le_bytes());
    let entity = wrong.as_ptr() as usize;
    assert!(unsafe {
        owned_steering(
            &shared,
            7,
            entity + UNIT_POSITION,
            entity + UNIT_POSITION + 8,
        )
    }
    .is_none());
    assert!(unsafe { owned_steering(&shared, 7, 0, 8) }.is_none());
}
