//! Hook tests (run once per game version): view.
use super::*;
#[test]
fn camera_target_is_free_mode_on_the_map_and_touches_nothing_else() {
    for (at, kept) in [
        ((200., 300.), (200., 300.)),
        ((-40., 1200.), (0., 960.)),
        ((960., 0.), (960., 0.)),
    ] {
        let mut config = [0xccu8; 0x60];
        let addr = config.as_mut_ptr() as usize;
        unsafe {
            set_free_config(addr, at);
        }
        let word = |at: usize| {
            config[CONFIG_CAMERA + at..CONFIG_CAMERA + at + 4]
                .try_into()
                .unwrap()
        };
        assert_eq!(u32::from_le_bytes(word(0)), 1);
        assert_eq!(f32::from_le_bytes(word(4)), kept.0);
        assert_eq!(f32::from_le_bytes(word(8)), kept.1);
        assert!(config[..CONFIG_CAMERA]
            .iter()
            .chain(config[CONFIG_CAMERA + 12..].iter())
            .all(|b| *b == 0xcc));
    }
}
#[test]
fn following_is_the_follow_mode_with_the_snap_flag_set() {
    // 1.7.2-dev8: mode 2 on (side, lane), the view's snap flag set so the
    // update skips its easing; nothing else written.
    let mut config = [0xccu8; 0x60];
    let mut view = vec![0xccu8; VIEW_FOLLOW_SNAP + 8];
    unsafe {
        set_follow_config(
            view.as_mut_ptr() as usize,
            config.as_mut_ptr() as usize,
            1,
            2,
        );
    }
    let at = |n: usize| &config[CONFIG_CAMERA + n..];
    assert_eq!(u32::from_le_bytes(at(0)[..4].try_into().unwrap()), 2);
    assert_eq!(u32::from_le_bytes(at(4)[..4].try_into().unwrap()), 2);
    assert_eq!(usize::from_le_bytes(at(8)[..8].try_into().unwrap()), 1);
    assert!(config[CONFIG_CAMERA + 16..].iter().all(|b| *b == 0xcc));
    assert_eq!(view[VIEW_FOLLOW_SNAP], 1);
    assert!(view
        .iter()
        .enumerate()
        .all(|(i, b)| i == VIEW_FOLLOW_SNAP || *b == 0xcc));
}
#[test]
fn spectator_filter_covers_press_release_and_preserves_mouse_zoom() {
    for tag in [0x8000000000000006, 0x8000000000000007] {
        assert!(spectator_key_is_owned(tag, 0x17)); // default S pause shortcut
        assert!(spectator_key_is_owned(tag, 4)); // default Tab info shortcut
        assert!(!spectator_key_is_owned(tag, 0x3d));
        assert!(!spectator_key_is_owned(tag, 0x3e));
        assert!(!spectator_key_is_owned(tag, 0x21));
    }
    for tag in [
        0,
        0x8000000000000001,
        0x8000000000000003,
        0x8000000000000004,
        0x8000000000000005,
        0x800000000000000d,
    ] {
        assert!(!spectator_key_is_owned(tag, 0x17));
    }
}
#[test]
fn scoped_config_restores_every_overridden_bit() {
    let mut config = [0u8; 0x60];
    config[0] = 1;
    config[CONFIG_PAUSED] = 1;
    config[0x10..0x14].copy_from_slice(&1u32.to_le_bytes());
    config[0x14..0x18].copy_from_slice(&3.0f32.to_bits().to_le_bytes());
    let before = config;
    use crate::native_timing::{playback_plan, Phase};
    let control = playback_plan(Some(Phase::Running));
    let snapshot = unsafe { PlaybackOverride::apply(config.as_mut_ptr() as usize, control) };
    assert_eq!(config[0], 0);
    assert_eq!(config[CONFIG_PAUSED], 0);
    assert_eq!(
        u32::from_le_bytes(config[0x14..0x18].try_into().unwrap()),
        1.0f32.to_bits()
    );
    drop(snapshot);
    assert_eq!(config, before);
    let ai = playback_plan(Some(Phase::Ai));
    let snapshot = unsafe { PlaybackOverride::apply(config.as_mut_ptr() as usize, ai) };
    assert_eq!(config[CONFIG_PAUSED], 1); // Spectator pause survives AI handoff.
    assert_eq!((config[0], config[0x10]), (0, 0)); // Sync and mode still forced.
    assert_eq!(snapshot.speed, 3.0f32.to_bits());
    // The game's speed field is left alone in AI control (1.5.1-dev1).
    assert_eq!(
        u32::from_le_bytes(config[0x14..0x18].try_into().unwrap()),
        3.0f32.to_bits()
    );
    drop(snapshot);
    assert_eq!(config, before);
}
#[test]
fn only_overwritten_playback_fields_are_put_back() {
    use crate::native_timing::{playback_plan, Phase};
    let mut config = [0u8; 0x60];
    config[0] = 1;
    config[0x10..0x14].copy_from_slice(&2u32.to_le_bytes());
    config[0x14..0x18].copy_from_slice(&1.0f32.to_bits().to_le_bytes());
    let speed =
        |c: &[u8; 0x60]| f32::from_bits(u32::from_le_bytes(c[0x14..0x18].try_into().unwrap()));
    // AI control: a speed the game writes during the viewer update stays.
    let snapshot = unsafe {
        PlaybackOverride::apply(config.as_mut_ptr() as usize, playback_plan(Some(Phase::Ai)))
    };
    config[0x14..0x18].copy_from_slice(&2.0f32.to_bits().to_le_bytes());
    config[CONFIG_PAUSED] = 1;
    drop(snapshot);
    assert_eq!(speed(&config), 2.0);
    assert_eq!(config[CONFIG_PAUSED], 1);
    assert_eq!((config[0], config[0x10]), (1, 2)); // Forced fields restored.
                                                   // Control: a speed written during the viewer update is undone.
    let snapshot = unsafe {
        PlaybackOverride::apply(
            config.as_mut_ptr() as usize,
            playback_plan(Some(Phase::Running)),
        )
    };
    assert_eq!(speed(&config), 1.0);
    config[0x14..0x18].copy_from_slice(&3.0f32.to_bits().to_le_bytes());
    drop(snapshot);
    assert_eq!(speed(&config), 2.0);
}
