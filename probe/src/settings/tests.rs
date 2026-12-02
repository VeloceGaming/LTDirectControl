//! Tests for `settings.rs`.
use super::*;
#[test]
fn shared_input_changes_only_on_apply_and_preserves_old_readers() {
    let store = Settings::new(None);
    let first = store.input_shared();
    assert!(Arc::ptr_eq(&first, &store.input_shared()));
    let mut v = store.snapshot();
    v.set("emotes", 0.);
    v.bind(
        "emote",
        0,
        Some(Chord {
            code: 0x55,
            mods: 0,
        }),
    );
    store.apply(v);
    let next = store.input_shared();
    assert!(!Arc::ptr_eq(&first, &next));
    assert_eq!(first.number("emotes"), 1.);
    assert_eq!(next.number("emotes"), 0.);
    assert_eq!(first.binding("emote")[0].unwrap().code, 0x54);
    assert_eq!(next.binding("emote")[0].unwrap().code, 0x55);
    assert!(next.0.get("acquisition").is_none());
}
#[test]
fn saved_keybinds_options_and_unknown_fields_survive_reload() {
    let root = std::env::temp_dir().join(format!(
        "lt-settings-52-{}-{}",
        std::process::id(),
        crate::platform_input::thread_id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
            root.join("controls.json"),
            br#"{"cursor_size":49,"low_health_effect":true,"other_mod":{"keep":3},"practice_mode":1.0,"practice_lineup":"harpy"}"#,
        )
        .unwrap();
    let store = Settings::new(Some(&root));
    let mut v = store.snapshot();
    v.bind(
        "q",
        0,
        Some(Chord {
            code: 0x45,
            mods: 0,
        }),
    );
    v.set("champion_mode", 1.);
    v.set("hover_outline", 0.);
    v.set("selection_debug", 1.);
    crate::acquisition::set_custom(&mut v, "workshop/hero", Some(135.5));
    store.apply(v);
    store.save().unwrap();
    let loaded = Settings::new(Some(&root));
    assert_eq!(loaded.size(), 49);
    assert!(loaded.low_health());
    // Hidden switches and texts (no control in the window) survive a save.
    assert!(loaded.hidden_switch("practice_mode"));
    assert!(!loaded.hidden_switch("not_there"));
    assert_eq!(loaded.text("practice_lineup").as_deref(), Some("harpy"));
    assert_eq!(loaded.number("champion_mode"), 1.);
    assert_eq!(loaded.number("hover_outline"), 0.);
    assert_eq!(loaded.number("selection_debug"), 1.);
    assert_eq!(
        crate::acquisition::custom(&loaded.snapshot(), "workshop/hero"),
        Some(135.5)
    );
    assert_eq!(
        loaded.acquisition_radius("workshop/hero", 160_000, Some(190_000)),
        160_000
    );
    assert_eq!(
        loaded.acquisition_radius("workshop/hero", 80_000, Some(190_000)),
        135_500
    );
    assert!(loaded.input_snapshot().0.get("acquisition").is_none());
    assert_eq!(
        loaded.snapshot().binding("q")[0],
        Some(Chord {
            code: 0x45,
            mods: 0
        })
    );
    assert_eq!(loaded.snapshot().0["other_mod"]["keep"], 3);
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn modified_command_suppresses_plain_move() {
    let v = Values::default();
    let mut raw = [false; 256];
    raw[2] = true;
    assert!(v.pressed("move", &raw));
    raw[0x10] = true;
    assert!(!v.pressed("move", &raw));
    assert!(v.pressed("attack_click", &raw));
    raw[0x51] = true;
    assert!(!v.pressed("q", &raw));
    assert!(v.pressed("preview_q", &raw));
}
#[test]
fn stat_rules_start_off_with_the_tested_defaults() {
    let fresh = Values(json!({"version": 1}));
    assert_eq!(fresh.number("athlete_stat_rules"), 0.);
    assert_eq!(fresh.number("stat_reaction_floor"), 12.);
    assert_eq!(fresh.number("stat_reaction_ceiling"), 35.);
    assert_eq!(fresh.number("stat_collision_margin"), 2.);
    // The sliders reach the base game's own floor and ceiling.
    for (key, value) in [
        ("stat_reaction_floor", crate::athlete_rules::VANILLA_FLOOR),
        (
            "stat_reaction_ceiling",
            crate::athlete_rules::VANILLA_CEILING,
        ),
    ] {
        let def = OPTIONS.iter().find(|o| o.key == key).unwrap();
        let Control::Slider(min, max, _, _) = def.control else {
            panic!("{key} is not a slider");
        };
        assert!((min..=max).contains(&f64::from(value)), "{key}");
    }
    // The window's defaults and the rules' own defaults agree.
    assert_eq!(
        fresh.number("stat_reaction_floor"),
        f64::from(crate::athlete_rules::FLOOR_DEFAULT)
    );
    assert_eq!(
        fresh.number("stat_reaction_ceiling"),
        f64::from(crate::athlete_rules::CEILING_DEFAULT)
    );
    assert_eq!(
        fresh.number("stat_collision_margin"),
        f64::from(crate::athlete_rules::MARGIN_DEFAULT)
    );
}
#[test]
fn migration_unknown_and_new_defaults() {
    let v = Values(json!({"cursor_size":49,"low_health_effect":true,"other_mod":{"keep":3}}));
    assert_eq!(v.number("cursor_size"), 49.);
    assert_eq!(v.number("low_health_effect"), 1.);
    assert_eq!(v.number("champion_mode"), 0.);
    assert_eq!(v.number("hover_outline"), 1.);
    assert_eq!(v.number("selection_debug"), 0.);
    assert_eq!(v.0["other_mod"]["keep"], 3);
}
#[test]
fn older_mod_sound_levels_are_not_carried_over_and_chosen_silence_stays_muted() {
    // Any level saved before 1.7.10 is not carried over: the start is 100%.
    let loud = Values(json!({"version": 1, "emote_volume": 40.0, "emote_sound": 1.0}));
    assert_eq!(loud.volume("mod_volume"), 1.);
    // Silence chosen before (0%, or the even older switch off): muted.
    for old in [
        json!({"emote_volume": 0.0}),
        json!({"emote_sound": 0.0}),
        json!({"emote_sound": false}),
    ] {
        let v = Values(old);
        assert_eq!(v.number("mod_sounds_mute"), 1.);
        assert_eq!(v.volume("mod_volume"), 0.);
    }
    // Unmuting gives the start; a level set with the new slider is kept.
    let mut set = Values(json!({"emote_volume": 0.0}));
    set.set("mod_sounds_mute", 0.);
    assert_eq!(set.volume("mod_volume"), 1.);
    set.set("mod_volume", 43.);
    assert_eq!(set.number("mod_volume"), 45.);
}
#[test]
fn older_sound_settings_carry_over_to_the_sound_page() {
    // "Interface sounds" off before 1.7.10: the Interface volume starts muted.
    let off = Values(json!({"version": 1, "interface_sounds": false}));
    assert_eq!(off.number("interface_mute"), 1.);
    assert_eq!(off.loudness("interface_level"), 0.);
    let on = Values(json!({"version": 1, "interface_sounds": 1.0}));
    assert_eq!(on.volume("interface_level"), 0.75);
    // Saved switches keep their values as Off/On choices.
    let old = Values(json!({"version": 1, "skill_ready_sound": true, "denied_cast_sound": false}));
    assert_eq!(old.number("skill_ready_sound"), 1.);
    assert_eq!(old.number("denied_cast_sound"), 0.);
    // A mute keeps the level for unmuting.
    let mut v = Values::default();
    v.set("effects_level", 60.);
    v.set("effects_mute", 1.);
    assert_eq!(v.loudness("effects_level"), 0.);
    v.set("effects_mute", 0.);
    assert_eq!(v.volume("effects_level"), 0.6);
    // Restore this page resets the mutes with the levels.
    v.set("effects_mute", 1.);
    v.reset_page(PAGE_SOUND);
    assert_eq!(v.volume("effects_level"), 0.75);
}
#[test]
fn mod_sounds_start_at_100_each_kind_at_75_and_they_multiply() {
    let mut v = Values::default();
    for key in [
        "mod_volume",
        "effects_level",
        "interface_level",
        "communication_level",
    ] {
        let start = if key == "mod_volume" { 100. } else { 75. };
        assert_eq!(v.number(key), start);
    }
    let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
    assert!(near(v.loudness("effects_level"), 0.75));
    // One kind alone up or down.
    v.set("interface_level", 100.);
    assert!(near(v.loudness("interface_level"), 1.));
    v.set("communication_level", 40.);
    assert!(near(v.loudness("communication_level"), 0.4));
    // Mod sounds turns every kind down together.
    v.set("mod_volume", 50.);
    assert!(near(v.loudness("interface_level"), 0.5));
    assert!(near(v.loudness("effects_level"), 0.375));
}
#[test]
fn the_remembered_zoom_is_unset_until_saved_and_stays_in_the_wheels_range() {
    let mut v = Values::default();
    assert_eq!(v.number("camera_zoom"), 0.);
    v.set("camera_zoom", 1.75);
    assert_eq!(v.number("camera_zoom"), 1.75);
    v.set("camera_zoom", 9.);
    assert_eq!(v.number("camera_zoom"), 3.);
}
#[test]
fn rebind_restore_and_validate() {
    let mut v = Values::default();
    let c = Chord {
        code: 0x57,
        mods: 0,
    };
    assert_eq!(v.conflicts(c, "q", 0), vec![("w", 0)]);
    v.bind("move", 0, None);
    assert!(!v.essential());
    v.reset_page(1);
    assert!(v.essential());
    v.set("pan_speed", 99.);
    assert_eq!(v.number("pan_speed"), 3.);
}
#[test]
fn key_caps_show_short_key_names_with_modifier_prefixes() {
    let short = |code, mods| {
        let mut s = String::new();
        Chord { code, mods }.short(&mut s);
        s
    };
    for (code, mods, name) in [
        (0x51, 0, "Q"),
        (0x37, 0, "7"),
        (0x7a, 0, "F11"),
        (0x87, 0, "F24"),
        (1, 0, "M1"),
        (2, 0, "M2"),
        (4, 0, "M3"),
        (5, 0, "M4"),
        (6, 0, "M5"),
        (9, 0, "Tab"),
        (0x20, 0, "Spc"),
        (0x24, 0, "Home"),
        (0x23, 0, "End"),
        (8, 0, "Bksp"),
        (0x26, 0, "Up"),
        (0x28, 0, "Dn"),
        (0x25, 0, "Lft"),
        (0x27, 0, "Rgt"),
        (0x12, 0, "Alt"),
        (0xc0, 0, "`"),
        (0xba, 0, ";"),
        (0xdf, 0, "K223"),
        (0x0d, 0, "Ent"),
        (0x2e, 2, "C+Del"),
        (0x61, 0, "N1"),
        (0x42, 1, "S+B"),
        (0x42, 2, "C+B"),
        (0x42, 4, "A+B"),
        (0x7b, 7, "C+S+A+F12"),
    ] {
        assert_eq!(short(code, mods), name, "{code:#x} {mods}");
    }
    // The full names stay for the Settings window.
    assert_eq!(
        Chord {
            code: 0x42,
            mods: 1
        }
        .label(),
        "Shift + B"
    );
    assert_eq!(
        Chord {
            code: 0xba,
            mods: 6
        }
        .label(),
        "Ctrl + Alt + ;"
    );
    assert_eq!(
        Chord {
            code: 0x22,
            mods: 0
        }
        .label(),
        "Page Down"
    );
    // A cap shows the first bound chord; none when both are cleared.
    let mut v = Values::default();
    assert_eq!(
        v.shown_chord("shop"),
        Some(Chord {
            code: 0x50,
            mods: 0
        })
    );
    v.bind("shop", 0, None);
    assert_eq!(v.shown_chord("shop"), None);
    v.bind(
        "shop",
        1,
        Some(Chord {
            code: 0x42,
            mods: 1,
        }),
    );
    assert_eq!(
        v.shown_chord("shop"),
        Some(Chord {
            code: 0x42,
            mods: 1
        })
    );
}
