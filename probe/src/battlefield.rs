//! The battlefield's height (1.7.7-dev2).
//!
//! In the full-width layout the game draws the battlefield in a fixed
//! 1920 x 974 window, 50 below the screen's top (read from the code, 0.7.3
//! and 0.7.4): two constants, read by three loads, the renderer's size and
//! position and the camera update's view clamp (each version's
//! `layout::BATTLEFIELD_LOADS`). The renderer shows the middle of a
//! 2048-square picture of the world, so 1080 rows fit. The camera family
//! points the three loads at the mod's own block: while the mod owns the
//! camera it holds the whole 1920 x 1080 screen, otherwise the game's own
//! values, so the game behaves as without the mod.

use crate::camera::Rect;

// The game's top bar over the full battlefield: `score_bar.rs`.

/// One of the game's loads of the window, as each version's
/// `layout::BATTLEFIELD_LOADS` lists it: (rva, the instruction, its data
/// rva, the data's first 8 bytes, the offset of the mod's value it reads).
pub type Load = (usize, &'static [u8], usize, [u8; 8], usize);

/// Where each value sits in the mod's block. The clamp reads the size as a
/// whole 16-byte operand (`pand`), so it starts the 16-aligned block.
pub const SIZE_OFFSET: usize = 0;
pub const TOP_OFFSET: usize = 16;

/// The block's two 16-byte values: the size (width, height) and the
/// position (top, then a 1920 the game keeps beside it), each padded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub size: [f32; 4],
    pub top: [f32; 4],
}
/// The game's own window.
pub const GAME: Layout = Layout {
    size: [1920., 974., 0., 0.],
    top: [50., 1920., 0., 0.],
};
/// The whole screen.
pub const FULL: Layout = Layout {
    size: [1920., 1080., 0., 0.],
    top: [0., 1920., 0., 0.],
};

pub fn values(full: bool) -> Layout {
    if full {
        FULL
    } else {
        GAME
    }
}

/// The battlefield's window on screen, in UI units.
pub fn viewport(full: bool) -> Rect {
    let v = values(full);
    Rect {
        x: 0.,
        y: v.top[0],
        w: v.size[0],
        h: v.size[1],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_game_window_ends_where_it_always_did_and_full_is_the_screen() {
        let game = viewport(false);
        assert_eq!((game.y, game.y + game.h), (50., 1024.));
        let full = viewport(true);
        assert_eq!((full.x, full.y, full.w, full.h), (0., 0., 1920., 1080.));
        // The renderer shows the middle of a 2048-square picture.
        const { assert!(FULL.size[0] <= 2048. && FULL.size[1] <= 2048.) };
        const { assert!(TOP_OFFSET >= SIZE_OFFSET + 16 && SIZE_OFFSET.is_multiple_of(16)) };
    }
}
