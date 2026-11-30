//! The HUD's pixel digits (1.7.11-dev9; design
//! `design/hud/font-numbers/LOCKED.md`, local): seven sets, each a font made
//! by `tools/generate_pixel_fonts.py` whose digits are squares on the icons'
//! 2 px grid when drawn at the set's own size. Its font set falls back to the
//! numeric font (Manrope) for any other character, so letters ("ms") and
//! marks the set lacks ("—") keep today's look. Key caps stay numeric.
mod advances;

/// One digit set: its height is its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// 12 px, 1-dot strokes: small secondary numbers.
    S,
    /// 14 px: health, level, live rating.
    M,
    /// 16 px: K/D/A, creep score, respawn, gold.
    B,
    /// 22 px: the cooldown count, the kill score, the input delay.
    L,
    /// 14 px, 1-dot strokes (1.7.11-dev10): stats, clock, the score bar's
    /// gold.
    ThinM,
    /// 16 px, 1-dot strokes: the Tab panel's K/D/A, creep score and gold.
    ThinB,
    /// 12 px like S with a narrow 1: level badges.
    Badge,
}
impl Set {
    pub const ALL: [Set; 7] = [
        Set::S,
        Set::M,
        Set::B,
        Set::L,
        Set::ThinM,
        Set::ThinB,
        Set::Badge,
    ];
    /// The font size that puts one dot on 2 x 2 screen pixels.
    pub const fn size(self) -> f32 {
        match self {
            Set::S | Set::Badge => 12.,
            Set::M | Set::ThinM => 14.,
            Set::B | Set::ThinB => 16.,
            Set::L => 22.,
        }
    }
    /// The font set (pixel font, then the numeric font's chain).
    pub const fn asset(self) -> &'static str {
        match self {
            Set::S => "asset/lt_direct_control/font/pixel_s",
            Set::M => "asset/lt_direct_control/font/pixel_m",
            Set::B => "asset/lt_direct_control/font/pixel_b",
            Set::L => "asset/lt_direct_control/font/pixel_l",
            Set::ThinM => "asset/lt_direct_control/font/pixel_m_thin",
            Set::ThinB => "asset/lt_direct_control/font/pixel_b_thin",
            Set::Badge => "asset/lt_direct_control/font/pixel_badge",
        }
    }
}
/// `text`'s width in `set`: the pixel advances (each glyph and the dot
/// after it), the numeric font's for any character the set lacks.
pub fn width(text: &str, set: Set) -> f32 {
    let mut buf = [0u8; 4];
    text.chars()
        .map(|c| match advances::advance(set, c) {
            Some(dots) => 2. * f32::from(dots),
            None => crate::hud_style::width(c.encode_utf8(&mut buf), set.size()),
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn digits_advance_on_the_dot_grid_and_other_characters_fall_back() {
        // B: 5 dots wide and one after: 12 px; "1" is 3 + 1 dots.
        assert_eq!(width("0", Set::B), 12.);
        assert_eq!(width("10", Set::B), 20.);
        // A space is three dots.
        assert_eq!(width(" ", Set::S), 6.);
        // Any level fits its badge (16 px): the last dot is the gap.
        for level in 1..=19 {
            assert!(width(&level.to_string(), Set::Badge) - 2. <= 16.);
        }
        // "ms" is the numeric font's.
        assert!(width("20ms", Set::L) > width("20", Set::L));
    }
    #[test]
    fn the_fonts_and_their_record_match_the_sets() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let record: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(root.join("../tools/records/pixel-fonts.json")).unwrap(),
        )
        .unwrap();
        for set in Set::ALL {
            let name = set.asset().rsplit('/').next().unwrap();
            let key = name.trim_start_matches("pixel_");
            assert_eq!(record["sizes"][key].as_f64(), Some(f64::from(set.size())));
            assert!(root.join(format!("font/{name}.font_set")).is_file());
            assert!(root.join(format!("font/lt_{name}.ttf")).is_file());
        }
    }
}
