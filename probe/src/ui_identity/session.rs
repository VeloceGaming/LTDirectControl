//! Identity tests: the session strip and the game header.
use super::*;
/// The session strip (and the pre-match chooser): Loading, Ready, playing
/// with the cursor over its buttons and a press, the swap column, pause,
/// AI control, and leaving the battlefield.
#[test]
fn session_strip_writes_match_1_5_3() {
    use crate::session_ui::{SessionUi, PATH};
    fake_ui::reset();
    test_clock::stop();
    let timing = std::sync::Arc::new(crate::native_timing::NativeTiming::new(true));
    let camera = std::sync::Arc::new(crate::camera::CameraControl::default());
    let settings = crate::settings::Settings::new(None);
    let log = crate::test_support::logger("ui-identity-session");
    let players = lanes();
    let mut ui = SessionUi::default();
    let mut out = Vec::new();
    let mut draws = Vec::new();
    // (phase, cursor, pressed, frames)
    type Step = (Option<Phase>, Option<(f32, f32)>, bool, usize);
    // Places on today's layout (1.7.8): the chooser at the bottom centre,
    // the row at the bottom left (root x 8, buttons from x 12, row y 1026).
    // The character select (1.7.9-dev6) at the bottom centre.
    let select = crate::session_deck::DeckView {
        mode: crate::session_deck::Mode::Select,
        at: (960., 1080.),
        start: crate::session_deck::Key {
            cap: "F11".into(),
            ..Default::default()
        },
        watch: crate::session_deck::Key {
            cap: "F12".into(),
            ..Default::default()
        },
        faces: players.len(),
        ..Default::default()
    };
    let centre = |(x, y, w, h): (f32, f32, f32, f32)| (x + w / 2., y + h / 2.);
    let face0 = centre(crate::session_deck::face_rect(&select, 0));
    let start_key = centre(crate::session_deck::start_rect(&select));
    let watch_key = centre(crate::session_deck::watch_rect(&select));
    // The button row (1.7.9-dev9) where session_ui puts it at 1920 x 1080.
    use crate::session_row::{rect, Control, RowView, SwapTile};
    let row = RowView {
        shown: true,
        at: (8., 1080. - 10. - crate::session_row::H),
        swap: (0..5)
            .map(|lane| SwapTile {
                lane,
                chosen: false,
            })
            .collect(),
        ..Default::default()
    };
    let at = |c: Control| centre(rect(&row, c).unwrap());
    let button = |k: f32| {
        at([
            Control::Pause,
            Control::Ai,
            Control::Camera,
            Control::Settings,
        ][k as usize])
    };
    let vision = |i: f32| at(Control::Vision(i as usize));
    let lane2 = at(Control::Lane(2));
    let script: Vec<Step> = vec![
        (None, None, false, 3),
        (Some(Phase::Loading), None, false, 5),
        (Some(Phase::Ready), None, false, 5),
        (Some(Phase::Ready), Some(face0), false, 3),
        (Some(Phase::Ready), Some(start_key), false, 3),
        (Some(Phase::Ready), Some(watch_key), false, 4),
        (Some(Phase::Running), None, false, 10),
        (Some(Phase::Running), Some(button(0.)), false, 15),
        (Some(Phase::Running), Some(button(0.)), true, 3),
        (Some(Phase::Running), Some(button(2.)), false, 10),
        (Some(Phase::Running), Some(vision(0.)), false, 10),
        (Some(Phase::Running), Some(vision(2.)), false, 10),
        (Some(Phase::Running), Some(button(3.)), false, 10),
        (Some(Phase::Running), Some(lane2), false, 20),
        (Some(Phase::Running), Some((900., 500.)), true, 2),
        (Some(Phase::Running), Some((900., 500.)), false, 15),
        (Some(Phase::Paused), Some(button(0.)), false, 10),
        (Some(Phase::Ai), None, false, 10),
        (Some(Phase::Ai), Some(button(1.)), false, 10),
        (Some(Phase::Running), None, false, 5),
        (Some(Phase::Released), None, false, 3),
        (None, None, false, 3),
    ];
    let mut i = 0;
    for (phase, cursor, pressed, frames) in script {
        for _ in 0..frames {
            timing.set_test_phase(phase);
            // The swap button's click (the game's event cannot be faked
            // here) opens the column at a fixed frame.
            if i == 105 {
                ui.open_swap_for_test();
            }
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
                    cursor,
                    pressed,
                    &log,
                    &mut bounds,
                )
            });
            out.push(format!("## frame {i}"));
            out.extend(fake_ui::take_log());
            draws.push(format!("## {i}"));
            draws.extend(drawn(&[&ui.list]));
            let clicks = crate::ui_sound::CLICK_CALLS.with(|n| n.replace(0));
            out.push(format!("# bounds=[{}] clicks={clicks}", rects(&bounds)));
            test_clock::advance(FRAME);
            i += 1;
        }
    }
    test_clock::release();
    check_record("session", &out);
    check_draw_record("session", "session", &draws);
}

pub(super) fn team_player(side: usize, lane: usize, t: usize) -> crate::team_status::Player {
    crate::team_status::Player {
        id: side * 5 + lane,
        side,
        lane,
        champion: ["hammerer", "ghost", "wind_mage", "dokkaebi", "werewolf"][lane].into(),
        alive: Some(!(side == 1 && lane == 2 && t < 10)),
        respawn: 300usize.saturating_sub(t * 6),
        level: 1 + t / 10,
        gold: 500 + t * 7,
        kda: (lane, side, t / 5),
        cs: t,
        items: if t > 5 {
            vec!["iron_blade".into(), "dagger".into()]
        } else {
            vec!["iron_blade".into()]
        },
        build: Some(vec![
            "ironsword".into(),
            "dagger".into(),
            "steel_armor".into(),
            "iron_blade".into(),
        ]),
    }
}
/// The game's top bar as the mod reads it (1.7.8, for the score panel and
/// the Tab panel's team names): the header with its team names, scores and
/// clock, `t` seconds in.
pub(super) fn game_header(ctx: &mut mod_api_stable::StableClient<'_>, t: usize) {
    if !ctx.ui_exists("ingame.header") {
        ctx.ui_spawn_source(
            "ingame",
            "header:color { width: 1920px; height: 50px; color: #161721ff; }",
        );
    }
    let texts = [
        ("blue_info.team_name", "NS RedForce #3".to_owned()),
        ("red_info.team_name", "Griffin #1".to_owned()),
        ("blue_stat.kill", (t / 20).to_string()),
        ("red_stat.kill", (t / 30).to_string()),
        (
            "blue_stat.gold.value",
            format!("{:.1}K", 1.6 + t as f32 * 0.05),
        ),
        (
            "red_stat.gold.value",
            format!("{:.1}K", 1.7 + t as f32 * 0.04),
        ),
        ("blue_stat.tower.value", (t / 40).to_string()),
        ("red_stat.tower.value", "0".to_owned()),
        ("blue_stat.morgard.value", "0".to_owned()),
        ("red_stat.morgard.value", (t / 50).to_string()),
        ("blue_stat.serpen.value", "0".to_owned()),
        ("red_stat.serpen.value", "0".to_owned()),
        ("game_time.value", format!("{:02}:{:02}", t / 60, t % 60)),
    ];
    for (path, text) in texts {
        let path = format!("ingame.header.{path}");
        if ctx.ui_text(&path).as_deref() != Some(text.as_str()) {
            ctx.ui_set_text(&path, &text);
        }
    }
}
