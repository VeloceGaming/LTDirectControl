//! The session window's shared pieces: the strip root's size and the keys
//! its tooltips and the deck name. The row itself is drawn by
//! `session_row.rs` (1.7.9-dev9), the deck and the character select by
//! `session_deck.rs`; the old drawn strip and pre-match chooser that lived
//! here were replaced by them.
use crate::key_cap::KeyText;

/// The strip root in the UI tree: 656 x 56 at the bottom left (x 8); the
/// drawn row's place is checked against it.
pub const STRIP: (f32, f32) = (656., 56.);

/// The keys the row's tooltips and the deck name, as bound now.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionKeys {
    pub start: KeyText,
    pub release: KeyText,
    /// The camera tooltip's two keys (1.6.0-dev5).
    pub camera: KeyText,
    pub follow: KeyText,
}
impl Default for SessionKeys {
    fn default() -> Self {
        Self {
            start: KeyText::new("start"),
            release: KeyText::new("release"),
            camera: KeyText::new("camera_toggle"),
            follow: KeyText::new("follow"),
        }
    }
}
impl SessionKeys {
    /// Follow the bindings in `values` (every frame; text rebuilt on a change).
    pub fn follow(&mut self, values: &crate::settings::Values) {
        self.start.follow(values, "start");
        self.release.follow(values, "release");
        self.camera.follow(values, "camera_toggle");
        self.follow.follow(values, "follow");
    }
}
