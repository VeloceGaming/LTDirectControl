//! Tests for `settings_ui.rs`.
#[test]
/// Every template the mod spawns, in every language: balanced braces
/// and exactly one root node with nothing outside it.
fn every_window_template_stays_whole_in_every_language() {
    for (i, (code, _)) in crate::lang::LANGS.iter().enumerate() {
        crate::lang::set_for_test(Some(i));
        let [stats_own, stats_target] = crate::stats_ui::templates_for_test();
        for (name, source) in [
            ("settings", super::template()),
            ("shop", crate::shop_ui::template_for_test()),
            ("session", crate::session_ui::template_for_test()),
            ("hud", crate::player_hud::template_for_test()),
            ("hud item tile", crate::player_hud::tile_for_test()),
            ("emotes", crate::emotes::template_for_test()),
            ("team", crate::team_status::template_for_test()),
            ("team item tile", crate::team_status::tile_for_test()),
            ("stats", stats_own.clone()),
            ("stats target", stats_target.clone()),
            ("state plate", crate::state_plate::plate_template_for_test()),
        ] {
            if let Err(e) = crate::lang::check_template(&source) {
                panic!("{code} {name}: {e}");
            }
        }
    }
    crate::lang::set_for_test(None);
}
#[test]
fn the_template_check_refuses_a_node_outside_the_root() {
    assert!(crate::lang::check_template("root:empty { #a:color { } }").is_ok());
    assert!(crate::lang::check_template("root:empty { } #a:color { }").is_err());
    assert!(crate::lang::check_template("root:empty { }\n#a:color { }").is_err());
    assert!(crate::lang::check_template("root:empty { text: \"}\"; }").is_ok());
    assert!(crate::lang::check_template("#a:color { x: 1px; }").is_ok());
    assert!(crate::lang::check_template("").is_err());
}

use super::*;
#[test]
fn a_slider_reaches_both_ends_and_keeps_the_thumb_under_the_cursor() {
    // Drawn at twice the design size from x = 100.
    let at = |cursor| slide_ratio_in(cursor, 100., 540., SLIDER_W);
    assert_eq!(at(-500.), 0.);
    assert_eq!(at(100.), 0.);
    assert_eq!(at(150.), 0.);
    assert_eq!(at(600.), 1.);
    assert_eq!(at(5000.), 1.);
    assert!((at(370.) - 0.5).abs() < 1e-6);
    // The thumb's centre is where the cursor is (design pixels).
    let thumb_x = |r| thumb_x_in(r, SLIDER_W);
    assert!((thumb_x(at(370.)) - 135.).abs() < 1e-6);
    assert_eq!((thumb_x(0.), thumb_x(1.)), (25., 245.));
    assert_eq!(slide_ratio_in(10., 0., 0., SLIDER_W), 0.);
    // A volume row's narrower slider.
    assert_eq!(thumb_x_in(1., VOLUME_W), 189.);
}
#[test]
fn the_colour_text_follows_its_option_to_another_row_slot() {
    let shown = (Some(7), "#1c1a18".to_owned(), 0x1c1a18);
    // Scrolled: the new slot's native field is empty and must not be
    // read as typed text.
    assert_eq!(
        hex_step(&shown, "row4", "row2", 7, 0x1c1a18, ""),
        HexStep::Moved
    );
    assert_eq!(
        hex_step(&shown, "row4", "row4", 7, 0x1c1a18, "#1c1a18"),
        HexStep::Same
    );
    assert_eq!(
        hex_step(&shown, "row4", "row4", 7, 0x1c1a18, "#1c1a1"),
        HexStep::Typed
    );
    // Reset changed the draft; first shown.
    assert_eq!(
        hex_step(&shown, "row4", "row4", 7, 0x202020, "#1c1a18"),
        HexStep::Show
    );
    let none = (None, String::new(), 0);
    assert_eq!(hex_step(&none, "", "row4", 7, 0x1c1a18, ""), HexStep::Show);
    // Editing shows as a frame, not a caret.
    assert!(acquisition_panel::edit_plate(true).contains("fdee00ff"));
    assert!(!acquisition_panel::edit_plate(false).contains("fdee00ff"));
}
#[test]
fn resume_only_our_pause_in_the_same_session() {
    let bound = Some(((1, 2, 3), 4));
    assert!(should_resume(true, bound, bound, Some(Phase::Paused)));
    assert!(!should_resume(false, bound, bound, Some(Phase::Paused)));
    assert!(!should_resume(
        true,
        bound,
        Some(((1, 2, 3), 5)),
        Some(Phase::Paused)
    ));
    assert!(!should_resume(true, bound, bound, Some(Phase::Running)));
    assert!(!should_resume(true, bound, bound, Some(Phase::Released)));
}
#[test]
fn capture_waits_for_opening_click_and_handles_conflict_and_escape() {
    let mut ui = SettingsUi {
        capture: Some((6, 0)),
        ..Default::default()
    };
    let mut keys = Keys {
        focused: true,
        ..Keys::default()
    };
    keys.raw.0[1] = true;
    ui.capture(keys);
    assert!(!ui.capture_armed);
    keys.raw.0[1] = false;
    ui.capture(keys);
    assert!(ui.capture_armed);
    keys.raw.0[0x57] = true;
    ui.capture(keys);
    assert_eq!(
        ui.pending,
        Some((
            6,
            0,
            Chord {
                code: 0x57,
                mods: 0
            }
        ))
    );
    assert_eq!(
        ui.draft.binding("q")[0],
        Some(Chord {
            code: 0x51,
            mods: 0
        })
    );
    ui.capture = Some((6, 0));
    ui.pending = None;
    keys.raw.0[0x57] = false;
    keys.raw.0[0x1b] = true;
    ui.capture(keys);
    assert!(ui.capture.is_none());
    assert!(ui.pending.is_none());
}
#[test]
fn layout_matches_measured_design_spacing() {
    // Advanced has its own fixed body; Combat retains its original spacing.
    let (combat, _) = layout(0);
    assert_eq!(combat[0], (Entry::Section("Targeting"), 0.));
    assert_eq!(combat[1].1, 34.);
    assert_eq!(combat[2].1, 124.);
    assert_eq!(combat[4], (Entry::Section("Ability casting"), 322.));
    assert_eq!(layout(6), (vec![(Entry::Acquisition, 0.)], 475.));
    assert!(max_scroll(4) > 0.); // the stat rule rows make Advanced scroll
    assert!(!combat.iter().any(|(e, _)| *e == Entry::Section("Attacks")));
    assert!(layout(4)
        .0
        .iter()
        .any(|(e, _)| *e == Entry::Section("Attacks")));
    // Keybinds: hint, section at 69, header at 103, first row at 132.
    let (keys, _) = layout(1);
    assert_eq!(keys[0], (Entry::Hint, 0.));
    assert_eq!(keys[1].1, 69.);
    assert_eq!(keys[2], (Entry::Head, 103.));
    assert_eq!(keys[3], (Entry::Bind(0), 132.));
    assert_eq!(
        keys.iter()
            .filter(|(e, _)| matches!(e, Entry::Bind(_)))
            .count(),
        BINDINGS.len()
    );
    // Interface: the Language section (142 px) comes first; the cursor
    // preview follows the size row; next section at 212 + 142.
    let (iface, _) = layout(3);
    assert_eq!(iface[0], (Entry::Section("Language"), 0.));
    assert_eq!(iface[4], (Entry::Cursor, 124. + 142.));
    assert_eq!(iface[5].1, 212. + 142.);
    // Camera fits; the new Interface debug section uses the existing
    // scrollbar and retains the design's 24 px bottom padding.
    assert!(max_scroll(1) > 0.);
    assert!(max_scroll(0) > 0.);
    assert_eq!(max_scroll(2), 0.);
    // Emotes have a fixed body; Interface retains its scrolling viewport.
    // + 90 for the HUD tooltips row; + 62 for the HUD motion switch (motion: switch);
    // + 28 for Unit highlight, a three-way choice instead of a switch;
    // + 62 for the Live rating switch (1.6.2-dev1); + 90 for the attack
    // range colour's swatches (1.7.9-dev9). The Sounds section moved to
    // the Sound page (1.7.10).
    assert_eq!(max_scroll(3), 57. + 142. + 90. + 62. + 28. + 62. + 90.);
    assert_eq!(max_scroll(PAGE_EMOTES), 0.);
    // Sound: four volume rows (their mutes drawn inside them), four
    // Off/On rows, then the notice.
    let (sound, _) = layout(PAGE_SOUND);
    let opts = |e: &&(Entry, f32)| match e.0 {
        Entry::Opt(i) => Some(OPTIONS[i].control),
        _ => None,
    };
    assert_eq!(sound[0], (Entry::Section("Volume"), 0.));
    assert_eq!(
        sound
            .iter()
            .filter_map(|e| opts(&e))
            .filter(|c| matches!(c, Control::Volume(_)))
            .count(),
        4
    );
    assert!(!sound
        .iter()
        .filter_map(|e| opts(&e))
        .any(|c| matches!(c, Control::Mute)));
    assert_eq!(sound[5].0, Entry::Section("Sounds"));
    assert_eq!(sound.last().unwrap().0, Entry::Notice);
    assert_eq!(active_page(NAV_SOUND, 0), PAGE_SOUND);
    assert!(max_scroll(PAGE_SOUND) > 0.);
    let (camera, _) = layout(2);
    assert_eq!(camera[1].1, 34.);
    assert_eq!(camera[1].0.height(), 56.);
}
#[test]
fn visible_rows_never_exceed_the_slot_pools() {
    for page in 0..=7 {
        let (entries, _) = layout(page);
        let mut scroll = 0.;
        while scroll <= max_scroll(page) {
            let shown: Vec<_> = entries
                .iter()
                .filter(|(e, top)| {
                    let y = view_top(page) + top - scroll;
                    y + e.height() > view_top(page) && y < VIEW_BOTTOM
                })
                .collect();
            let rows = shown
                .iter()
                .filter(|(e, _)| matches!(e, Entry::Opt(_) | Entry::Bind(_)))
                .count();
            let sections = shown
                .iter()
                .filter(|(e, _)| matches!(e, Entry::Section(_)))
                .count();
            let heads = shown
                .iter()
                .filter(|(e, _)| matches!(e, Entry::Head))
                .count();
            assert!(
                rows <= ROWS && sections <= SECTIONS && heads <= HEADS,
                "page {page} at {scroll}"
            );
            scroll += 7.;
        }
    }
}
#[test]
fn events_resolve_through_the_slot_shown_last_frame() {
    let mut ui = SettingsUi::default();
    let q = OPTIONS.iter().position(|d| d.key == "cast_q").unwrap();
    let hold = OPTIONS
        .iter()
        .position(|d| d.key == "champion_mode")
        .unwrap();
    ui.slots[0] = Some(Entry::Opt(hold));
    ui.slots[1] = Some(Entry::Opt(q));
    let keys = Keys::default();
    let timing = NativeTiming::new(false);
    let store = settings::Settings::new(None);
    let log = crate::test_support::logger("settings-ui-events");
    ui.handle(Event::Seg(0, 1), keys, &timing, &store, &log);
    assert_eq!(ui.draft.number("champion_mode"), 1.);
    let attack_cancel = OPTIONS
        .iter()
        .position(|d| d.key == "attack_cancel")
        .unwrap();
    ui.slots[0] = Some(Entry::Opt(attack_cancel));
    ui.handle(Event::Toggle(0), keys, &timing, &store, &log);
    assert_eq!(ui.draft.number("attack_cancel"), 0.);
    ui.handle(Event::Seg(0, 1), keys, &timing, &store, &log);
    assert_eq!(ui.draft.number("attack_cancel"), 0.);
    ui.handle(Event::Field(1), keys, &timing, &store, &log);
    assert_eq!(ui.drop, Some(q));
    ui.handle(Event::Popup(2), keys, &timing, &store, &log);
    assert_eq!(ui.draft.number("cast_q"), 2.);
    assert_eq!(ui.drop, None);
    // A click on an empty or non-matching slot changes nothing.
    ui.handle(Event::Key(1, 0), keys, &timing, &store, &log);
    assert!(ui.capture.is_none());
}
#[test]
fn advanced_navigation_clears_clipping_mask_and_switches_all_subpages() {
    let source = template();
    let mask = source.find("#mask_bottom:color").unwrap();
    let nav = source.find("#advanced_nav:empty").unwrap();
    assert!(
        nav > mask,
        "navigation subtree must follow the blocking masks"
    );
    let header = &source[nav..source[nav..].find("#sub0:").unwrap() + nav];
    assert!(header.contains("ignore_event: true; z: 2013;"));
    // Mask z=2012 and child buttons z=2014. Keep the container itself above
    // the mask too; visible drawing alone does not establish click access.
    assert!(source.contains("ignore_event: false; z: 2012;"));
    let timing = NativeTiming::new(false);
    let store = settings::Settings::new(None);
    let log = crate::test_support::logger("advanced-subpages");
    let mut ui = SettingsUi {
        page: NAV_ADVANCED,
        ..Default::default()
    };
    crate::acquisition::set_custom(&mut ui.draft, "ghost", Some(85.));
    for (subpage, schema) in [(1, 6), (2, 5), (0, 4), (1, 6)] {
        ui.scroll = 170.;
        ui.slots[0] = Some(Entry::Opt(0));
        ui.handle(
            Event::Advanced(subpage),
            Keys::default(),
            &timing,
            &store,
            &log,
        );
        assert_eq!(active_page(ui.page, ui.advanced), schema);
        assert_eq!(ui.scroll, 0.);
        assert!(ui.slots.iter().all(Option::is_none));
        assert_eq!(crate::acquisition::custom(&ui.draft, "ghost"), Some(85.));
        if schema == 6 {
            assert_eq!(layout(schema).0, vec![(Entry::Acquisition, 0.)]);
        } else {
            assert!(layout(schema)
                .0
                .iter()
                .any(|(e, _)| matches!(e, Entry::Opt(_))));
        }
    }
    ui.handle(Event::Page(3), Keys::default(), &timing, &store, &log);
    ui.handle(Event::Advanced(2), Keys::default(), &timing, &store, &log);
    assert_eq!(
        (ui.page, ui.advanced),
        (3, 1),
        "hidden subpage events cannot change other pages"
    );
}
#[test]
fn emote_draft_reset_cancel_and_apply_remain_transactional() {
    let timing = NativeTiming::new(false);
    let store = settings::Settings::new(None);
    let log = crate::test_support::logger("emote-settings-transaction");
    let mut ui = SettingsUi {
        open: true,
        page: NAV_EMOTES,
        draft: store.snapshot(),
        ..Default::default()
    };
    ui.draft.set("emote_height", 180.);
    ui.draft.set("emote_scale", 150.);
    ui.draft.set("emote_cooldown", 0.5);
    let library = crate::emote_library::Snapshot::default();
    crate::emote_library::assign(&mut ui.draft, 0, &library.entries[3].art.id, &library);
    assert_eq!(store.number("emote_height"), 108.);
    ui.close(&timing, &store, false, &log);
    assert_eq!(store.number("emote_scale"), 100.);
    assert!(store.snapshot().0.get("emote_slots").is_none());
    ui.open = true;
    ui.draft = store.snapshot();
    ui.draft.set("emote_scale", 200.);
    crate::emote_library::assign(&mut ui.draft, 1, &library.entries[4].art.id, &library);
    ui.handle(Event::Reset, Keys::default(), &timing, &store, &log);
    assert_eq!(ui.draft.number("emote_scale"), 100.);
    assert_eq!(ui.draft.number("emote_cooldown"), 1.5);
    assert!(ui.draft.0.get("emote_slots").is_none());
    ui.draft.set("emote_height", 120.);
    ui.draft.set("emote_scale", 150.);
    ui.draft.set("emote_zoom", 1.);
    ui.draft.set("emote_cooldown", 0.25);
    crate::emote_library::assign(&mut ui.draft, 2, &library.entries[0].art.id, &library);
    ui.close(&timing, &store, true, &log);
    assert_eq!(store.number("emote_height"), 120.);
    assert_eq!(store.number("emote_scale"), 150.);
    assert_eq!(store.number("emote_zoom"), 1.);
    assert_eq!(store.number("emote_cooldown"), 0.25);
    assert_eq!(
        library.assigned(&store.snapshot(), 2).art.id,
        library.entries[0].art.id
    );
}
#[test]
fn export_window() {
    if let Ok(dir) = std::env::var("LT_HUD_EXPORT_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("settings.ui"), template()).unwrap();
    }
    let t = template();
    assert!(t.contains("1360px"));
    assert!(!t.contains("\\n"), "escaped line breaks render literally");
    for i in 0..ROWS {
        assert!(t.contains(&format!("#row{i}:color")));
    }
}
#[test]
fn acquisition_draft_cancel_apply_and_invalid_input_follow_window_transaction() {
    let timing = NativeTiming::new(false);
    let store = settings::Settings::new(None);
    let log = crate::test_support::logger("acquisition-settings-transaction");
    let mut ui = SettingsUi {
        open: true,
        draft: store.snapshot(),
        ..Default::default()
    };
    crate::acquisition::set_custom(&mut ui.draft, "mod/hero", Some(145.));
    assert_eq!(
        crate::acquisition::custom(&store.snapshot(), "mod/hero"),
        None
    );
    ui.close(&timing, &store, false, &log);
    assert_eq!(
        crate::acquisition::custom(&store.snapshot(), "mod/hero"),
        None
    );
    ui.open = true;
    ui.acquisition.invalid = true;
    ui.close(&timing, &store, true, &log);
    assert!(ui.open);
    assert_eq!(
        crate::acquisition::custom(&store.snapshot(), "mod/hero"),
        None
    );
    ui.acquisition.invalid = false;
    ui.close(&timing, &store, true, &log);
    assert!(!ui.open);
    assert_eq!(
        crate::acquisition::custom(&store.snapshot(), "mod/hero"),
        Some(145.)
    );
}
#[test]
fn raw_edges_do_not_confuse_high_keys() {
    let mut raw = [false; 256];
    raw[0xc0] = true;
    let b = bits(&raw);
    assert!(bit(b, 0xc0));
    assert!(!bit(b, 1));
}
