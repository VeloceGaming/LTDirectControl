//! The play watch (1.7.13-dev1): after a Take or a Defend at a pit, one
//! `probe.log` line a second for [`WATCH_SECS`] says what the team does
//! about it: each athlete's health, distance to the pit and plan, what
//! their AI holds of the team's play, and (1.7.13-dev3) the monster's health
//! and the damage the game predicts on it, which its "too late" refusal
//! reads. Seen in game 2026-12-01: the rows read
//! "on it" and the team did not come; the log could not say why.
//!
//! Read only, two halves. Each brain's step (`windows/team_call.rs`, on the
//! viewed match's worker) notes its [`Play`] with atomics, no lock; the
//! simulation's own second (`pings::observe`) adds what the official
//! interface shows and writes the line. Nothing runs without a watch.
use super::places;
use crate::native_adapter::signal_call as call;
use crate::Logger;
use mod_api_stable::StableSim;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// A watch's length.
const WATCH_SECS: usize = 30;

/// What one brain holds of the team's play for the watched monster
/// (offsets: `TeamCall`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Play {
    /// The big plan's raw tag (guess on 0.7.4: 11 the Morgard hunt, 12 the
    /// Serpen hunt).
    pub plan: u64,
    /// The record's phase (1 Setup, 2 Assemble, 3 Hunt), None: no record.
    pub phase: Option<u8>,
    /// The play's common arrival and its deadline, in ticks.
    pub arrive: u64,
    pub deadline: u64,
    /// The last time a play for it stopped: the tick and the game's code.
    pub stop: (u64, u8),
    /// The damage a tick the game predicts on the monster (0: none).
    pub dpt: u64,
}
/// The watch: the ping's serial, then 1 for Morgard (k), then 1 (0: none).
static WATCH: AtomicU64 = AtomicU64::new(0);
/// The plays by brain (side * 5 + index): plan, phase (0 none), arrive,
/// deadline, the stop's tick and code, and whether it was noted.
static PLAYS: [[AtomicU64; 8]; 10] = [const { [const { AtomicU64::new(0) }; 8] }; 10];

/// Client: ping `serial` at pit `k` (Serpen 0, Morgard 1) is watched,
/// replacing any other.
pub(super) fn start(serial: u64, k: u8) {
    for slot in &PLAYS {
        slot[7].store(0, Ordering::Release);
    }
    WATCH.store(
        (serial << 2) | (u64::from(k & 1) << 1) | 1,
        Ordering::Release,
    );
}
/// The watched monster (Serpen 0, Morgard 1). One atomic load.
pub(crate) fn watched() -> Option<u8> {
    let raw = WATCH.load(Ordering::Acquire);
    (raw != 0).then_some(((raw >> 1) & 1) as u8)
}
/// A brain's step while a watch runs.
pub(crate) fn note(side: u8, index: u8, p: Play) {
    let Some(slot) = PLAYS.get(usize::from(side) * 5 + usize::from(index)) else {
        return;
    };
    let values = [
        p.plan,
        u64::from(p.phase.unwrap_or(0)),
        p.arrive,
        p.deadline,
        p.stop.0,
        u64::from(p.stop.1),
        p.dpt,
        1,
    ];
    for (to, value) in slot.iter().zip(values) {
        to.store(value, Ordering::Release);
    }
}
fn noted(side: u8, index: u8) -> Option<Play> {
    let slot = PLAYS.get(usize::from(side) * 5 + usize::from(index))?;
    let v: [u64; 8] = std::array::from_fn(|i| slot[i].load(Ordering::Acquire));
    (v[7] != 0).then_some(Play {
        plan: v[0],
        phase: (v[1] != 0).then_some(v[1] as u8),
        arrive: v[2],
        deadline: v[3],
        stop: (v[4], v[5] as u8),
        dpt: v[6],
    })
}

/// One athlete on the line.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Athlete {
    index: u8,
    me: bool,
    /// Health percent (0 dead), and map units to the pit.
    hp: u64,
    gap: u64,
    play: Option<Play>,
}
/// Seconds from now to `tick`, signed.
fn seconds(tick: u64, now: u64) -> f64 {
    (tick as f64 - now as f64) / super::SECOND as f64
}
fn athlete_text(a: Athlete, start: u64, now: u64) -> String {
    let who = if a.me { "(you)" } else { "" };
    let play = a.play.map_or("play=?".to_owned(), |p| {
        let mut text = format!("plan={}", p.plan);
        text += &match p.phase {
            None => " play=none".to_owned(),
            Some(phase) => format!(
                " play={} arrive={:+.1} deadline={:+.1}",
                match phase {
                    1 => "setup".to_owned(),
                    2 => "assemble".to_owned(),
                    3 => "hunt".to_owned(),
                    other => other.to_string(),
                },
                seconds(p.arrive, now),
                seconds(p.deadline, now)
            ),
        };
        if p.stop.1 != 0 && (start..=now).contains(&p.stop.0) {
            text += &format!(" stop={}@{}", p.stop.1, p.stop.0);
        }
        text
    });
    format!("{}{who} hp={} d={} {play}", a.index, a.hp, a.gap)
}
/// The monster: health percent, and the percent it lost in the last second.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Monster {
    hp: u64,
    lost: u64,
}
fn line(
    serial: u64,
    (start, now): (u64, u64),
    up: bool,
    monster: Option<Monster>,
    enemies: usize,
    team: &[Athlete],
) -> String {
    let monster = monster.map_or(String::new(), |m| format!(" monster={}%-{}", m.hp, m.lost));
    // The team's prediction, as the first athlete with a play noted holds it.
    let dpt = team
        .iter()
        .find_map(|a| a.play.map(|p| p.dpt))
        .map_or(String::new(), |d| format!(" dpt={d}"));
    let team: Vec<String> = team.iter().map(|a| athlete_text(*a, start, now)).collect();
    format!(
        "PING watch n={serial} t={now} up={}{monster}{dpt} enemies={enemies} | {}",
        u8::from(up),
        team.join(" | ")
    )
}

/// From the viewed match's simulation, once a second (`pings::observe`).
pub(super) fn sample(sim: &StableSim<'_>, tick: usize, controlled: usize, logger: &Logger) {
    let raw = WATCH.load(Ordering::Acquire);
    if raw == 0 {
        return;
    }
    // A new watch starts at its first second.
    static SINCE: Mutex<(u64, usize)> = Mutex::new((0, 0));
    let Ok(mut since) = SINCE.lock() else {
        return;
    };
    if since.0 != raw {
        *since = (raw, tick);
    }
    let start = since.1;
    drop(since);
    if tick < start || tick >= start + WATCH_SECS * super::SECOND {
        // Over, unless the client just started another.
        let _ = WATCH.compare_exchange(raw, 0, Ordering::AcqRel, Ordering::Acquire);
        return;
    }
    let k = ((raw >> 1) & 1) as u8;
    let pit = places::walk_target(1 - k);
    let gap = |at: (u64, u64)| super::walk::gap(at, pit) / 1000;
    let Some((side, own)) = call::controlled_brain() else {
        return;
    };
    let Some(team) = sim.get_player(controlled).map(|p| p.team()) else {
        return;
    };
    let athletes: Vec<Athlete> = (0..5u8)
        .filter_map(|index| {
            let (_, player) = call::teammate(index)?;
            let champion = sim.get_player(player)?.champion()?;
            let (hp, max) = champion.hp();
            Some(Athlete {
                index,
                me: index == own,
                hp: if champion.is_alive() {
                    hp as u64 * 100 / (max as u64).max(1)
                } else {
                    0
                },
                gap: gap(champion.pos()),
                play: noted(side, index),
            })
        })
        .collect();
    // The enemies the team sees in the pit's area.
    let enemies = (0..sim.player_count())
        .filter_map(|i| sim.player_at(i))
        .filter(|p| p.team() != team)
        .filter_map(|p| p.champion())
        .filter(|c| {
            c.is_alive()
                && sim.is_visible(team, c.id())
                && gap(c.pos()) <= super::walk::ENEMY_NEAR / 1000
        })
        .count();
    // The monster's health, by the entity the pits last saw.
    static LAST_HP: Mutex<(u64, u64)> = Mutex::new((0, 0));
    let monster = places::monster_of(1 - k).and_then(|id| {
        let unit = (0..sim.entity_count())
            .filter_map(|i| sim.entity_at(i))
            .find(|e| e.id() == id)?;
        let (hp, max) = unit.hp();
        let hp = if unit.is_alive() {
            hp as u64 * 100 / (max as u64).max(1)
        } else {
            0
        };
        let mut last = LAST_HP.lock().ok()?;
        let lost = if last.0 == id as u64 {
            last.1.saturating_sub(hp)
        } else {
            0
        };
        *last = (id as u64, hp);
        Some(Monster { hp, lost })
    });
    logger.write(&line(
        raw >> 2,
        // The ping itself was up to a second before.
        (
            (start as u64).saturating_sub(super::SECOND as u64),
            tick as u64,
        ),
        places::is_place(1 - k),
        monster,
        enemies,
        &athletes,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_line_says_what_each_athlete_does_about_the_play() {
        let hunt = Play {
            plan: 12,
            phase: Some(3),
            arrive: 660,
            deadline: 900,
            stop: (0, 0),
            dpt: 0,
        };
        let a = Athlete {
            index: 3,
            me: false,
            hp: 80,
            gap: 340,
            play: Some(hunt),
        };
        let lane = Athlete {
            index: 2,
            me: true,
            play: Some(Play {
                plan: 3,
                phase: None,
                stop: (620, 3),
                ..hunt
            }),
            ..a
        };
        let unseen = Athlete {
            index: 0,
            play: None,
            ..a
        };
        let hp = Some(Monster { hp: 64, lost: 5 });
        assert_eq!(
            line(7, (600, 720), true, hp, 3, &[unseen, lane, a]),
            "PING watch n=7 t=720 up=1 monster=64%-5 dpt=0 enemies=3 | 0 hp=80 d=340 play=? | 2(you) hp=80 d=340 plan=3 play=none stop=3@620 | 3 hp=80 d=340 plan=12 play=hunt arrive=-1.0 deadline=+3.0"
        );
        assert!(line(7, (600, 720), false, None, 0, &[unseen])
            .starts_with("PING watch n=7 t=720 up=0 enemies=0 |"));
        // A stop from before the watch is not its news.
        assert!(!athlete_text(lane, 621, 720).contains("stop"));
    }
    #[test]
    fn a_watch_names_its_monster_and_forgets_the_last_ones_plays() {
        // One test owns the statics.
        assert_eq!(watched(), None);
        let p = Play {
            plan: 3,
            phase: Some(1),
            ..Play::default()
        };
        note(1, 4, p);
        assert_eq!(noted(1, 4), Some(p));
        note(2, 0, p); // no such brain
        start(9, 1);
        assert_eq!(watched(), Some(1));
        assert_eq!(noted(1, 4), None);
        start(10, 0);
        assert_eq!(watched(), Some(0));
        WATCH.store(0, Ordering::Release);
    }
}
