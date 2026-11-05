//! Retreat and Enemy missing that the teammates act on with their hands too
//! (1.7.2-dev8, the author's go-ahead for option A, 2026-11-05).
//!
//! Both pings drive the game's plan through the step hook (the driven
//! windows, `ping_orders::Drive`), but a teammate's attacks and skills are
//! decided apart from his plan: he "agreed" to retreat and kept hitting the
//! tower or the minions (seen in game by the author on 0.7.1, 1.7.2-dev7).
//! So, for the same window, the mod's one registered per-player AI
//! (`simulation.rs`, like the take's walk, `walk.rs`) also changes his
//! input. No hook, no game address.
//!
//! - **Retreat** ([`Kind::Retreat`], `ping_orders::RETREAT_SECS`): a move,
//!   an auto attack or nothing becomes a move to his own base; his skills
//!   and ultimate (an escape) and a recall pass.
//! - **Enemy missing** ([`Kind::Careful`], the regroup window's
//!   `ping_orders::REGROUP_SECS`): only an auto attack on a tower becomes a
//!   move to his own base; he still farms.
//!
//! Every teammate the ping addresses gets it, whatever his row on the stack
//! (the rows are the driven window's answers). A newer order to him
//! ([`end_for`]) or control released ([`end_all`]) ends it at once.
//!
//! Threads: the client writes the table at the ping ([`start`]); `think`
//! runs on the simulation's worker, after one atomic check, reads it under
//! a short lock and acts only in the viewed match. It keeps no pointer.
use super::places;
use crate::native_timing::MatchKey;
use crate::Logger;
use mod_api_stable::{InputKindV1, InputV1, StableAiContext};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Which ping it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Retreat,
    Careful,
}
impl Kind {
    /// Its window, in seconds (the driven window's).
    pub fn secs(self) -> usize {
        let secs = match self {
            Kind::Retreat => crate::native_adapter::ping_orders::RETREAT_SECS,
            Kind::Careful => crate::native_adapter::ping_orders::REGROUP_SECS,
        };
        secs as usize
    }
    fn text(self) -> &'static str {
        match self {
            Kind::Retreat => "retreat",
            Kind::Careful => "careful",
        }
    }
}
/// One think's decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// His own input stands.
    Pass,
    /// A move to his own base instead.
    Home,
    /// The window is over.
    End,
}
/// Pure: `base` his own input, `tower` whether it attacks a tower, `since`
/// ticks since his first think in it.
pub fn decide(kind: Kind, base: Option<InputV1>, tower: bool, since: usize, tps: usize) -> Step {
    if since >= kind.secs() * tps.max(1) {
        return Step::End;
    }
    let input = base.and_then(|b| InputKindV1::from_code(b.kind));
    match (kind, input) {
        (Kind::Retreat, None | Some(InputKindV1::Move | InputKindV1::Attack)) => Step::Home,
        (Kind::Careful, Some(InputKindV1::Attack)) if tower => Step::Home,
        _ => Step::Pass,
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    serial: u64,
    index: u8,
    player: usize,
    kind: Kind,
    /// The tick of his first think in it.
    start: Option<usize>,
    ended: bool,
    replaced: u32,
}
struct Table {
    key: MatchKey,
    entries: Vec<Entry>,
}
static TABLE: Mutex<Option<Table>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Client: ping `serial` of `kind` to `players` (teammate index, SDK player
/// id). It replaces any running entry of those players.
pub fn start(key: MatchKey, serial: u64, kind: Kind, players: &[(u8, usize)], log: &Logger) {
    let Ok(mut t) = TABLE.lock() else {
        return;
    };
    let table = t.get_or_insert_with(|| Table {
        key,
        entries: Vec::new(),
    });
    if table.key != key {
        table.key = key;
        table.entries.clear();
    }
    table
        .entries
        .retain(|e| !e.ended && !players.iter().any(|(_, p)| *p == e.player));
    for &(index, player) in players {
        table.entries.push(Entry {
            serial,
            index,
            player,
            kind,
            start: None,
            ended: false,
            replaced: 0,
        });
        log.write(&format!(
            "PING disengage n={serial} to={index} player={player} start kind={}",
            kind.text()
        ));
    }
    ACTIVE.store(!table.entries.is_empty(), Ordering::Release);
}
/// Client: the entries of the teammates in `to` end (a newer order).
pub fn end_for(to: [bool; 5], log: &Logger) {
    finish(
        |e| to.get(usize::from(e.index)).copied().unwrap_or(false),
        "replaced",
        log,
    );
}
/// Client: every entry ends (control released).
pub fn end_all(log: &Logger) {
    finish(|_| true, "released", log);
}
fn finish(pick: impl Fn(&Entry) -> bool, why: &str, log: &Logger) {
    let Ok(mut t) = TABLE.lock() else {
        return;
    };
    let Some(table) = t.as_mut() else {
        return;
    };
    for e in table.entries.iter_mut().filter(|e| !e.ended && pick(e)) {
        e.ended = true;
        log.write(&end_line(e, why));
    }
    table.entries.retain(|e| !e.ended);
    ACTIVE.store(!table.entries.is_empty(), Ordering::Release);
}
fn end_line(e: &Entry, why: &str) -> String {
    format!(
        "PING disengage n={} to={} end why={why} kind={} replaced={}",
        e.serial,
        e.index,
        e.kind.text(),
        e.replaced
    )
}

/// The simulation's worker, every think of every player: the move home for
/// a teammate in a window, else None (his own input stands).
pub fn think(
    ctx: &mut StableAiContext<'_>,
    base: Option<InputV1>,
    log: &Logger,
) -> Option<InputV1> {
    if !ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    let player = ctx.player_id();
    let (key, entry) = {
        let t = TABLE.lock().ok()?;
        let table = t.as_ref()?;
        let e = *table
            .entries
            .iter()
            .find(|e| e.player == player && !e.ended)?;
        (table.key, e)
    };
    let (viewed, tower) = {
        let sim = ctx.sim()?;
        let origin = sim.sim_origin()?;
        let viewed = origin.kind == 2 && (sim.seed(), origin.match_id, origin.set_index) == key;
        let tower = base
            .filter(|b| b.kind == InputKindV1::Attack.code())
            .and_then(|b| sim.get_entity(b.target.target_id))
            .is_some_and(|u| u.is_tower());
        (viewed, tower)
    };
    if !viewed {
        return None;
    }
    let tick = ctx.tick();
    let since = entry.start.map_or(0, |s| tick.saturating_sub(s));
    let step = decide(entry.kind, base, tower, since, super::SECOND);
    let home = u8::try_from(ctx.team())
        .ok()
        .and_then(places::home)
        .map(|(x, y)| InputV1::move_to(x, y))
        .filter(|i| ctx.is_valid_input(i));
    let mut t = TABLE.lock().ok()?;
    let table = t.as_mut()?;
    let e = table
        .entries
        .iter_mut()
        .find(|e| e.player == player && e.serial == entry.serial && !e.ended)?;
    e.start.get_or_insert(tick);
    match step {
        Step::End => {
            e.ended = true;
            log.write(&end_line(e, "window"));
            table.entries.retain(|e| !e.ended);
            ACTIVE.store(!table.entries.is_empty(), Ordering::Release);
            None
        }
        Step::Home => {
            if home.is_some() {
                e.replaced += 1;
            }
            home
        }
        Step::Pass => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api_stable::InputTargetV1;

    fn input(kind: InputKindV1) -> Option<InputV1> {
        Some(InputV1::action(kind, InputTargetV1::target(9)))
    }
    #[test]
    fn retreat_walks_home_but_lets_skills_and_the_recall_through() {
        for base in [input(InputKindV1::Move), input(InputKindV1::Attack), None] {
            assert_eq!(decide(Kind::Retreat, base, false, 0, 60), Step::Home);
        }
        for kind in [
            InputKindV1::Skill,
            InputKindV1::Skill2,
            InputKindV1::Ult,
            InputKindV1::Return,
        ] {
            assert_eq!(
                decide(Kind::Retreat, input(kind), false, 0, 60),
                Step::Pass,
                "{kind:?}"
            );
        }
        // Five seconds, as the driven window.
        assert_eq!(decide(Kind::Retreat, None, false, 299, 60), Step::Home);
        assert_eq!(decide(Kind::Retreat, None, false, 300, 60), Step::End);
    }
    #[test]
    fn enemy_missing_stops_only_tower_hits() {
        let attack = input(InputKindV1::Attack);
        assert_eq!(decide(Kind::Careful, attack, true, 0, 60), Step::Home);
        assert_eq!(
            decide(Kind::Careful, attack, false, 0, 60),
            Step::Pass,
            "a minion"
        );
        assert_eq!(
            decide(Kind::Careful, input(InputKindV1::Move), false, 0, 60),
            Step::Pass
        );
        assert_eq!(decide(Kind::Careful, None, false, 0, 60), Step::Pass);
        assert_eq!(
            decide(Kind::Careful, attack, true, 600, 60),
            Step::End,
            "10 s"
        );
    }
    #[test]
    fn a_newer_order_or_release_ends_it() {
        let log = crate::test_support::logger("disengage");
        let key = (4, 5, 6);
        start(key, 3, Kind::Retreat, &[(0, 10), (3, 13)], &log);
        assert!(ACTIVE.load(Ordering::Acquire));
        end_for([true, false, false, false, false], &log);
        assert!(ACTIVE.load(Ordering::Acquire), "teammate 3 still has it");
        start(key, 4, Kind::Careful, &[(3, 13)], &log);
        let kinds: Vec<Kind> = TABLE
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .map(|e| e.kind)
            .collect();
        assert_eq!(kinds, [Kind::Careful], "the newer ping replaced his");
        end_all(&log);
        assert!(!ACTIVE.load(Ordering::Acquire));
    }
}
