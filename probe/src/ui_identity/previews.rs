//! Offline previews of the settings, shop and column windows for the HUD
//! preview tool (not compared with saved records).
use super::*;
/// Writes a preview-only scene's export (no saved record to compare with):
/// scenes that set shared state other tests also use, so they run only for
/// the HUD preview (`cargo test -- --ignored`, tools/hud_preview.cjs).
pub(super) fn export_only(window: &str, out: &[String], draws: &[String]) {
    let Some(dir) = std::env::var_os("LT_UI_EXPORT_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir).join(window);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("record.txt"),
        out.join(
            "
",
        ) + "
",
    )
    .unwrap();
    for (hash, source) in fake_ui::with(|u| u.sources.clone()) {
        std::fs::write(dir.join(format!("{hash}.ui")), source).unwrap();
    }
    let draws = compact(draws);
    std::fs::write(
        dir.join(format!("draw_{window}.txt")),
        draws.join(
            "
",
        ) + "
",
    )
    .unwrap();
}
/// The settings window on each page (preview only, 1.7.8): 8 frames each
/// of Combat, Keybinds, Camera, Interface, Emotes, and Advanced's General,
/// Acquisition, Debug and Cheats.
#[test]
#[ignore = "HUD preview scene: tools/hud_preview.cjs"]
fn preview_settings() {
    use crate::settings_ui::SettingsUi;
    fake_ui::reset();
    test_clock::stop();
    // A session this thread's client owns, opened while paused (opening
    // pauses a running match).
    let timing = crate::native_timing::NativeTiming::running_test_worker((1, 2, 3));
    timing.set_test_phase(Some(Phase::Paused));
    let store = crate::settings::Settings::new(None);
    let log = crate::test_support::logger("preview-settings");
    let mut ui = SettingsUi::default();
    ui.open(&timing, &store, Default::default(), &log);
    let pages = [
        (0, 0),
        (1, 0),
        (2, 0),
        (3, 0),
        (4, 0),
        (5, 0),
        (6, 0),
        (6, 1),
        (6, 2),
        (6, 3),
    ];
    let mut out = Vec::new();
    let mut draws = Vec::new();
    let mut i = 0;
    for page in pages {
        ui.preview_page(page, &timing, &store, &log);
        for _ in 0..8 {
            fake_ui::frame(|ctx| ui.apply(ctx, &timing, &store, Default::default(), &log));
            out.push(format!("## frame {i}"));
            out.extend(fake_ui::take_log());
            draws.push(format!("## {i}"));
            draws.extend(drawn(&[]));
            test_clock::advance(FRAME);
            i += 1;
        }
    }
    test_clock::release();
    // The window stays open: let the next scene start without it.
    crate::ui_state::SETTINGS_OPEN.store(false, std::sync::atomic::Ordering::Relaxed);
    export_only("settings", &out, &draws);
}
/// The shop window (preview only, 1.7.8): opened with the vanilla
/// catalogue, 1,250 gold, two items owned and a six-item plan.
#[test]
#[ignore = "HUD preview scene: tools/hud_preview.cjs"]
fn preview_shop() {
    use crate::shop::{Live, Mode};
    let _shop = shop_scene();
    // No settings window over the shop (another scene may have left one).
    crate::ui_state::SETTINGS_OPEN.store(false, std::sync::atomic::Ordering::Relaxed);
    fake_ui::reset();
    test_clock::stop();
    let timing = crate::native_timing::NativeTiming::running_test_worker((1, 2, 3));
    timing.set_test_phase(Some(Phase::Running));
    let Some(mut meta) = crate::test_support::vanilla_items() else {
        return;
    };
    // One level-4 item reachable from two level-3 items, so the recipe
    // shows Upgrade paths (vanilla items have one path each).
    let tier = |m: &crate::native_items::Catalogue, t: u64| {
        let mut k: Vec<String> = m
            .iter()
            .filter(|(_, v)| v.get("tier").and_then(|t| t.as_u64()) == Some(t))
            .map(|(k, _)| k.clone())
            .collect();
        k.sort();
        k
    };
    let (threes, fours) = (tier(&meta, 2), tier(&meta, 3));
    let branch = fours[0].clone();
    let other = threes
        .iter()
        .find(|k| {
            !meta[k.as_str()]["next_tier"]
                .as_array()
                .is_some_and(|n| n.iter().any(|v| v == branch.as_str()))
        })
        .unwrap()
        .clone();
    meta.get_mut(&other).unwrap()["next_tier"]
        .as_array_mut()
        .unwrap()
        .push(branch.clone().into());
    let mut keys: Vec<_> = meta
        .iter()
        .filter(|(_, value)| value.is_object())
        .map(|(key, _)| key.clone())
        .collect();
    keys.sort();
    let cat = std::sync::Arc::new(crate::shop::catalogue(&keys, &meta).unwrap());
    let top: Vec<usize> = (0..cat.len())
        .filter(|&i| cat[i].next.is_empty())
        .take(6)
        .collect();
    let owned: Vec<usize> = (0..cat.len())
        .filter(|&i| cat[i].tier == 0)
        .take(2)
        .collect();
    crate::shop::SHOP.publish(
        Mode::Manual(1),
        Some(cat),
        Some(Live {
            owned,
            build: top,
            gold: 1250,
            capacity: 6,
        }),
        |_| {},
    );
    let log = crate::test_support::logger("preview-shop");
    let hud = HudUi::default();
    let mut ui = crate::shop_ui::ShopUi::default();
    let mut out = Vec::new();
    let mut draws = Vec::new();
    let branched = keys.iter().position(|k| *k == branch);
    // 0-29 All items; 30-44 the branched item's Upgrade paths; 45-59
    // Recommended; 60-74 My builds; then the pointer, on All items, over
    // a filter (75-84), Pause while open (85-94), an item (95-104) and
    // the band's Save (105-114): their tooltips.
    let (wx, wy) = (440., 100.);
    for i in 0..115usize {
        // Opened after the first frame, which takes the match in.
        if i == 1 {
            ui.toggle();
        }
        match i {
            30 => ui.preview_show(1, branched),
            45 => ui.preview_show(0, None),
            60 => ui.preview_show(2, None),
            75 => ui.preview_show(1, None),
            _ => {}
        }
        let pointer = match i {
            75..85 => Some((wx + 26., wy + 254.)),
            85..95 => Some((wx + 471., wy + 26.)),
            95..105 => Some((wx + 96., wy + 176.)),
            105.. => Some((wx + 1009., wy + 742.)),
            _ => None,
        };
        let keys = crate::platform_input::Keys {
            focused: pointer.is_some(),
            cursor: pointer,
            ..Default::default()
        };
        fake_ui::frame(|ctx| ui.apply(ctx, keys, true, &timing, &hud, &log));
        out.push(format!("## frame {i}"));
        out.extend(fake_ui::take_log());
        draws.push(format!("## {i}"));
        draws.extend(drawn(&[]));
        test_clock::advance(FRAME);
    }
    test_clock::release();
    crate::shop::SHOP.reset_session();
    export_only("shop", &out, &draws);
}
/// The scenes that publish to the one global shop (`shop::SHOP`) run one at
/// a time, and the HUD test runs with it empty.
pub(super) static SHOP_SCENE: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub(super) fn shop_scene() -> std::sync::MutexGuard<'static, ()> {
    SHOP_SCENE.lock().unwrap_or_else(|e| e.into_inner())
}
/// The purchase column (preview only, 1.7.11-dev7): the vanilla catalogue,
/// automatic shopping (the game's build list), 15 frames per situation:
/// saving (0-14), ready (15-29), the last step (30-44), recalling with the
/// turret (45-59), blocked (60-74), a one-step order (75-89), dead
/// with the turret (90-104). From ready to recalling the cursor is on the shop button: the side panel is out.
#[test]
#[ignore = "HUD preview scene: tools/hud_preview.cjs"]
fn preview_column() {
    use crate::shop::{Live, Mode};
    let _shop = shop_scene();
    fake_ui::reset();
    test_clock::stop();
    let Some(meta) = crate::test_support::vanilla_items() else {
        return;
    };
    let mut keys: Vec<_> = meta
        .iter()
        .filter(|(_, value)| value.is_object())
        .map(|(key, _)| key.clone())
        .collect();
    keys.sort();
    let cat = std::sync::Arc::new(crate::shop::catalogue(&keys, &meta).unwrap());
    let usable = |i: usize| cat[i].enabled;
    // A five-step chain: a top item and, walking down, one part each.
    let top = (0..cat.len())
        .find(|&i| usable(i) && cat[i].tier == 4)
        .unwrap();
    let mut chain = vec![top];
    while cat[chain[0]].tier > 0 {
        let part = (0..cat.len())
            .find(|&p| usable(p) && cat[p].next.contains(&chain[0]))
            .unwrap();
        chain.insert(0, part);
    }
    let later: Vec<usize> = (0..cat.len())
        .filter(|&i| usable(i) && cat[i].tier == 3 && !chain.contains(&i))
        .take(4)
        .collect();
    // Every item any route to the top passes through: blocked needs six
    // owned items none of which leads there (from the other chains).
    let mut parts = vec![top];
    let mut n = 0;
    while n < parts.len() {
        let item = parts[n];
        for p in (0..cat.len()).filter(|&p| cat[p].next.contains(&item)) {
            if !parts.contains(&p) {
                parts.push(p);
            }
        }
        n += 1;
    }
    let finished: Vec<usize> = (0..cat.len())
        .filter(|&i| usable(i) && !parts.contains(&i))
        .take(6)
        .collect();
    assert_eq!(finished.len(), 6);
    let price = |n: usize| cat[chain[n]].price;
    let mut build = vec![top];
    build.extend(&later);
    // (owned, gold, build, recalling; the last one dead), the cursor on the shop button for
    // scenes 1 to 3.
    let scenes: [(Vec<usize>, usize, Vec<usize>, bool); 7] = [
        (vec![chain[0]], price(1) * 2 / 5, build.clone(), false),
        (
            vec![chain[0]],
            price(1) + price(2) + price(3) * 3 / 10,
            build.clone(),
            false,
        ),
        (vec![chain[3]], price(4) * 3 / 4, build.clone(), false),
        (
            vec![chain[0]],
            price(1) + price(2) + price(3) * 3 / 10,
            build.clone(),
            true,
        ),
        (finished.clone(), 850, build.clone(), false),
        (
            Vec::new(),
            cat[chain[0]].price * 11 / 20,
            vec![chain[0]],
            false,
        ),
        (vec![chain[0]], price(1) * 2 / 5, build.clone(), false),
    ];
    let mut rig = HudRig::new();
    rig.hud.set_items_for_test((1, 2, 3), meta.clone());
    let mut out = Vec::new();
    let mut i = 0;
    let shop_button = (1159., HUD_TOP + 50.);
    for (k, (owned, gold, build, recalling)) in scenes.into_iter().enumerate() {
        crate::shop::SHOP.reset_session();
        crate::shop::SHOP.publish(
            Mode::Native("preview"),
            Some(cat.clone()),
            Some(Live {
                owned: owned.clone(),
                build: build.clone(),
                gold,
                capacity: 6,
            }),
            |_| {},
        );
        let snapshot = Snapshot {
            gold,
            items: owned.iter().map(|o| cat[*o].key.clone()).collect(),
            build: Some(build.iter().map(|b| cat[*b].key.clone()).collect()),
            alive: k != 6,
            respawn: if k == 6 { 600 } else { athlete().respawn },
            ..athlete()
        };
        for _ in 0..15 {
            let f = HudFrame {
                active: true,
                playing: true,
                phase: Some(Phase::Running),
                snapshot: Some(snapshot.clone()),
                artwork: None,
                skills: skills([0, 0, 0], 120),
                chip: None,
                cursor: (1..=3).contains(&k).then_some(shop_button),
                pressed: false,
                recalling,
                cheat: false,
                background: None,
                language: None,
                step_ms: 17,
            };
            out.push(format!("## frame {i}"));
            out.extend(rig.frame(&f));
            test_clock::advance(Duration::from_millis(f.step_ms));
            i += 1;
        }
    }
    test_clock::release();
    crate::shop::SHOP.reset_session();
    export_only("column", &out, &rig.draws[0]);
}
