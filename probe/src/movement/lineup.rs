//! Athletes signed after your team was found (1.7.11-dev1): the team kept
//! across matches is only re-checked for departures, so each match's unknown
//! athletes have their contract read once.
use super::{contract_team, Logger, Movement, RecordKindV1, StableClient};

impl Movement {
    /// A kept team is only checked for departures, so an athlete signed since
    /// it was found is unknown: read the contract of each of this match's
    /// athletes the team does not list, once per match (at most 10 reads),
    /// and add yours, also to the kept team for the next match.
    pub(super) fn learn_lineup(&self, ctx: &StableClient<'_>, logger: &Logger) {
        let Some((team, unchecked)) = self.state.lock().ok().and_then(|state| {
            let team = state.selection.own_team?;
            Some((team, state.selection.unchecked_athletes()))
        }) else {
            return;
        };
        if unchecked.is_empty() {
            return;
        }
        // The game is called with no lock held.
        let read: Vec<(usize, bool)> = unchecked
            .into_iter()
            .map(|athlete| {
                let yours = ctx
                    .record_get_json(RecordKindV1::Athlete, athlete, "contract")
                    .and_then(|json| contract_team(&json))
                    == Some(team);
                (athlete, yours)
            })
            .collect();
        if let Ok(mut state) = self.state.lock() {
            if state.selection.own_team != Some(team) {
                return;
            }
            for &(athlete, yours) in &read {
                state.selection.learn(athlete, yours);
            }
        }
        let joined: Vec<usize> = read.iter().filter(|(_, y)| *y).map(|(a, _)| *a).collect();
        if joined.is_empty() {
            return;
        }
        if let Ok(mut known) = self.known.lock() {
            if let Some((kept, _, athletes)) = known.team.as_mut() {
                if *kept == team {
                    athletes.extend(joined.iter().copied());
                }
            }
        }
        logger.write(&format!(
            "MANUAL own_team={team}: athletes {joined:?} in this match were signed after the team was found; added"
        ));
    }
    /// True while this match has athletes whose contract is not read yet.
    pub fn lineup_pending(&self) -> bool {
        self.state
            .lock()
            .is_ok_and(|state| !state.selection.unchecked_athletes().is_empty())
    }
}
