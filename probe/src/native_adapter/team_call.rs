//! The team call (1.7.3-dev6), the pure half: a Take ping at a pit makes the
//! team's own objective call, the one an AI teammate makes when he says
//! "let's take Morgard". docs/investigation-morgard-call.md has the reading.
//!
//! In the game one teammate decides for the team (the publisher). When his
//! team has nothing more urgent, his commit tries Morgard, then Serpen; a
//! commit writes the team's record, the arrival and give-up times and his
//! own hunt plan, the others copy it, and the game's own play does the rest
//! (gathering, the chat lines, fighting or leaving). During a Take window
//! the hook half (`windows/team_call.rs`) changes the answers of a few calls
//! inside that commit, on the pinged side's publisher only:
//! - **Take Morgard:** the two calls that would try Serpen instead are not
//!   run; inside the direct Morgard hunt the enemy count answers 0, the
//!   threat check "no" and the final strength check "yes" (refusals 9, 10
//!   and 11), and the Serpen-or-push rule "yes" (refusal 3, 1.7.5: Serpen
//!   while a team holds the Morgard buff). Kept: the monster absent (1, 7),
//!   "too late" (4), the lock after a failed play (5), fewer than 3
//!   teammates in reach within 20 s (6).
//! - **Take Serpen:** the direct Morgard hunt is not run, and the direct
//!   Serpen hunt is answered the same way.
//!
//! Once the pinged monster is committed the window stops steering: the
//! game's own play, and its own give-up rules, decide everything after,
//! except one until the window ends:
//! - **The hold** (1.7.13-dev2): a running hunt asks the strength check
//!   again at every decision and is called off when it (and a second check)
//!   say no, stop code 2. The window holds that answer at "yes" for the
//!   pinged monster on the pinged side, so a call does not turn round right
//!   after it was agreed (seen in game 2026-12-01, the log: called off 2.3 s
//!   after the commit). The game's other ends of a play stay.
//!
//! The ping's rows (1.7.11-dev2): waiting, accepted once the pinged monster
//! commits, declined at once only on a refusal that does not clear by
//! itself ([`final_refusal`]), else when the window ends without a commit.
//! Superseded 2026-11-29: 1.7.3-dev7 declined on any refusal in the window,
//! so one that cleared seconds later showed "no", then "on it".
//!
//! **Before a spawn** (1.7.11-dev3, read from the code on 0.7.4,
//! 2026-11-29): the game never commits to a monster before it is up. A
//! Take on a pit whose monster spawns within the gate
//! (`pings::places::PIT_GATE_SECS`) lasts until [`WINDOW_TICKS`] after the
//! spawn, so the commit is answered there as for a monster already up.
//! Superseded 2026-11-29: dev2 also wrote the game's own Setup record
//! ("prepare"); a Setup counts as a running play, so the commit was never
//! asked again and the team stayed in Setup (seen in game, the author:
//! "they waited for 20s and refused"); removed at the author's word.
//!
//! **Already on it** (1.7.11-dev3): when a brain on the pinged side already
//! holds the pinged monster as its objective ([`plays`]), or its record of
//! the team's play is live, the rows read accepted at once: while a play
//! runs the commit is not asked. Only a play being gathered or hunted
//! counts (Assemble, Hunt; 1.7.13-dev1): a Setup only stands by, so its
//! rows wait.
//!
//! Threads: the client writes [`WINDOW`] at a Take ping ([`ping`]) and at a
//! released control or a Defend ([`stop`]); the hooks load it first, with
//! no lock. The ping's answer ([`answers`]) is a small lock-free ring the
//! worker writes. The worker's log state ([`Memo`]) lives on the viewed
//! match's worker thread only.
use crate::native_adapter::ping_orders::Status;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// One game version's sites and offsets (`TEAM_CALL` in its `signals.rs`;
/// `None` where the call is not built). Each `*_site` is a `call rel32`
/// with its expected `*_bytes`; `*` is the called function and
/// `*_prologue` its opening bytes.
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct TeamCall {
    /// Body 2's two calls of the commit: seven arguments, the team plan
    /// first and the player state third; true (`al`) when it committed.
    pub commit_sites: [usize; 2],
    pub commit_bytes: [[u8; 5]; 2],
    pub commit: usize,
    pub commit_prologue: &'static [u8],
    /// The commit's direct Morgard hunt after its loop (twelve arguments;
    /// true commits).
    pub hunt_site: usize,
    pub hunt_bytes: [u8; 5],
    pub hunt: usize,
    pub hunt_prologue: &'static [u8],
    /// The two calls of the same direct hunt for Serpen: the Morgard pass's
    /// detour, and the one after the Morgard hunt.
    pub detour_site: usize,
    pub detour_bytes: [u8; 5],
    pub serpen_hunt_site: usize,
    pub serpen_hunt_bytes: [u8; 5],
    /// Inside the direct hunt: the enemy count (four arguments; refusal 9
    /// over 2), the threat check (five; refusal 10 when true) and the final
    /// strength check (six; refusal 11 when false).
    pub enemies_site: usize,
    pub enemies_bytes: [u8; 5],
    pub enemies: usize,
    pub enemies_prologue: &'static [u8],
    pub threat_site: usize,
    pub threat_bytes: [u8; 5],
    pub threat: usize,
    pub threat_prologue: &'static [u8],
    pub strength_site: usize,
    pub strength_bytes: [u8; 5],
    pub strength: usize,
    pub strength_prologue: &'static [u8],
    /// Inside the direct hunt, before the record checks: the Serpen-or-push
    /// rule (four arguments in registers; refusal 3 when false, 1.7.5).
    pub rule_site: usize,
    pub rule_bytes: [u8; 5],
    pub rule: usize,
    pub rule_prologue: &'static [u8],
    /// Team plan offsets, read through the commit's first argument: the
    /// record's None byte (2 = no play) by monster, and the direct hunt's
    /// answer record (the tick, then the reason code and two detail bytes
    /// at + 8) by monster.
    pub record_none: usize,
    pub record_stride: usize,
    pub answer: usize,
    pub answer_stride: usize,
    /// The record's phase by monster (1 Setup, 2 Assemble, 3 Hunt), the
    /// play's common arrival and its deadline (ticks, by 8), and the last
    /// stop of a play for it (the tick, the game's code at + 8, by 0x10).
    pub record_phase: usize,
    pub arrive: usize,
    pub deadline: usize,
    pub stop: usize,
    /// The damage a tick predicted on the monster (`obj_pred_dpt`, by 8; 0
    /// none): the "too late" refusal reads it.
    pub pred_dpt: usize,
    /// Body 1's call of the strength check while a hunt runs (k second, the
    /// player state fourth). Up to 0.7.4 the same function as `strength`;
    /// 0.8.0 calls the strength check through a one-argument closure at
    /// `strength_site`, so `hold` names the six-argument check itself.
    pub hold_site: usize,
    pub hold_bytes: [u8; 5],
    pub hold: usize,
    pub hold_prologue: &'static [u8],
}

// ---- The window word ----

const ACTIVE: u64 = 1 << 63;
const ENDED: u64 = 1 << 62;
const COMMITTED: u64 = 1 << 61;
const MORGARD: u64 = 1 << 58;
const SIDE_SHIFT: u32 = 56;
const SIDE_UNSET: u64 = 3;
const SERIAL: u64 = (1 << 48) - 1;

/// The Take window: the ping's serial, the pit (k: Serpen 0, Morgard 1),
/// the pinged side once the worker resolved it, whether the client ended
/// it, and whether the pinged monster is committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    pub serial: u64,
    pub k: u8,
    pub side: Option<u8>,
    pub ended: bool,
    pub committed: bool,
}
pub(crate) fn encode(w: Window) -> u64 {
    let side = w.side.map_or(SIDE_UNSET, |s| u64::from(s & 1));
    ACTIVE
        | if w.ended { ENDED } else { 0 }
        | if w.committed { COMMITTED } else { 0 }
        | if w.k == 1 { MORGARD } else { 0 }
        | side << SIDE_SHIFT
        | (w.serial & SERIAL)
}
pub(crate) fn decode(raw: u64) -> Option<Window> {
    (raw & ACTIVE != 0).then(|| {
        let side = (raw >> SIDE_SHIFT) & 3;
        Window {
            serial: raw & SERIAL,
            k: u8::from(raw & MORGARD != 0),
            side: (side != SIDE_UNSET).then_some(side as u8),
            ended: raw & ENDED != 0,
            committed: raw & COMMITTED != 0,
        }
    })
}
/// The window word (0: none).
pub(crate) static WINDOW: AtomicU64 = AtomicU64::new(0);
/// The hooks are in (this game version has a table and they patched):
/// only then does a Take ping open a window.
pub(crate) static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Client: a Take ping at pit `k` (Serpen 0, Morgard 1) opens a window
/// (replacing any). False when the hooks are not in: the caller then takes
/// the pit the older way (the team strategy and the walk).
pub fn ping(serial: u64, k: u8) -> bool {
    if !INSTALLED.load(Ordering::Acquire) {
        return false;
    }
    let w = Window {
        serial,
        k: u8::from(k == 1),
        side: None,
        ended: false,
        committed: false,
    };
    set_answer(serial, Answer::Pending);
    // The window it replaces is settled here too: the worker may not have
    // seen it.
    if let Some(old) = decode(WINDOW.swap(encode(w), Ordering::AcqRel)) {
        if old.serial != serial {
            settle(old.serial);
        }
    }
    true
}
/// Client: the window ends (control released, a Defend at a pit).
pub fn stop() {
    let _ = WINDOW.fetch_update(Ordering::AcqRel, Ordering::Acquire, |raw| {
        decode(raw).map(|w| encode(Window { ended: true, ..w }))
    });
}
/// Client: a Retreat at pit `k` ends its window; the other pit's stays.
pub fn stop_at(k: u8) {
    if decode(WINDOW.load(Ordering::Acquire)).is_some_and(|w| w.k == k) {
        stop();
    }
}
/// For the hooks: the window while it steers (open, its side resolved, its
/// monster not committed yet). One atomic load.
pub(crate) fn steering() -> Option<Window> {
    decode(WINDOW.load(Ordering::Acquire)).filter(|w| !w.ended && !w.committed && w.side.is_some())
}
/// For the hold: the window while it lasts (open, its side resolved), for
/// monster `k`, committed or not. One atomic load.
pub(crate) fn holding(k: usize) -> Option<Window> {
    decode(WINDOW.load(Ordering::Acquire))
        .filter(|w| !w.ended && w.side.is_some() && usize::from(w.k) == k)
}
/// Worker: the side of window `w` (read as `raw`), unless the client
/// changed the word meanwhile.
pub(crate) fn set_side(raw: u64, w: Window, side: u8) {
    let new = encode(Window {
        side: Some(side),
        ..w
    });
    let _ = WINDOW.compare_exchange(raw, new, Ordering::AcqRel, Ordering::Acquire);
}
/// Worker: window `serial`'s monster is committed; it stops steering.
pub(crate) fn mark_committed(serial: u64) {
    let _ = WINDOW.fetch_update(Ordering::AcqRel, Ordering::Acquire, |raw| {
        decode(raw).filter(|w| w.serial == serial).map(|w| {
            encode(Window {
                committed: true,
                ..w
            })
        })
    });
    set_answer(serial, Answer::Committed);
}
/// Worker: the window is over (unless the client opened another).
pub(crate) fn clear(raw: u64) {
    let _ = WINDOW.compare_exchange(raw, 0, Ordering::AcqRel, Ordering::Acquire);
}

// ---- The ping's answer ----

/// What a Take ping's rows show: waiting, the team committed, or the
/// window ended without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Pending = 1,
    Committed = 2,
    Refused = 3,
}
const KEPT: usize = 8;
/// The last answers, `serial << 2 | answer` in slot `serial % KEPT`.
static ANSWERS: [AtomicU64; KEPT] = [const { AtomicU64::new(0) }; KEPT];
pub(crate) fn set_answer(serial: u64, a: Answer) {
    let slot = &ANSWERS[(serial % KEPT as u64) as usize];
    slot.store((serial << 2) | a as u64, Ordering::Release);
}
/// Worker: a window ended; still waiting means refused.
pub(crate) fn settle(serial: u64) {
    let slot = &ANSWERS[(serial % KEPT as u64) as usize];
    let pending = (serial << 2) | Answer::Pending as u64;
    let refused = (serial << 2) | Answer::Refused as u64;
    let _ = slot.compare_exchange(pending, refused, Ordering::AcqRel, Ordering::Acquire);
}
/// Client: ping `serial`'s rows, one per teammate in `to` (the team's
/// answer: one commit is everyone's).
pub fn answers(serial: u64, to: [bool; 5]) -> [Option<Status>; 5] {
    let raw = ANSWERS[(serial % KEPT as u64) as usize].load(Ordering::Acquire);
    let status = match (raw >> 2 == serial).then_some(raw & 3) {
        Some(1) => Status::Pending,
        Some(2) => Status::Accepted,
        _ => Status::Declined,
    };
    std::array::from_fn(|i| to[i].then_some(status))
}

// ---- The log ----

fn pit(k: u8) -> &'static str {
    if k == 1 {
        "morgard"
    } else {
        "serpen"
    }
}
/// The game's own answers a commit call met, before the window changed
/// them (None: not asked).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Own {
    pub enemies: Option<u32>,
    pub threat: Option<bool>,
    pub strength: Option<bool>,
    pub rule: Option<bool>,
}
impl Own {
    fn text(self) -> String {
        let flag = |v: Option<bool>| v.map_or("-".to_owned(), |b| u8::from(b).to_string());
        format!(
            "own_enemies={} own_threat={} own_strength={} own_rule={}",
            self.enemies.map_or("-".to_owned(), |e| e.to_string()),
            flag(self.threat),
            flag(self.strength),
            flag(self.rule)
        )
    }
}
/// Why a window ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// Its 20 s passed.
    Time,
    /// The client ended it (control released, a Defend).
    Stop,
    /// A newer Take.
    Replaced,
    /// A new match (the tick went back).
    Match,
}
impl End {
    fn text(self) -> &'static str {
        match self {
            End::Time => "time",
            End::Stop => "stop",
            End::Replaced => "replaced",
            End::Match => "match",
        }
    }
}
/// The window's length in ticks (after the spawn, for a monster not up):
/// 10 s (1.7.11-dev4, the author: "20s are too long for an answer").
/// Superseded 2026-11-29: 20 s, a team strategy call's window.
pub(crate) const WINDOW_TICKS: u64 = 10 * crate::pings::SECOND as u64;
/// A direct hunt refusal that does not clear by itself within a window, so
/// the rows read declined at once: 2 (the early Serpen rule, which the ping
/// lifts, so only when that write failed), 5 (the lock after a failed play,
/// until the numbers swing), 7 (the monster's unit not found). Others clear
/// by themselves: 1 not up, 4 too late, 6 fewer than 3 teammates in reach,
/// 13 the publisher's hesitation roll ("not now"; on 0.7.4 read from the
/// code 2026-11-29, the commit's only code-13 store; superseded: "Serpen,
/// no direct hunt committed").
pub(crate) fn final_refusal(code: u8) -> bool {
    matches!(code, 2 | 5 | 7)
}
/// The worker's log state for one window.
#[derive(Clone, Debug)]
pub(crate) struct Memo {
    pub serial: u64,
    pub k: u8,
    pub side: u8,
    pub start: u64,
    /// The ticks until the pinged monster spawns at the window's start (0
    /// when up): the window lasts until [`WINDOW_TICKS`] after the spawn.
    pub spawn_in: u64,
    /// The brains (side * 5 + index) whose view of the team's play was
    /// logged in this window (1.7.11-dev4 diagnostic).
    pub seen: u16,
    /// The direct hunt's last reason code for the pinged monster, and how
    /// many commit calls the window answered.
    last: Option<(u8, u8, u8)>,
    calls: u32,
    committed: Option<u64>,
    /// The strength answers the hold changed.
    held: u32,
}
impl Memo {
    pub(crate) fn new(w: Window, side: u8, start: u64, spawn_in: u64) -> Self {
        Self {
            serial: w.serial,
            k: w.k,
            side,
            start,
            spawn_in,
            seen: 0,
            last: None,
            calls: 0,
            committed: None,
            held: 0,
        }
    }
    /// The tick the window ends.
    pub(crate) fn until(&self) -> u64 {
        self.start + self.spawn_in + WINDOW_TICKS
    }
    pub(crate) fn start_line(&self) -> String {
        format!(
            "PING call window start n={} pit={} team={} t={} spawn_in={}",
            self.serial,
            pit(self.k),
            self.side,
            self.start,
            self.spawn_in
        )
    }
    /// A refused commit call: a line when the direct hunt's reason for the
    /// pinged monster (code, two details) changed.
    pub(crate) fn refused(
        &mut self,
        brain: u8,
        why: (u8, u8, u8),
        own: Own,
        tick: u64,
    ) -> Option<String> {
        self.calls += 1;
        if self.last == Some(why) {
            return None;
        }
        self.last = Some(why);
        Some(format!(
            "PING call n={} team={} brain={brain} t={tick} refused why={}/{}/{} {}",
            self.serial,
            self.side,
            why.0,
            why.1,
            why.2,
            own.text()
        ))
    }
    /// The team already plays the pinged monster (1.7.11-dev3): a teammate's
    /// objective or the team's record is it, in phase `phase` (2 Assemble, 3
    /// Hunt).
    pub(crate) fn already(&mut self, brain: u8, phase: u8, tick: u64) -> String {
        self.committed = Some(tick);
        format!(
            "PING call n={} team={} brain={brain} t={tick} already pit={} phase={phase} (the team's own play)",
            self.serial,
            self.side,
            pit(self.k)
        )
    }
    /// The pinged monster committed.
    pub(crate) fn committed(&mut self, brain: u8, own: Own, tick: u64) -> String {
        self.calls += 1;
        self.committed = Some(tick);
        format!(
            "PING call n={} team={} brain={brain} t={tick} committed pit={} {}",
            self.serial,
            self.side,
            pit(self.k),
            own.text()
        )
    }
    /// The hold changed the running hunt's strength answer; a line at the
    /// first.
    pub(crate) fn held(&mut self, brain: u8, tick: u64) -> Option<String> {
        self.held += 1;
        (self.held == 1).then(|| {
            format!(
                "PING call n={} team={} brain={brain} t={tick} held pit={} (the game would call it off)",
                self.serial,
                self.side,
                pit(self.k)
            )
        })
    }
    pub(crate) fn end(&self, why: End, tick: u64) -> String {
        format!(
            "PING call window end n={} why={} ticks={} calls={} held={} result={}",
            self.serial,
            why.text(),
            tick.saturating_sub(self.start),
            self.calls,
            self.held,
            match (self.committed, self.last) {
                (Some(t), _) => format!("committed@{t}"),
                (None, Some((code, a, b))) => format!("refused why={code}/{a}/{b}"),
                (None, None) => "not asked".to_owned(),
            }
        )
    }
}
/// A teammate's objective (tag, phase) is the team's own play for monster
/// `k` (Serpen 0, Morgard 1), so the ping's rows read accepted
/// (1.7.11-dev3): the tag is `k xor 1` (Morgard 0, Serpen 1, read from the
/// code on 0.7.4, 2026-11-29: the record player writes {k xor 1, phase,
/// battle}) and the phase 2 Assemble or 3 Hunt. Superseded 2026-12-01: 1
/// Setup too (a play that only stands by).
pub(crate) fn plays(k: u8, tag: u8, phase: u8) -> bool {
    tag == (k ^ 1) && matches!(phase, 2 | 3)
}
/// What one brain shows of the team's play for the pinged monster, at its
/// first step in a window (1.7.11-dev4): its objective (tag, phase), the
/// team's play record's None byte for the monster (2: no record), the
/// record's phase and its big plan's raw tag (logged only: its numbering on 0.7.4 is not read).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct View {
    pub side: u8,
    pub index: u8,
    pub objective: (u8, u8),
    pub record_none: u8,
    pub phase: u8,
    pub plan: Option<u64>,
}
impl View {
    /// The team already plays monster `k`: the objective ([`plays`]) or a
    /// live play record for it, being gathered or hunted.
    pub(crate) fn plays(&self, k: u8) -> bool {
        plays(k, self.objective.0, self.objective.1)
            || (self.record_none != 2 && matches!(self.phase, 2 | 3))
    }
}
impl Memo {
    /// A brain's view, logged once per brain and window.
    pub(crate) fn view_line(&mut self, v: View, tick: u64) -> Option<String> {
        let bit = 1u16 << (usize::from(v.side.min(1)) * 5 + usize::from(v.index.min(4)));
        if self.seen & bit != 0 {
            return None;
        }
        self.seen |= bit;
        Some(format!(
            "PING view n={} t={tick} side={} index={} objective={:#04x}/{} record_none={} phase={} plan={} plays={}",
            self.serial,
            v.side,
            v.index,
            v.objective.0,
            v.objective.1,
            v.record_none,
            v.phase,
            v.plan.map_or("-".to_owned(), |p| p.to_string()),
            u8::from(v.plays(self.k))
        ))
    }
}
/// Whether the window is over (and why), from the word and its memo.
pub(crate) fn over(memo: &Memo, w: Option<Window>, tick: u64) -> Option<End> {
    match w {
        None => Some(End::Stop),
        Some(w) if w.serial != memo.serial => Some(End::Replaced),
        Some(w) if w.ended => Some(End::Stop),
        Some(_) if tick < memo.start => Some(End::Match),
        Some(_) if tick >= memo.until() => Some(End::Time),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn window(serial: u64, k: u8) -> Window {
        Window {
            serial,
            k,
            side: None,
            ended: false,
            committed: false,
        }
    }
    #[test]
    fn the_window_word_round_trips() {
        for w in [
            window(1, 0),
            window(SERIAL, 1),
            Window {
                side: Some(1),
                ended: true,
                ..window(77, 1)
            },
            Window {
                side: Some(0),
                committed: true,
                ..window(5, 0)
            },
        ] {
            assert_eq!(decode(encode(w)), Some(w));
        }
        assert_eq!(decode(0), None);
    }
    #[test]
    fn a_refusal_logs_on_a_new_reason_and_the_end_names_the_result() {
        let mut m = Memo::new(window(9, 1), 0, 100, 0);
        assert_eq!(
            m.start_line(),
            "PING call window start n=9 pit=morgard team=0 t=100 spawn_in=0"
        );
        let own = Own {
            enemies: Some(1),
            threat: Some(true),
            strength: None,
            rule: Some(false),
        };
        assert_eq!(
            m.refused(2, (6, 2, 4), own, 110).as_deref(),
            Some("PING call n=9 team=0 brain=2 t=110 refused why=6/2/4 own_enemies=1 own_threat=1 own_strength=- own_rule=0")
        );
        assert_eq!(m.refused(2, (6, 2, 4), own, 111), None);
        assert_eq!(
            m.end(End::Time, 1300),
            "PING call window end n=9 why=time ticks=1200 calls=2 held=0 result=refused why=6/2/4"
        );
        let line = m.committed(2, Own::default(), 120);
        assert!(line.ends_with(
            "committed pit=morgard own_enemies=- own_threat=- own_strength=- own_rule=-"
        ));
        assert!(m
            .end(End::Stop, 130)
            .ends_with("calls=3 held=0 result=committed@120"));
        assert_eq!(
            m.held(1, 125).as_deref(),
            Some(
                "PING call n=9 team=0 brain=1 t=125 held pit=morgard (the game would call it off)"
            )
        );
        assert_eq!(m.held(1, 126), None, "once a window");
        assert!(m.end(End::Time, 130).contains(" held=2 "));
        let quiet = Memo::new(window(3, 0), 1, 0, 0);
        assert!(quiet
            .end(End::Replaced, 5)
            .ends_with("calls=0 held=0 result=not asked"));
    }
    #[test]
    fn a_window_ends_by_time_word_or_match() {
        let w = window(8, 1);
        let m = Memo::new(w, 0, 1000, 0);
        assert_eq!(over(&m, Some(w), 1000), None);
        assert_eq!(over(&m, Some(w), 1000 + WINDOW_TICKS), Some(End::Time));
        assert_eq!(over(&m, Some(w), 999), Some(End::Match));
        assert_eq!(over(&m, Some(window(9, 1)), 1001), Some(End::Replaced));
        assert_eq!(
            over(&m, Some(Window { ended: true, ..w }), 1001),
            Some(End::Stop)
        );
        assert_eq!(over(&m, None, 1001), Some(End::Stop));
        assert_eq!(WINDOW_TICKS, 600);
        // Prepare: a monster 600 ticks from spawning keeps the window
        // until 20 s after the spawn.
        let early = Memo::new(w, 0, 1000, 600);
        assert_eq!(over(&early, Some(w), 1000 + WINDOW_TICKS), None);
        assert_eq!(over(&early, Some(w), 1600 + WINDOW_TICKS), Some(End::Time));
    }
    #[test]
    fn the_teams_own_play_for_the_pinged_monster_reads_on_it() {
        // Serpen (k 0) is objective tag 1; Morgard (k 1) tag 0.
        assert!(plays(0, 1, 2));
        assert!(!plays(0, 1, 1), "Setup only stands by");
        assert!(plays(1, 0, 3));
        assert!(!plays(0, 0, 3), "the other monster");
        assert!(!plays(0, 1, 0), "no phase");
        assert!(!plays(1, 0xff, 1), "no objective");
        let mut m = Memo::new(window(4, 0), 1, 50, 0);
        assert_eq!(
            m.already(2, 3, 60),
            "PING call n=4 team=1 brain=2 t=60 already pit=serpen phase=3 (the team's own play)"
        );
        assert!(m.end(End::Time, 70).ends_with("result=committed@60"));
    }
    #[test]
    fn a_brains_view_reads_on_it_from_its_objective_or_a_live_record_and_logs_once() {
        let v = View {
            side: 1,
            index: 2,
            objective: (0xff, 0),
            record_none: 2,
            phase: 3,
            plan: Some(12),
        };
        assert!(!v.plays(0));
        let live = View {
            record_none: 0,
            ..v
        };
        assert!(live.plays(0), "a live record");
        assert!(!View { phase: 1, ..live }.plays(0), "a Setup");
        assert!(
            View {
                objective: (1, 3),
                ..v
            }
            .plays(0),
            "Serpen hunt"
        );
        let mut m = Memo::new(window(7, 0), 1, 10, 0);
        assert_eq!(
            m.view_line(v, 11).as_deref(),
            Some("PING view n=7 t=11 side=1 index=2 objective=0xff/0 record_none=2 phase=3 plan=12 plays=0")
        );
        assert_eq!(m.view_line(v, 12), None, "once per brain");
        assert!(m.view_line(View { index: 3, ..v }, 12).is_some());
    }
    #[test]
    fn only_refusals_that_do_not_clear_by_themselves_are_final() {
        for code in [2, 5, 7] {
            assert!(final_refusal(code), "{code}");
        }
        for code in [1, 3, 4, 6, 9, 10, 11, 13] {
            assert!(!final_refusal(code), "{code}");
        }
    }
    #[test]
    fn the_client_opens_only_once_installed_and_the_answer_follows_the_window() {
        // One test owns the statics.
        WINDOW.store(0, Ordering::Release);
        INSTALLED.store(false, Ordering::Release);
        assert!(!ping(5, 1), "not installed: the older way");
        assert_eq!(WINDOW.load(Ordering::Acquire), 0);
        INSTALLED.store(true, Ordering::Release);
        assert!(ping(5, 1));
        let to = [true, false, true, false, false];
        assert_eq!(
            answers(5, to),
            [
                Some(Status::Pending),
                None,
                Some(Status::Pending),
                None,
                None
            ]
        );
        let raw = WINDOW.load(Ordering::Acquire);
        assert_eq!(steering(), None, "side not resolved yet");
        assert_eq!(holding(1), None);
        set_side(raw, window(5, 1), 1);
        assert_eq!(steering().map(|w| (w.k, w.side)), Some((1, Some(1))));
        mark_committed(5);
        assert_eq!(steering(), None, "committed: no more steering");
        assert!(holding(1).is_some(), "the hold lasts as the window does");
        assert_eq!(holding(0), None, "the other monster");
        assert_eq!(answers(5, to)[0], Some(Status::Accepted));
        settle(5);
        assert_eq!(
            answers(5, to)[0],
            Some(Status::Accepted),
            "settle keeps a commit"
        );
        // A window that ends without a commit reads refused; so does one a
        // newer Take replaced before the worker saw it.
        assert!(ping(6, 0));
        settle(6);
        assert_eq!(answers(6, to)[2], Some(Status::Declined));
        assert!(ping(7, 1));
        assert!(ping(8, 1));
        assert_eq!(answers(7, to)[0], Some(Status::Declined));
        assert_eq!(answers(8, to)[0], Some(Status::Pending));
        // A refusal in the window reads declined at once; a later commit
        // still turns it to accepted, and the end keeps either.
        set_answer(8, Answer::Refused);
        assert_eq!(answers(8, to)[0], Some(Status::Declined));
        mark_committed(8);
        settle(8);
        assert_eq!(answers(8, to)[0], Some(Status::Accepted));
        // An old serial whose slot was reused reads declined.
        assert!(ping(6 + KEPT as u64, 0));
        assert_eq!(answers(6, to)[0], Some(Status::Declined));
        let raw = WINDOW.load(Ordering::Acquire);
        set_side(raw, decode(raw).unwrap(), 0);
        stop_at(1);
        assert!(holding(0).is_some(), "a Retreat at the other pit");
        stop_at(0);
        assert!(decode(WINDOW.load(Ordering::Acquire)).is_some_and(|w| w.ended));
        assert_eq!(holding(0), None, "ended by the client");
        clear(WINDOW.load(Ordering::Acquire));
        assert_eq!(WINDOW.load(Ordering::Acquire), 0);
        INSTALLED.store(false, Ordering::Release);
    }
}
