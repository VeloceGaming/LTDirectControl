//! Identity tests: the score, team and stats panels and the screen effect.
use super::*;
/// The top score panel (1.7.8): hidden, sliding in, scores changing,
/// sliding out.
#[test]
fn score_panel_writes() {
    use crate::score_bar::ScoreBar;
    fake_ui::reset();
    test_clock::stop();
    let log = crate::test_support::logger("ui-identity-score");
    let mut bar = ScoreBar::default();
    let mut out = Vec::new();
    let mut draws = Vec::new();
    for i in 0..90usize {
        let shown = (5..70).contains(&i);
        fake_ui::frame(|ctx| {
            game_header(ctx, 30 + i);
            bar.apply(ctx, shown, None, &log)
        });
        out.push(format!("## frame {i}"));
        out.extend(fake_ui::take_log());
        draws.push(format!("## {i}"));
        draws.extend(drawn(&[&bar.list]));
        test_clock::advance(FRAME);
    }
    test_clock::release();
    check_record("score", &out);
    check_draw_record("score", "score", &draws);
}
/// Tab: closed, held open while values change, closed, open again.
#[test]
fn team_panel_writes_match_1_5_3() {
    use crate::team_status::TeamUi;
    fake_ui::reset();
    test_clock::stop();
    let log = crate::test_support::logger("ui-identity-team");
    let hud = HudUi::default();
    let mut ui = TeamUi::default();
    let mut out = Vec::new();
    let mut draws = Vec::new();
    for i in 0..80usize {
        let active = (5..40).contains(&i) || (60..75).contains(&i);
        let roster: Vec<_> = if active {
            (0..2)
                .flat_map(|side| (0..5).map(move |lane| team_player(side, lane, i)))
                .collect()
        } else {
            Vec::new()
        };
        fake_ui::frame(|ctx| {
            // The team names the panel reads from the game's top bar.
            game_header(ctx, 30);
            crate::ui_theme::refresh(ctx, crate::team_status::PATH);
            ui.apply(ctx, active, &roster, Some(1), &hud, &log)
        });
        out.push(format!("## frame {i}"));
        out.extend(fake_ui::take_log());
        draws.push(format!("## {i}"));
        draws.extend(drawn(&[&ui.list]));
        test_clock::advance(FRAME);
    }
    test_clock::release();
    check_record("team", &out);
    check_draw_record("team", "team", &draws);
}

pub(super) fn stats_unit(
    t: usize,
    champion: Option<&str>,
    friendly: bool,
) -> crate::stats_panel::Unit {
    crate::stats_panel::Unit {
        champion: champion.map(Into::into),
        kind: if champion.is_some() {
            crate::stats_panel::Kind::Champion
        } else {
            crate::stats_panel::Kind::Tower
        },
        friendly,
        level: 1 + t / 20,
        hp: (900 - t * 3, 1000),
        shield: if t % 30 < 10 { 40 } else { 0 },
        values: std::array::from_fn(|k| 10. * k as f64 + (t / 7) as f64 * 0.5),
    }
}
/// The own stats panel and the target frame: shown, values changing, a
/// target change, the target cleared, control lost.
#[test]
fn stats_panels_writes_match_1_5_3() {
    use crate::stats_panel::TEST_UNITS;
    use crate::stats_ui::StatsUi;
    fake_ui::reset();
    test_clock::stop();
    let log = crate::test_support::logger("ui-identity-stats");
    let mut ui = StatsUi::default();
    let mut out = Vec::new();
    let mut draws = Vec::new();
    for i in 0..90usize {
        let own = (i >= 3).then(|| stats_unit(i, Some("hammerer"), true));
        let target = match i {
            10..=40 => Some(stats_unit(i, Some("ghost"), false)),
            41..=60 => Some(stats_unit(i, None, false)),
            _ => None,
        };
        TEST_UNITS.with(|t| *t.borrow_mut() = Some((own, target)));
        // A new background colour rebuilds both panels (frames 30 to 34).
        crate::ui_theme::TEST_BACKGROUND.with(|b| b.set((30..35).contains(&i).then_some(0x151720)));
        let mut bounds = Vec::new();
        fake_ui::frame(|ctx| {
            crate::ui_theme::refresh(ctx, crate::stats_ui::OWN);
            crate::ui_theme::refresh(ctx, crate::stats_ui::TARGET);
            ui.apply(ctx, i < 85, i < 75, false, &log, &mut bounds)
        });
        out.push(format!("## frame {i}"));
        out.extend(fake_ui::take_log());
        draws.push(format!("## {i}"));
        draws.extend(drawn(&[&ui.list]));
        out.push(format!("# bounds=[{}]", rects(&bounds)));
        test_clock::advance(FRAME);
    }
    TEST_UNITS.with(|t| *t.borrow_mut() = None);
    crate::ui_theme::TEST_BACKGROUND.with(|b| b.set(None));
    test_clock::release();
    check_record("stats", &out);
    check_draw_record("stats", "stats", &draws);
}

/// The screen effect: off, the low-health tint rising and breathing, a
/// death veil fading in, the respawn, off again.
#[test]
fn screen_effect_writes_match_1_5_3() {
    use crate::camera::{CameraFrame, Rect};
    use crate::screen_effect::Effect;
    fake_ui::reset();
    test_clock::stop();
    let log = crate::test_support::logger("ui-identity-effect");
    let camera = crate::camera::CameraControl::default();
    // The battlefield fills the screen while you control (1.7.7-dev2).
    let frame = CameraFrame {
        viewport: crate::battlefield::viewport(true),
        center: (480., 480.),
        extent: (1024., 1024.),
        zoom: 1.,
        minimap: Rect {
            x: 1581.,
            y: 740.,
            w: 320.,
            h: 320.,
        },
    };
    let mut effect = Effect::default();
    let mut out = Vec::new();
    let mut draws = Vec::new();
    for i in 0..150usize {
        camera.capture(frame);
        let mut s = athlete();
        s.hp = Some(match i {
            0..=9 => (900, 1000),
            10..=59 => (900 - (i - 10) * 16, 1000),
            60..=99 => (0, 1000),
            _ => (1000, 1000),
        });
        s.alive = !(60..100).contains(&i);
        effect.update(true, i < 140, Some(&s), 16_667);
        fake_ui::frame(|_| effect.apply(&camera, &log));
        out.push(format!("## frame {i}"));
        out.extend(fake_ui::take_log());
        draws.push(format!("## {i}"));
        draws.extend(drawn(&[&effect.list]));
        test_clock::advance(FRAME);
    }
    test_clock::release();
    check_record("effect", &out);
    check_draw_record("effect", "effect", &draws);
}
