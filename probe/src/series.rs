//! The series score for the Tab panel (1.7.7-dev7).
//!
//! The game keeps no per-game winners in its match record (read from the
//! mod's logs, 2026-11-26: only `need_win`), but each game's result screen
//! shows both teams and the series score after that game
//! (`main.contents.header.blue_team`, `blue_set`, `red_team`, `red_set`).
//! The mod reads them there and keeps them by team name until the next
//! game of the same match; the game never saves mid-series (the author),
//! so nothing is missed by a restart. Client thread.
use crate::native_timing::MatchKey;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
struct Series {
    /// The match the wins belong to.
    match_id: Option<u64>,
    /// Wins so far by team name (without the rank suffix).
    wins: HashMap<String, usize>,
}
static SERIES: Mutex<Option<Series>> = Mutex::new(None);

const RESULT: &str = "main.contents.header";

/// Every client frame: `key` while a match runs (a new match forgets the
/// last one's wins); on the result screen, the score after this game.
pub fn observe(
    ctx: &mod_api_stable::StableClient<'_>,
    key: Option<MatchKey>,
    result_screen: bool,
    log: &crate::Logger,
) {
    let Ok(mut guard) = SERIES.lock() else {
        return;
    };
    let series = guard.get_or_insert_with(Series::default);
    if let Some((_, id, _)) = key {
        if series.match_id != Some(id) {
            *series = Series {
                match_id: Some(id),
                wins: HashMap::new(),
            };
        }
    }
    if !result_screen || series.match_id.is_none() {
        return;
    }
    for side in ["blue", "red"] {
        let team = ctx.ui_text(&format!("{RESULT}.{side}_team"));
        let won = ctx
            .ui_text(&format!("{RESULT}.{side}_set"))
            .and_then(|s| s.trim().parse::<usize>().ok());
        if let (Some(team), Some(won)) = (team.filter(|t| !t.is_empty()), won) {
            if series.wins.insert(team.clone(), won) != Some(won) {
                log.write(&format!("SERIES {team} has won {won}"));
            }
        }
    }
}
/// Games won so far by the team the game's header names `label` (its name
/// with a rank suffix, e.g. "Griffin #1"), in match `id`.
pub fn wins(id: u64, label: &str) -> usize {
    let Ok(guard) = SERIES.lock() else { return 0 };
    let Some(series) = guard.as_ref().filter(|s| s.match_id == Some(id)) else {
        return 0;
    };
    series
        .wins
        .iter()
        .filter(|(name, _)| same_team(label, name))
        .map(|(_, w)| *w)
        .max()
        .unwrap_or(0)
}
/// The header's "Name #3" names team "Name".
pub fn same_team(label: &str, name: &str) -> bool {
    label == name
        || label
            .strip_prefix(name)
            .is_some_and(|rest| rest.starts_with(" #"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_header_label_names_its_team_with_or_without_the_rank() {
        assert!(same_team("Griffin #1", "Griffin"));
        assert!(same_team("NS RedForce #3", "NS RedForce"));
        assert!(same_team("Griffin", "Griffin"));
        assert!(!same_team("Griffin Academy #4", "Griffin"));
        assert!(!same_team("Griff #1", "Griffin"));
    }
}
