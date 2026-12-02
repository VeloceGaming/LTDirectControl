//! Identity tests: the HUD strip and state plate, the button row and its
//! clicks, and steady HUD frames.
use super::*;
/// The player HUD strip, the A2 recall bar written from client.rs, the
/// state plate, the strip's blocked rectangles and the hovered skill.
#[test]
fn hud_strip_and_state_plate_writes_match_1_5_3() {
    // With the shop empty: the purchase column shows its plain tile (the
    // column's situations are the "column" preview scene).
    let _shop = shop_scene();
    crate::shop::SHOP.reset_session();
    fake_ui::reset();
    test_clock::stop();
    let mut rig = HudRig::new();
    let mut out = Vec::new();
    for (i, f) in hud_frames().iter().enumerate() {
        out.push(format!("## frame {i}"));
        out.extend(rig.frame(f));
        test_clock::advance(Duration::from_millis(f.step_ms));
    }
    // A failing host: nothing sticks, everything is retried next frame.
    fake_ui::with(|u| u.refuse_writes = true);
    let f = hud_frames()[200].clone();
    for i in 0..3 {
        out.push(format!("## refused {i}"));
        out.extend(rig.frame(&f));
        test_clock::advance(FRAME);
    }
    fake_ui::with(|u| u.refuse_writes = false);
    for i in 0..3 {
        out.push(format!("## accepted {i}"));
        out.extend(rig.frame(&f));
        test_clock::advance(FRAME);
    }
    test_clock::release();
    crate::ui_theme::TEST_BACKGROUND.with(|b| b.set(None));
    crate::lang::set_for_test(None);
    check_record("hud", &out);
    check_draw_record("hud", "hud", &rig.draws[0]);
    check_draw_record("hud", "plate", &rig.draws[1]);
}

pub(super) fn lanes() -> Vec<crate::own_selection::PlayerIdentity> {
    ["hammerer", "ghost", "wind_mage"]
        .iter()
        .enumerate()
        .map(|(lane, champion)| crate::own_selection::PlayerIdentity {
            player: 5 + lane,
            athlete: 40 + lane,
            lane,
            side: 0,
            champion: (*champion).into(),
        })
        .collect()
}
pub(super) fn rects(bounds: &[crate::camera::Rect]) -> String {
    bounds
        .iter()
        .map(|r| format!("{:.1},{:.1},{:.1},{:.1}", r.x, r.y, r.w, r.h))
        .collect::<Vec<_>>()
        .join(" ")
}
/// A scripted scene of the button row for the Workshop's GIF (1.7.9): every
/// key clicked once, with its motion (the flash and sparks, Resume, the
/// camera's lock, the vision brackets flying in, the swap column). Export
/// only (`cargo test -- --ignored`, `tools/hud_preview.cjs`); the phase and
/// the camera's lock are set as the game would after each click.
#[test]
#[ignore]
fn button_row_workshop_scene() {
    use crate::session_row::{rect, Control, RowView, SwapTile};
    use crate::session_ui::{SessionUi, PATH};
    fake_ui::reset();
    test_clock::stop();
    let timing = std::sync::Arc::new(crate::native_timing::NativeTiming::new(true));
    let camera = std::sync::Arc::new(crate::camera::CameraControl::default());
    let settings = crate::settings::Settings::new(None);
    let log = crate::test_support::logger("ui-identity-row-workshop");
    let players = lanes();
    let mut ui = SessionUi::default();
    let row = RowView {
        shown: true,
        at: (8., 1080. - 10. - crate::session_row::H),
        ..Default::default()
    };
    let centre = |row: &RowView, c: Control| {
        let (x, y, w, h) = rect(row, c).unwrap();
        (x + w / 2., y + h / 2.)
    };
    let mut open = row.clone();
    open.swap = players
        .iter()
        .map(|p| SwapTile {
            lane: p.lane,
            chosen: false,
        })
        .collect();
    let lane2 = centre(&open, Control::Lane(2));
    let at = |c: Control| centre(&row, c);
    /// What happens after a step, as the game would do it.
    #[derive(Clone, Copy, PartialEq)]
    enum Then {
        Nothing,
        Pause,
        Run,
        Lock(bool),
    }
    // (cursor, pressed, frames, then)
    let away = (700., 500.);
    let click = |p: (f32, f32), then: Then| -> Vec<((f32, f32), bool, usize, Then)> {
        vec![
            (p, false, 24, Then::Nothing),
            (p, true, 4, Then::Nothing),
            (p, false, 2, then),
        ]
    };
    let mut script = vec![(away, false, 30, Then::Nothing)];
    script.extend(click(at(Control::Pause), Then::Pause));
    script.push((at(Control::Pause), false, 30, Then::Nothing));
    script.extend(click(at(Control::Pause), Then::Run));
    script.extend(click(at(Control::Camera), Then::Lock(true)));
    script.push((at(Control::Camera), false, 24, Then::Nothing));
    script.extend(click(at(Control::Vision(1)), Then::Nothing));
    script.push((at(Control::Vision(1)), false, 20, Then::Nothing));
    script.extend(click(at(Control::Vision(2)), Then::Nothing));
    script.push((at(Control::Vision(2)), false, 20, Then::Nothing));
    script.extend(click(at(Control::Vision(0)), Then::Nothing));
    script.push((at(Control::Vision(0)), false, 20, Then::Nothing));
    script.extend(click(at(Control::Swap), Then::Nothing));
    script.push((lane2, false, 30, Then::Nothing));
    script.push((lane2, true, 4, Then::Nothing));
    script.push((lane2, false, 2, Then::Nothing));
    // A press on the battlefield folds the column away.
    script.push((away, false, 6, Then::Nothing));
    script.push((away, true, 2, Then::Nothing));
    script.push((away, false, 10, Then::Nothing));
    script.extend(click(at(Control::Camera), Then::Lock(false)));
    script.push((away, false, 30, Then::Nothing));
    let mut phase = Phase::Running;
    let (mut out, mut draws) = (Vec::new(), Vec::new());
    let mut i = 0;
    for (cursor, pressed, frames, then) in script {
        for _ in 0..frames {
            timing.set_test_phase(Some(phase));
            let mut bounds = Vec::new();
            fake_ui::frame(|ctx| {
                crate::ui_theme::refresh(ctx, PATH);
                ui.apply(
                    ctx,
                    &timing,
                    &players,
                    Some(6),
                    &camera,
                    &settings,
                    Some(cursor),
                    pressed,
                    &log,
                    &mut bounds,
                )
            });
            out.push(format!("## frame {i}"));
            out.extend(fake_ui::take_log());
            draws.push(format!("## {i}"));
            draws.extend(drawn(&[&ui.list]));
            test_clock::advance(FRAME);
            i += 1;
        }
        match then {
            Then::Pause => phase = Phase::Paused,
            Then::Run => phase = Phase::Running,
            Then::Lock(on) => camera.set_locked(on),
            Then::Nothing => {}
        }
    }
    export_only("row_workshop", &out, &draws);
}
/// A click on the button row goes through the whole frame (`apply`) and
/// reaches its handler: dev9's row ignored every click because the frame
/// marked the row hidden before testing them (1.7.9-dev10).
#[test]
fn a_click_on_the_button_row_reaches_its_handler() {
    use crate::session_row::{rect, Control, RowView};
    use crate::session_ui::{SessionUi, PATH};
    fake_ui::reset();
    test_clock::stop();
    let timing = std::sync::Arc::new(crate::native_timing::NativeTiming::new(true));
    let camera = std::sync::Arc::new(crate::camera::CameraControl::default());
    let settings = crate::settings::Settings::new(None);
    let log = crate::test_support::logger("ui-identity-row-click");
    let players = lanes();
    let mut ui = SessionUi::default();
    let row = RowView {
        shown: true,
        at: (8., 1080. - 10. - crate::session_row::H),
        ..Default::default()
    };
    let (x, y, w, h) = rect(&row, Control::Settings).unwrap();
    let at = Some((x + w / 2., y + h / 2.));
    // Long enough for the row to rise into place, then a press and release.
    for (pressed, frames) in [(false, 30), (true, 2), (false, 2)] {
        for _ in 0..frames {
            timing.set_test_phase(Some(Phase::Running));
            let mut bounds = Vec::new();
            fake_ui::frame(|ctx| {
                crate::ui_theme::refresh(ctx, PATH);
                ui.apply(
                    ctx,
                    &timing,
                    &players,
                    Some(6),
                    &camera,
                    &settings,
                    at,
                    pressed,
                    &log,
                    &mut bounds,
                )
            });
            test_clock::advance(FRAME);
        }
    }
    assert!(
        ui.take_settings(),
        "the Settings key's click did not arrive"
    );
}

/// Steady play (nothing changes on screen): how many of the HUD's typed
/// writes still format their text. 1.5.3 formatted every one of them.
#[test]
fn steady_hud_frames_format_almost_nothing() {
    fake_ui::reset();
    test_clock::stop();
    let mut rig = HudRig::new();
    let frames = hud_frames();
    // Control start, then the athlete standing still: let tweens settle.
    for f in frames.iter().take(15) {
        rig.frame(f);
        test_clock::advance(FRAME);
    }
    let steady = frames[14].clone();
    for _ in 0..120 {
        rig.frame(&steady);
        test_clock::advance(FRAME);
    }
    crate::ui_writes::COUNTS.with(|c| c.set((0, 0)));
    for _ in 0..60 {
        let lines = rig.frame(&steady);
        // Nothing is sent to the game on a steady frame.
        assert_eq!(lines.len(), 1, "{lines:?}");
        test_clock::advance(FRAME);
    }
    let (calls, formatted) = crate::ui_writes::COUNTS.with(|c| c.get());
    test_clock::release();
    println!("steady HUD frames: {calls} typed writes, {formatted} formatted (60 frames)");
    // 1.6.0-perf-dev3: about 24 typed writes a frame remain (the tree nodes
    // that stay); the drawn elements are values in `HudView`, not writes.
    assert!(calls > 60 * 20, "{calls}");
    assert!(formatted * 100 <= calls, "{formatted} of {calls} formatted");
}
