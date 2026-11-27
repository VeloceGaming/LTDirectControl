//! The map's size. The base game's battlefield is 960 000 world units
//! (960 map units) each way. A map mod can make it bigger by changing the
//! game's own number for it (2026-11-27: the Workshop's Summoner's Rift,
//! 1 937 454 on game 0.7.3). The native adapter reads that number from the
//! game every frame (`set`); everything that turns a screen point into a
//! map point, or keeps a point on the map, asks `world` or `units`.
use std::sync::atomic::{AtomicU64, Ordering};

/// The base game's map edge, in world units.
pub const BASE: u64 = 960_000;
/// The largest edge believed: four times the base map. A larger number is
/// not a map size, so the base edge stays.
const LARGEST: u64 = 4 * BASE;

static EDGE: AtomicU64 = AtomicU64::new(BASE);

/// The map edge in world units.
pub fn world() -> u64 {
    EDGE.load(Ordering::Relaxed)
}
/// The map edge in map units (world units / 1000).
pub fn units() -> f32 {
    world() as f32 / 1000.
}
/// Whether the map is the base game's size. The mod's own wall grid
/// (`map_path`) describes the base map only.
pub fn is_base() -> bool {
    world() == BASE
}
/// Takes the game's current map edge (`accepted`). Returns whether the
/// edge changed.
pub fn set(edge: u64) -> bool {
    let edge = accepted(edge);
    EDGE.swap(edge, Ordering::Relaxed) != edge
}
/// The edge believed for a number read from the game: the base map's size
/// up to four times it; anything else is not a map size, so the base edge.
fn accepted(edge: u64) -> u64 {
    if (BASE..=LARGEST).contains(&edge) {
        edge
    } else {
        BASE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The edge itself is global and other tests read it, so only the rule
    // is tested here.
    #[test]
    fn only_a_plausible_map_size_is_taken() {
        assert_eq!(accepted(BASE), BASE);
        assert_eq!(accepted(1_937_454), 1_937_454);
        assert_eq!(accepted(LARGEST), LARGEST);
        assert_eq!(accepted(LARGEST + 1), BASE);
        assert_eq!(accepted(0), BASE);
        assert_eq!(accepted(959_999), BASE);
        assert!(is_base());
    }
}
