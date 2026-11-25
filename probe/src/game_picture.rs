//! Where the game's 1920 x 1080 picture sits in its window. The game keeps
//! that shape on any screen and fills the rest with black bars (seen in
//! game on a 2560 x 1600 laptop, the author, 2026-11-25: bars above and
//! below, the battlefield unchanged). So a window pixel becomes a UI unit by
//! the picture's own scale and position, not by stretching the whole window.
//! Centred bars and bars at the sides of a wider screen are a guess.

/// The game's UI size, which every mod coordinate uses.
pub const UI: (f32, f32) = (1920., 1080.);

/// The picture inside a client area of `width` x `height` pixels, as
/// (left, top, width, height) in client pixels.
pub fn picture(width: f32, height: f32) -> Option<(f32, f32, f32, f32)> {
    if !(width > 0. && height > 0.) {
        return None;
    }
    let scale = (width / UI.0).min(height / UI.1);
    let (w, h) = (UI.0 * scale, UI.1 * scale);
    Some(((width - w) / 2., (height - h) / 2., w, h))
}

/// A client pixel in UI units. A pixel on a black bar maps outside
/// 0..1920 x 0..1080 (see [`on_picture`]).
pub fn to_ui(point: (f32, f32), client: (f32, f32)) -> Option<(f32, f32)> {
    let (x, y, w, h) = picture(client.0, client.1)?;
    Some(((point.0 - x) * UI.0 / w, (point.1 - y) * UI.1 / h))
}

/// Whether a UI point is on the picture, not on a black bar.
pub fn on_picture(ui: (f32, f32)) -> bool {
    (0. ..UI.0).contains(&ui.0) && (0. ..UI.1).contains(&ui.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
    }

    #[test]
    fn a_16_by_9_window_maps_straight_onto_the_ui() {
        assert_eq!(picture(1920., 1080.), Some((0., 0., 1920., 1080.)));
        assert_eq!(picture(2560., 1440.), Some((0., 0., 2560., 1440.)));
        assert!(near(
            to_ui((1280., 720.), (2560., 1440.)).unwrap(),
            (960., 540.)
        ));
    }

    #[test]
    fn a_16_by_10_window_has_bars_above_and_below() {
        // The author's laptop: a 2560 x 1440 picture, 80 px bars.
        assert_eq!(picture(2560., 1600.), Some((0., 80., 2560., 1440.)));
        let ui = |x, y| to_ui((x, y), (2560., 1600.)).unwrap();
        assert!(near(ui(0., 80.), (0., 0.)));
        assert!(near(ui(1280., 800.), (960., 540.)));
        assert!(near(ui(2560., 1520.), (1920., 1080.)));
        // The old stretch put the picture's top edge at UI y 54.
        assert!(on_picture(ui(100., 81.)));
        assert!(!on_picture(ui(100., 40.)));
        assert!(!on_picture(ui(100., 1560.)));
    }

    #[test]
    fn a_wider_window_has_bars_at_the_sides() {
        assert_eq!(picture(3440., 1440.), Some((440., 0., 2560., 1440.)));
        assert!(near(to_ui((440., 0.), (3440., 1440.)).unwrap(), (0., 0.)));
        assert!(!on_picture(to_ui((200., 700.), (3440., 1440.)).unwrap()));
    }

    #[test]
    fn an_empty_window_has_no_picture() {
        assert_eq!(picture(0., 1080.), None);
        assert_eq!(to_ui((5., 5.), (1920., 0.)), None);
    }
}
