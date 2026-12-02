//! Tests for `player_hud.rs`.
use super::*;
#[test]
fn larger_charge_rows_stay_centred_inside_the_slot_clear_of_the_countdown() {
    for total in 2..=CHARGE_MARKS {
        let left = charge_mark_x(total, 0);
        let right = charge_mark_x(total, total - 1) + CHARGE_MARK_W;
        assert!(left >= 2 && right <= SKILL_SIZE - 2);
        assert_eq!(left, SKILL_SIZE - right);
        for mark in 1..total {
            assert_eq!(
                charge_mark_x(total, mark) - charge_mark_x(total, mark - 1),
                CHARGE_MARK_W + CHARGE_MARK_GAP
            );
        }
    }
    let (y, _, h) = crate::hud_draw::CHARGE_MARK;
    assert!(y > 25. + 34.); // Cooldown label's bottom edge.
    assert!(y + h <= SKILL_SIZE as f32 - 2.);
    assert_eq!(CHARGE_MARK_W as f32, crate::hud_draw::CHARGE_MARK.1);
}
#[test]
fn ready_flash_fades_once_and_red_feedback_keeps_priority() {
    assert_eq!(ready_flash_strength(0.), 1.);
    assert_eq!(ready_flash_strength(0.1), 1.);
    assert!(ready_flash_strength(0.25) > 0. && ready_flash_strength(0.25) < 1.);
    assert_eq!(ready_flash_strength(0.41), 0.);
    assert_eq!(slot_glow_color(0, 0., 1.) & 255, 0); // Inside R's border.
    assert!(slot_glow_color(1, 0., 1.) & 255 > slot_glow_color(8, 0., 1.) & 255);
    for band in 0..DENIED_BANDS {
        assert_eq!(
            slot_glow_color(band, 0.5, 1.),
            slot_glow_color(band, 0.5, 0.)
        );
        assert_eq!(slot_glow_color(band, 0., ready_flash_strength(1.)) & 255, 0);
    }
    // The existing line/icon cue can finish before the new slot glow.
    assert!(ready_cue(0.25).is_none());
    assert!(ready_flash_strength(0.25) > 0.);
}
#[test]
fn slot_flash_tracks_zero_to_usable_and_does_not_replay_for_extra_charges() {
    let mut hud = HudUi::default();
    let now = Instant::now();
    assert!(!hud.track_readiness(0, true, true, 0, None, None, now));
    assert!(hud.ready_at[0].is_none()); // Already ready at first sight.
    assert!(!hud.track_readiness(0, true, false, 120, None, None, now)); // Zero usable charges.
    hud.track_readiness(0, true, false, 6, None, None, now);
    // Two seconds of cooldown chime too: no 4 s minimum any more.
    assert!(hud.track_readiness(0, true, true, 0, None, None, now));
    assert_eq!(hud.ready_at, [Some(now), None, None]);
    let later = now + Duration::from_millis(200);
    hud.track_readiness(0, true, true, 0, None, None, later); // Extra charge, still usable.
    assert_eq!(hud.ready_at[0], Some(now));
    hud.ready_at[0] = None; // Render finished the cue.
    hud.track_readiness(0, true, true, 0, None, None, later);
    assert!(hud.ready_at[0].is_none()); // No repeated ready glow.
    hud.track_readiness(1, true, false, 300, None, None, now);
    assert!(hud.track_readiness(1, true, true, 0, None, None, later));
    hud.track_readiness(2, true, false, 120, None, None, now);
    hud.track_readiness(2, false, true, 0, None, None, later); // Dead/unavailable.
    assert!(hud.ready_at[2].is_none());
}
#[test]
fn every_use_that_comes_back_asks_for_the_chime() {
    // Ghost W, 3 uses: spent to one, then each refill while usable.
    let mut hud = HudUi::default();
    let now = Instant::now();
    assert!(!hud.track_readiness(0, true, true, 0, Some(300), Some((3, 3)), now));
    assert!(!hud.track_readiness(0, true, true, 0, Some(300), Some((1, 3)), now));
    assert!(hud.track_readiness(0, true, true, 0, Some(300), Some((2, 3)), now));
    assert!(hud.track_readiness(0, true, true, 0, Some(300), Some((3, 3)), now));
    assert!(!hud.track_readiness(0, true, true, 0, Some(300), Some((3, 3)), now));
    // From zero: the ordinary ready chime, once (not twice).
    hud.track_readiness(0, true, false, 200, Some(300), Some((0, 3)), now);
    assert!(hud.track_readiness(0, true, true, 0, Some(300), Some((1, 3)), now));
    // A level-up that adds a use is not a refill; nor is anything while dead.
    assert!(!hud.track_readiness(0, true, true, 0, Some(300), Some((2, 4)), now));
    assert!(!hud.track_readiness(0, false, true, 0, Some(300), Some((3, 4)), now));
    assert!(!hud.track_readiness(0, true, true, 0, Some(300), Some((4, 4)), now));
}
#[test]
fn the_bar_and_chime_take_the_games_full_cycle_from_the_first_frame() {
    // Seen mid-cooldown for the first time (control taken during it):
    // with the game's cycle the bar's length is right at once.
    let mut hud = HudUi::default();
    assert_eq!(hud.full_length(0, Some(300)), 300);
    assert_eq!(hud.full_length(0, None), 0);
    let now = Instant::now();
    hud.track_readiness(0, true, false, 30, Some(300), None, now);
    assert!(hud.cooling[0]);
    // A 300-tick skill chimes when ready even though only 30 were seen.
    assert!(hud.track_readiness(0, true, true, 0, Some(300), None, now));
}
#[test]
fn unavailable_cue_fades_and_charge_marks_handle_empty_unknown_and_large_counts() {
    assert_eq!(denied_strength(0.), 1.);
    assert_eq!(denied_strength(0.08), 1.);
    assert!(denied_strength(0.19) > 0. && denied_strength(0.19) < 1.);
    assert_eq!(denied_strength(0.31), 0.);
    assert_eq!(
        charge_display(Some(0), Some(3)),
        ChargeDisplay::Marks {
            filled: 0,
            total: 3
        }
    );
    assert_eq!(
        charge_display(Some(2), Some(3)),
        ChargeDisplay::Marks {
            filled: 2,
            total: 3
        }
    );
    assert_eq!(
        charge_display(Some(99), Some(3)),
        ChargeDisplay::Marks {
            filled: 3,
            total: 3
        }
    );
    assert_eq!(
        charge_display(Some(7), Some(8)),
        ChargeDisplay::Count("7 / 8".into())
    );
    assert_eq!(
        charge_display(Some(2), None),
        ChargeDisplay::Count("2".into())
    );
    assert_eq!(charge_display(None, Some(3)), ChargeDisplay::Hidden);
    assert_eq!(charge_display(Some(1), Some(1)), ChargeDisplay::Hidden);
}
#[test]
fn hud_has_no_match_start_effect_nodes() {
    let source = template();
    for removed in ["b7_veil", "s4_left", "s4_right"] {
        assert!(!source.contains(removed));
    }
    // Drawn since 1.6.0-perf-dev3, not tree nodes.
    for drawn in [
        "#slot_glow",
        "#charge5",
        "#d1_line",
        "#strip",
        "#hp_tick",
        "#b6_veil",
    ] {
        assert!(!source.contains(drawn), "{drawn}");
    }
    // Kill feedback stays: the D1 hairline is drawn while it sweeps.
    let mut view = crate::hud_draw::HudView {
        shown: true,
        hairline: Some(300.),
        ..Default::default()
    };
    let mut list = crate::draw_list::DrawList::default();
    crate::hud_draw::build(&view, None, &mut list);
    // Under the top right panel's K/D/A, at most the panel's width.
    let (x, y, w, h) = crate::hud_draw::TOP_RIGHT;
    let line = crate::draw_list::Cmd::Rect {
        rect: (x, y + h - 3., w, 2.),
        z: 1004,
        rounding: 0.,
        color: 0xfdee00ff,
    };
    assert!(list.commands().contains(&line));
    view.hairline = None;
    crate::hud_draw::build(&view, None, &mut list);
    assert!(!list.commands().contains(&line));
}
#[test]
fn purchase_branch_shortfall_is_compact_and_updates_with_held_gold() {
    use crate::purchase_tracker::{Forecast, Purchase};
    let mut f = Forecast {
        target: "target".into(),
        next: None,
        affordable: Vec::new(),
        branching: true,
        completed: false,
        alternatives: vec![
            Purchase {
                key: "cheap".into(),
                price: 450,
            },
            Purchase {
                key: "dear".into(),
                price: 800,
            },
        ],
    };
    assert_eq!(purchase_requirement(&f, 254), "196+");
    assert_eq!(purchase_requirement(&f, 255), "195+");
    assert_eq!(purchase_requirement(&f, 450), "0+");
    f.affordable.push(f.alternatives[0].clone());
    assert_eq!(purchase_requirement(&f, 450), "0");
    f.affordable.clear();
    f.alternatives[1].price = 450;
    assert_eq!(purchase_requirement(&f, 254), "196");
    f.next = Some(f.alternatives[0].clone());
    assert_eq!(purchase_requirement(&f, 254), "−196");
    f.next = None;
    f.alternatives.clear();
    assert_eq!(purchase_requirement(&f, 254), "?");
}
#[test]
fn exported_build_observer_receives_engine_catalog_without_overriding_build() {
    use mod_api_stable::{ItemBuildCtxV1, StableMod, StrV1};
    let hud = std::sync::Arc::new(PlayerHud::default());
    let mut declaration = StableMod::new("catalog-test");
    declaration.add_item_build_hook(crate::purchase_tracker::BuildObserver(hud.clone()));
    let export = declaration.into_export_raw();
    let keys = [StrV1::from_str("blade"), StrV1::from_str("modded-final")];
    let mut out = [99usize; 2];
    // All fields are integers or raw pointers. Empty host slices remain null.
    let mut context: ItemBuildCtxV1 = unsafe { std::mem::zeroed() };
    context.size = std::mem::size_of::<ItemBuildCtxV1>();
    context.item_keys_ptr = keys.as_ptr();
    context.item_keys_len = keys.len();
    unsafe {
        assert_eq!((*export).item_build_hooks_len, 1);
        assert!(!(*export).item_build_hooks_ptr.is_null());
        let hook = *(*export).item_build_hooks_ptr;
        let vtable = &*hook.vtable;
        assert_eq!(
            vtable.decide_build.unwrap()(hook.userdata, &context, out.as_mut_ptr(), out.len()),
            0
        );
        assert_eq!(&*hud.3.lock().unwrap(), &["blade", "modded-final"]);
        assert_eq!(out, [99; 2]);
        vtable.destroy.unwrap()(hook.userdata);
        (*export).destroy.unwrap()(export);
    }
}
#[test]
fn state_plate_prefers_paused_then_dead_and_counts_from_ticks() {
    use Phase::*;
    // Paused wins over dead (and over everything else).
    assert_eq!(
        plate_state(Some(Paused), Some(false), 600),
        Some(Plate::Paused)
    );
    assert_eq!(
        plate_state(Some(Paused), Some(true), 0),
        Some(Plate::Paused)
    );
    // Whole seconds rounded up from ticks.
    assert_eq!(
        plate_state(Some(Running), Some(false), 601),
        Some(Plate::Dead(Some(11)))
    );
    assert_eq!(
        plate_state(Some(Running), Some(false), 60),
        Some(Plate::Dead(Some(1)))
    );
    // An unknown count is not invented: the skull alone.
    assert_eq!(
        plate_state(Some(Running), Some(false), 0),
        Some(Plate::Dead(None))
    );
    // Playing and alive, the AI playing (the spectating deck shows
    // instead, 1.7.9-dev5), or not in a match: no plate.
    for (phase, alive) in [
        (Some(Ai), Some(true)),
        (Some(Ai), Some(false)),
        (Some(Ai), None),
        (Some(Running), Some(true)),
        (Some(Running), None),
        (Some(Ready), Some(false)),
        (Some(Loading), None),
        (None, Some(false)),
    ] {
        assert_eq!(plate_state(phase, alive, 300), None);
    }
    assert!(!template().contains("death_banner"));
}
#[test]
fn prepared_hud_switches_identity_without_reusing_previous_stats_or_next_set_data() {
    let hud = PlayerHud::default();
    let mut first = sample();
    hud.observe_prepared(first.clone());
    first.player = 8;
    first.champion = "harpy".into();
    first.gold = 999;
    hud.observe_prepared(first.clone());
    hud.select_prepared(first.key, 8);
    let s = hud.snapshot(Some((first.key, 8))).unwrap();
    assert_eq!(s.champion, "harpy");
    assert_eq!(s.gold, 999);
    assert!(hud.snapshot(Some((first.key, 7))).is_none());
    hud.select_prepared((1, 2, 4), 8);
    assert!(hud.snapshot(Some(((1, 2, 4), 8))).is_none());
    hud.reset_session();
    hud.select_prepared(first.key, 8);
    assert!(hud.snapshot(Some((first.key, 8))).is_none());
}
fn sample() -> Snapshot {
    Snapshot {
        key: (1, 2, 3),
        player: 7,
        champion: "lancer".into(),
        level: 1,
        hp: Some((900, 1000)),
        alive: true,
        respawn: 0,
        gold: 100,
        kda: (0, 0, 0),
        cs: 0,
        cooldowns: [0, 61, 0],
        items: vec!["ironsword".into()],
        build: None,
    }
}
#[test]
fn session_reset_rejects_old_same_key_hud_and_restarts_tick_sampling() {
    let hud = PlayerHud::default();
    let log = crate::test_support::logger("hud-session-reset");
    let s = sample();
    assert!(hud.needs_sample(s.key, s.player, 6));
    hud.observe_tick(s.clone(), 6, &log);
    assert!(hud.snapshot(Some((s.key, s.player))).is_some());
    assert!(!hud.needs_sample(s.key, s.player, 6));
    hud.reset_session();
    assert!(hud.snapshot(Some((s.key, s.player))).is_none());
    assert!(hud.needs_sample(s.key, s.player, 6));
}
#[test]
fn snapshots_are_match_and_player_scoped_and_stay_frozen_when_samples_stop() {
    let hud = PlayerHud::default();
    hud.observe(sample());
    assert!(hud.snapshot(Some(((1, 2, 3), 7))).is_some());
    assert!(hud.snapshot(Some(((1, 2, 4), 7))).is_none());
    assert!(hud.snapshot(Some(((1, 2, 3), 6))).is_none());
    hud.0.lock().unwrap().as_mut().unwrap().1 = Instant::now() - Duration::from_secs(1);
    // Samples stopped (nexus explosion, pause): the last values stay.
    assert_eq!(hud.snapshot(Some(((1, 2, 3), 7))).unwrap().hp, sample().hp);
    assert!(hud.needs_sample((1, 2, 4), 7, 1));
    assert!(!hud.needs_sample((1, 2, 3), 7, 1));
}
#[test]
fn artwork_survives_telemetry_gaps_but_not_identity_changes_or_reset() {
    let hud = PlayerHud::default();
    let mut s = sample();
    s.champion = "jiangshi".into();
    hud.observe(s.clone());
    let identity = Some((s.key, s.player));
    let art = hud.artwork(identity).unwrap();
    hud.0.lock().unwrap().as_mut().unwrap().1 = Instant::now() - Duration::from_secs(1);
    assert_eq!(hud.artwork(identity), Some(art));
    assert!(hud.artwork(None).is_none());
    assert!(hud.artwork(Some(((1, 2, 4), 7))).is_none());
    assert!(hud.artwork(Some((s.key, 8))).is_none());

    let ui = HudUi::default();
    for i in 0..3 {
        assert!(ui
            .skill_icon(&hud.artwork(identity).unwrap().champion, i)
            .is_some());
    }
    s.items.push("registered_item".into());
    hud.observe(s.clone());
    assert_eq!(hud.artwork(identity).unwrap().items, s.items);
    assert!(hud.snapshot(identity).is_some());
    hud.reset_session();
    assert!(hud.artwork(identity).is_none());
}
#[test]
fn dead_entity_keeps_only_its_own_known_champion_identity() {
    let hud = PlayerHud::default();
    hud.observe(sample());
    let mut dead = sample();
    dead.champion.clear();
    dead.alive = false;
    dead.hp = None;
    dead.respawn = 180;
    hud.observe(dead.clone());
    let s = hud.snapshot(Some(((1, 2, 3), 7))).unwrap();
    assert_eq!(s.champion, "lancer");
    assert_eq!(s.hp, None);
    assert!(!s.alive);
    dead.key = (1, 2, 4);
    hud.observe(dead);
    assert!(hud
        .snapshot(Some(((1, 2, 4), 7)))
        .unwrap()
        .champion
        .is_empty());
}
#[test]
fn dead_hud_retains_identity_and_items_without_extrapolating_stale_timer() {
    let hud = PlayerHud::default();
    hud.observe(sample());
    let mut dead = sample();
    dead.alive = false;
    dead.hp = None;
    dead.champion.clear();
    dead.respawn = 600;
    dead.items.push("registered_item".into());
    hud.observe(dead);
    assert_eq!(hud.snapshot(Some(((1, 2, 3), 7))).unwrap().respawn, 600);
    hud.0.lock().unwrap().as_mut().unwrap().1 = Instant::now() - Duration::from_secs(1);
    // Samples stopped: the actual timer stays frozen; no guessed
    // wall-clock countdown.
    let retained = hud.snapshot(Some(((1, 2, 3), 7))).unwrap();
    assert_eq!(retained.champion, "lancer");
    assert_eq!(retained.items.len(), 2);
    assert_eq!(retained.respawn, 600);
    assert!(retained.hp.is_none());
    assert!(hud.fresh_snapshot(Some(((1, 2, 3), 7))).is_none());
    hud.observe(sample());
    assert!(hud.snapshot(Some(((1, 2, 3), 7))).unwrap().alive);
}
#[test]
fn shared_actor_sampling_deduplicates_ticks_and_native_item_tags_require_evidence() {
    let hud = PlayerHud::default();
    hud.observe(sample());
    assert!(hud.needs_sample((1, 2, 3), 7, 6));
    assert!(!hud.needs_sample((1, 2, 3), 7, 6));
    assert!(!hud.needs_sample((1, 2, 3), 7, 7));
    assert!(hud.needs_sample((1, 2, 3), 7, 12));
    let mut ui = HudUi {
        custom_icons: Some(hud_icons::EnabledAssets::default()),
        ..Default::default()
    };
    assert!(ui.item_icon("registered_item").is_none());
    ui.custom_icons
        .as_mut()
        .unwrap()
        .item_tags
        .insert("registered_item".into());
    assert_eq!(
        ui.item_icon("registered_item").unwrap().tag.as_deref(),
        Some("registered_item")
    );
    ui.live_items.insert(
        "registered_item".into(),
        serde_json::json!({"name":"Registered item","icon":"overridden_tag","tier":3}),
    );
    assert_eq!(
        ui.item_icon("registered_item").unwrap().tag.as_deref(),
        Some("overridden_tag")
    );
}
#[test]
fn native_icon_references_include_custom_source_and_item_alias() {
    assert_eq!(image("lancer", 0).unwrap().1, "lancer_0");
    assert!(image("harpooner", 2)
        .unwrap()
        .0
        .ends_with("harpooner_skill_icon"));
    assert_eq!(item("ironsword"), item("iron_blade"));
    assert!(image("unknown_champion", 0).is_none());
    assert!(item("unknown_item").is_none());
}
#[test]
fn png_and_sheet_skills_have_separate_permanent_nodes_and_item_updates_are_scoped() {
    let updates = |parent: &str, icon: Option<&Icon>, skill: bool| -> Vec<(String, String)> {
        icon_updates(icon, skill)
            .into_iter()
            .map(|(node, source)| (format!("{parent}.{node}"), source))
            .collect()
    };
    let sheet = Icon {
        source: "asset/base/skills".into(),
        tag: Some("lancer_0".into()),
    };
    let png = Icon {
        source: "asset/pack/icons/q".into(),
        tag: None,
    };
    let normal = updates("skill0", Some(&sheet), true);
    assert!(normal[0].1.contains("lancer_0"));
    assert_eq!(normal[1], ("skill0.png".into(), "visible: false;".into()));
    let custom = updates("skill0", Some(&png), true);
    assert_eq!(custom[0], ("skill0.icon".into(), "visible: false;".into()));
    assert_eq!(custom[1].0, "skill0.png");
    assert!(!custom[1].1.contains("rect_tag"));
    assert!(custom[1].1.contains("asset/pack/icons/q"));
    assert!(updates("skill0", None, true)
        .iter()
        .all(|(_, p)| p == "visible: false;"));
    let mut slots = HashMap::new();
    for i in 0..6 {
        let item = Icon {
            source: "asset/base/items".into(),
            tag: Some(format!("item{i}")),
        };
        slots.extend(updates(&format!("item{i}"), Some(&item), false));
    }
    let before = slots.clone();
    slots.extend(updates("item5", Some(&sheet), false));
    for i in 0..5 {
        assert_eq!(
            slots[&format!("item{i}.icon")],
            before[&format!("item{i}.icon")]
        );
    }
    assert!(slots["item5.icon"].contains("lancer_0"));
    let source = template();
    if let Ok(dir) = std::env::var("LT_HUD_EXPORT_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("player.ui"), &source).unwrap();
    }
    // Three skills + tooltip artwork.
    assert_eq!(source.matches("#png:image").count(), 4);
    // Six items, the purchase column's target, second tile and four
    // turret tiles (1.7.11-dev7), three skills and the tooltip.
    assert_eq!(source.matches("#icon:image").count(), 16);
}
#[test]
fn health_death_extremes_and_cooldowns_do_not_claim_false_readiness() {
    let mut s = sample();
    assert_eq!(hp_percent(&s), 90.);
    s.hp = Some((usize::MAX, 1));
    assert_eq!(hp_percent(&s), 100.);
    s.hp = Some((1, 0));
    assert_eq!(hp_percent(&s), 0.);
    s.alive = false;
    s.hp = Some((900, 1000));
    assert_eq!(hp_percent(&s), 0.);
    assert_eq!(cooldown(1), "0.1");
    assert_eq!(cooldown(6), "0.1");
    assert_eq!(cooldown(61), "1.1");
    // Tenths until the rounded-up value reaches three seconds.
    assert_eq!(cooldown(174), "2.9");
    assert_eq!(cooldown(175), "3");
    assert_eq!(cooldown(180), "3");
    assert_eq!(cooldown(181), "4");
    assert_eq!(cooldown(720), "12");
}
#[test]
fn cooldown_edge_never_steps_back_when_recovery_becomes_the_ready_cue() {
    // Ten-second cooldown, including its final sampled ticks and the
    // ready frame (whose observed cooldown peak has already been reset).
    let mut previous = 78.;
    for remaining in [600, 300, 60, 12, 6, 1, 0] {
        let y = cooldown_edge_y(78. * remaining as f32 / 600., remaining == 0);
        assert!(
            y <= previous,
            "edge moved down at {remaining} ticks: {previous} -> {y}"
        );
        assert!(y >= READY_EDGE_Y);
        previous = y;
    }
    assert_eq!(previous, READY_EDGE_Y);
    assert_eq!(cooldown_edge_y(39., false), 39.); // Mid-cycle position stays.
    assert_eq!(cooldown_edge_y(0., false), READY_EDGE_Y); // Short cycle, no ready cue.
    assert_eq!(cooldown_edge_y(0., true), READY_EDGE_Y);
    // At a low frame rate the last sample may still be above the stop;
    // becoming ready can only move toward the top, never back down.
    assert!(cooldown_edge_y(0., true) <= cooldown_edge_y(7.8, false));
}
#[test]
fn drain_edge_warms_over_the_last_tenth_and_the_ready_cue_holds_then_fades() {
    assert_eq!(edge_warmth(100, 100), 0.);
    assert_eq!(edge_warmth(10, 100), 0.);
    assert!((edge_warmth(5, 100) - 0.5).abs() < 1e-4);
    assert_eq!(edge_warmth(0, 100), 1.);
    assert_eq!(edge_warmth(3, 0), 0.);
    // One beat of full yellow with the icon still at its cooling level.
    assert_eq!(ready_cue(0.), Some((1., 0.)));
    assert_eq!(ready_cue(0.08), Some((1., 0.)));
    let (edge, lift) = ready_cue(0.133).unwrap();
    assert!(edge > 0. && edge < 1. && (edge + lift - 1.).abs() < 1e-5);
    assert_eq!(ready_cue(0.183), None);
    assert_eq!(grey(1.), "ffffffff");
    assert_eq!(grey(COOLING_ICON * 0.85), "a3a3a3ff");
}
#[test]
fn hud_tooltips_follow_the_setting_and_never_show_with_a_button_held() {
    // On hover (default), hold key and hover, off.
    assert!(tooltip_allowed(0., false, false));
    assert!(!tooltip_allowed(1., false, false));
    assert!(tooltip_allowed(1., true, false));
    assert!(!tooltip_allowed(2., true, false));
    // A click or drag passing over the HUD.
    assert!(!tooltip_allowed(0., false, true));
    assert!(!tooltip_allowed(1., true, true));
}
#[test]
fn unlock_levels_override_effect_presence_and_update_on_level_up() {
    let mut s = sample();
    s.cooldowns = [0; 3];
    let mut skills = HudSkills {
        available: [Some(true); 3],
        ..HudSkills::default()
    };
    for (level, expected) in [
        (0, [true, true, true]),
        (1, [false, true, true]),
        (2, [false, true, true]),
        (3, [false, false, true]),
        (4, [false, false, true]),
        (5, [false, false, false]),
    ] {
        s.level = level;
        assert_eq!(
            std::array::from_fn::<_, 3, _>(|i| skill_unavailable(&s, skills, i)),
            expected
        );
    }
    s.level = 5;
    skills.available[1] = Some(false);
    assert!(skill_unavailable(&s, skills, 1)); // Learned does not imply native effect availability.
                                               // Death keeps the cooldowns showing, like League (the author, 2026-10-20).
    s.alive = false;
    assert_eq!(
        std::array::from_fn::<_, 3, _>(|i| skill_unavailable(&s, skills, i)),
        [false, true, false]
    );
}
