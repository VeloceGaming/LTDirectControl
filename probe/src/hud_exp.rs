//! The controlled athlete's experience for the HUD's strip under the health
//! bar (1.7.7-dev5).
//!
//! The total comes from the game's statistics document (`exp`; seen in game
//! 2026-11-26 on 0.7.4: 180 at level 2 and 444 at level 3). How much each
//! level needs comes from the active save's game settings (`need_exp`, the
//! experience from level n to n + 1). A mod may change that curve and the
//! level cap (the author plays with one), so it is read in every match,
//! never taken from the game's files.
use crate::native_timing::MatchKey;
use std::sync::Mutex;

/// The last total read: match, player, experience.
static TOTAL: Mutex<Option<(MatchKey, usize, usize)>> = Mutex::new(None);

/// Match worker, during the HUD sample: read the total for `player`.
/// `read` is `statistics_json` for a path.
pub fn observe(key: MatchKey, player: usize, read: impl Fn(&str) -> Option<String>) {
    let Some(exp) = read("exp").and_then(|json| json.trim().parse::<f64>().ok()) else {
        return;
    };
    if let Ok(mut total) = TOTAL.lock() {
        *total = Some((key, player, exp.max(0.) as usize));
    }
}
/// The total last read for this match and player.
pub fn total(identity: Option<(MatchKey, usize)>) -> Option<usize> {
    let (key, player) = identity?;
    TOTAL
        .lock()
        .ok()?
        .filter(|(k, p, _)| *k == key && *p == player)
        .map(|(_, _, exp)| exp)
}
/// The `need_exp` setting: a JSON array of whole numbers.
pub fn table(json: &str) -> Option<Vec<usize>> {
    let values: Vec<f64> = serde_json::from_str(json).ok()?;
    (!values.is_empty()).then(|| values.iter().map(|v| v.max(0.) as usize).collect())
}
/// How far into `level` the athlete is (0..1), from the total and the
/// table; full at the level cap (no entry for the next level).
pub fn share(total: usize, level: usize, table: &[usize]) -> Option<f32> {
    let done: usize = table.iter().take(level.checked_sub(1)?).sum();
    match table.get(level - 1) {
        None => Some(1.),
        Some(0) => None,
        Some(need) => Some((total.saturating_sub(done) as f32 / *need as f32).clamp(0., 1.)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_share_follows_the_table_and_is_full_at_the_cap() {
        // The author's curve, seen in game: 150, 250, 300, 450 ...
        let t = table("[150,250,300,450]").unwrap();
        assert_eq!(share(0, 1, &t), Some(0.));
        assert_eq!(share(75, 1, &t), Some(0.5));
        // Level 2 at 180: 30 of 250. Level 3 at 444: 44 of 300.
        assert_eq!(share(180, 2, &t), Some(30. / 250.));
        assert_eq!(share(444, 3, &t), Some(44. / 300.));
        // A total read a moment before the level up never goes negative.
        assert_eq!(share(390, 3, &t), Some(0.));
        // Level 5 has no next entry: the cap, full.
        assert_eq!(share(5000, 5, &t), Some(1.));
        assert_eq!(share(10, 0, &t), None);
        assert_eq!(table("[]"), None);
        assert_eq!(table("{\"a\":1}"), None);
        assert_eq!(table("[150.0, 250]"), Some(vec![150, 250]));
    }
}
