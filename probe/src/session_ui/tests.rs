//! Tests for `session_ui.rs`.
use super::*;
#[test]
fn selection_events_expire_on_start_or_next_set() {
    if let Ok(dir) = std::env::var("LT_HUD_EXPORT_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("session.ui"), template()).unwrap();
    }
    let ui = SessionUi::default();
    // A choice is taken in any phase the champion may be changed in
    // (the swap column in a match), never while loading or released.
    ui.events.lock().unwrap().choice = Some(((1, 33, 1), 1, 3));
    assert_eq!(
        ui.take_choice(Some(Phase::Running), Some((1, 33, 1)), 1),
        Some(3)
    );
    for phase in [Phase::Loading, Phase::Released, Phase::Armed] {
        ui.events.lock().unwrap().choice = Some(((1, 33, 1), 1, 3));
        assert_eq!(ui.take_choice(Some(phase), Some((1, 33, 1)), 1), None);
        assert!(!swappable(Some(phase)));
    }
    assert!([Phase::Ready, Phase::Running, Phase::Paused, Phase::Ai]
        .into_iter()
        .all(|p| swappable(Some(p))));
    ui.events.lock().unwrap().swap = true;
    ui.close_swap();
    assert!(!ui.events.lock().unwrap().swap);
    ui.events.lock().unwrap().choice = Some(((1, 33, 1), 1, 3));
    assert_eq!(
        ui.take_choice(Some(Phase::Ready), Some((2, 33, 2)), 1),
        None
    );
    ui.events.lock().unwrap().choice = Some(((2, 33, 2), 2, 4));
    assert_eq!(
        ui.take_choice(Some(Phase::Ready), Some((2, 33, 2)), 3),
        None
    );
    ui.events.lock().unwrap().choice = Some(((2, 33, 2), 3, 4));
    assert_eq!(
        ui.take_choice(Some(Phase::Ready), Some((2, 33, 2)), 3),
        Some(4)
    );
}
/// The row on screen as `strip` leaves it.
fn row_ui(swap: bool) -> SessionUi {
    SessionUi {
        row: session_row::RowView {
            shown: true,
            at: (8., 1018.),
            swap: if swap {
                (0..5)
                    .map(|lane| session_row::SwapTile {
                        lane,
                        chosen: lane == 0,
                    })
                    .collect()
            } else {
                Vec::new()
            },
            ..Default::default()
        },
        ..Default::default()
    }
}
fn centre(ui: &SessionUi, c: Control) -> Option<(f32, f32)> {
    session_row::rect(&ui.row, c).map(|(x, y, w, h)| (x + w / 2., y + h / 2.))
}
#[test]
fn a_click_is_a_press_and_release_on_the_same_control() {
    let mut ui = row_ui(false);
    let pause = centre(&ui, Control::Pause);
    let camera = centre(&ui, Control::Camera);
    // Press and release on Pause: one click, on the release.
    assert_eq!(ui.clicks(pause, true), None);
    assert_eq!(ui.clicks(pause, true), None);
    assert_eq!(ui.clicks(pause, false), Some("primary"));
    assert_eq!(ui.clicks(pause, false), None);
    // Pressed on Pause, released on Camera: nothing.
    ui.clicks(pause, true);
    assert_eq!(ui.clicks(camera, false), None);
    // Pressed elsewhere, dragged onto Camera: nothing.
    ui.clicks(Some((900., 500.)), true);
    ui.clicks(camera, true);
    assert_eq!(ui.clicks(camera, false), None);
    // Each key's click name.
    for (c, name) in [
        (Control::Ai, "release"),
        (Control::Swap, "swap"),
        (Control::Settings, "settings"),
        (Control::Vision(0), "vision_own"),
        (Control::Vision(2), "vision_all"),
    ] {
        ui.clicks(centre(&ui, c), true);
        assert_eq!(ui.clicks(centre(&ui, c), false), Some(name));
    }
    // Nothing while the row is hidden.
    ui.row.shown = false;
    ui.clicks(pause, true);
    assert_eq!(ui.clicks(pause, false), None);
}
#[test]
fn the_open_swap_column_takes_clicks_on_its_tiles() {
    let mut ui = row_ui(true);
    let tile = centre(&ui, Control::Lane(3));
    ui.clicks(tile, true);
    assert_eq!(ui.clicks(tile, false), Some("lane3"));
    // Closed, the same place is the battlefield.
    let mut ui = row_ui(false);
    ui.clicks(tile, true);
    assert_eq!(ui.clicks(tile, false), None);
}
#[test]
fn the_tree_keeps_only_the_portraits_and_the_deck_faces() {
    let t = template();
    assert!(!t.contains("#more:") && !t.contains("#menu:") && !t.contains("ef_more"));
    // Drawn: no button runners in the tree.
    assert!(!t.contains("color_icon_button") && !t.contains("#tab_key"));
    assert!(t.contains("#lane4:empty") && t.contains("width: 32px; height: 32px"));
}
