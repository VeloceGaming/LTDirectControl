//! How far past the map the game's camera may go (1.7.2-dev4).
//!
//! The game's camera update keeps the camera centre inside the map plus a
//! margin: 90 world units in the normal layout, 360 in full width, divided
//! by max(zoom, 1), and the view's half size kept inside that (read from
//! the code, both supported versions; the instructions are each version's
//! `layout::CAMERA_MARGIN_LOADS`). The camera family points those two loads
//! at two floats of the mod's own. While the mod owns the camera they hold
//! a margin the clamp never reaches, and the mod keeps every centre it
//! writes on the map itself (`camera::on_map`), so the camera can centre a
//! champion standing at the map's edge (League). Otherwise they hold the
//! game's own values and the game behaves as without the mod.

/// The game's own margins: normal layout, full width.
pub const GAME: [f32; 2] = [90.0, 360.0];
/// While the mod owns the camera. The clamp's bounds are
/// `half view - margin` and `960 + margin - half view` per axis, where both
/// the margin and the half view are divided by the same max(zoom, 1); the
/// half view is at most 1920 x 8192 / 4096 = 3840 world units for any
/// extent the mod accepts (`CameraFrame::valid`). A margin far above that
/// keeps every point of the map inside the bounds and never takes the
/// game's "view wider than the map" branch (which centres on 480, 480).
pub const OWNED: f32 = 100_000.0;

/// The two floats for this frame: `owned` while the mod drives the camera.
pub fn values(owned: bool) -> [f32; 2] {
    if owned {
        [OWNED; 2]
    } else {
        GAME
    }
}

/// `instruction` (a RIP-relative load at `site`, disp32 at +4, 8 bytes
/// long) pointed at `target` instead.
pub fn repoint(site: usize, instruction: [u8; 8], target: usize) -> Result<[u8; 8], String> {
    let bytes = repoint_load(site, &instruction, target)?;
    Ok(bytes.try_into().expect("8 bytes"))
}

/// Any RIP-relative load whose disp32 is its last four bytes (no
/// immediate after it), pointed at `target` instead.
pub fn repoint_load(site: usize, instruction: &[u8], target: usize) -> Result<Vec<u8>, String> {
    let len = instruction.len();
    if len < 5 {
        return Err("RIP load too short".into());
    }
    let delta = i32::try_from(target as i128 - (site as i128 + len as i128))
        .map_err(|_| "RIP load target outside reach")?;
    let mut bytes = instruction.to_vec();
    bytes[len - 4..].copy_from_slice(&delta.to_le_bytes());
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The clamp as the game computes it (one axis), from the code: bounds
    /// from the margin and half view, both already divided by max(zoom, 1).
    fn game_clamp(centre: f32, half_view: f32, margin: f32) -> f32 {
        let low = half_view - margin;
        let high = 960. + margin - half_view;
        if low > high {
            return 480.;
        }
        centre.max(low).min(high)
    }
    #[test]
    fn the_owned_margin_never_moves_a_centre_on_the_map() {
        for zoom in [0.5f32, 1., 2., 3.] {
            let divisor = zoom.max(1.);
            // The widest view the mod accepts: 1920 px of an 8192 extent.
            for half_view in [100., 960., 3840.] {
                let half_view = half_view / divisor;
                for centre in [0., 0.5, 480., 959.5, 960.] {
                    let kept = game_clamp(centre, half_view, OWNED / divisor);
                    assert_eq!(kept, centre, "zoom {zoom} half {half_view}");
                }
            }
        }
        // The game's own normal margin does move an edge centre.
        assert_ne!(game_clamp(0., 480., GAME[0]), 0.);
        assert_eq!(values(false), GAME);
        assert_eq!(values(true), [OWNED; 2]);
    }
    #[test]
    fn repointing_rewrites_only_the_displacement() {
        let instruction = [0xf3, 0x0f, 0x10, 0x1d, 0x65, 0x19, 0x3e, 0x01];
        let site = 0x142c6d583;
        let bytes = repoint(site, instruction, site + 8 + 0x1234).unwrap();
        assert_eq!(bytes[..4], instruction[..4]);
        assert_eq!(i32::from_le_bytes(bytes[4..].try_into().unwrap()), 0x1234);
        let back = repoint(site, instruction, site - 0x10).unwrap();
        assert_eq!(i32::from_le_bytes(back[4..].try_into().unwrap()), -0x18);
        assert!(repoint(site, instruction, site + 0x1_0000_0000).is_err());
        // The game's own operand, rebuilt from its target.
        let original = site + 8 + 0x013e1965;
        assert_eq!(repoint(site, instruction, original).unwrap(), instruction);
    }
    #[test]
    fn a_nine_byte_load_keeps_its_prefix_and_counts_from_its_end() {
        // 0.7.4's pand xmm8, [rip+disp] at 0x239fb04 (the camera clamp).
        let instruction = [0x66, 0x44, 0x0f, 0xdb, 0x05, 0x33, 0xd6, 0xef, 0x01];
        let site = 0x14239fb04;
        let original = site + 9 + 0x01efd633;
        assert_eq!(
            repoint_load(site, &instruction, original).unwrap(),
            instruction
        );
        let moved = repoint_load(site, &instruction, site + 9 + 0x40).unwrap();
        assert_eq!(moved[..5], instruction[..5]);
        assert_eq!(i32::from_le_bytes(moved[5..].try_into().unwrap()), 0x40);
        assert!(repoint_load(site, &instruction[..4], original).is_err());
    }
}
