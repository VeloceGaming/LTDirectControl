//! Game 0.8.0 Beta 1 (Steam beta branch, build 27076465, 2026-12-02),
//! drafted from 0.7.4 by tools/draft_version.py with a function map seeded
//! by panic locations, then reviewed by hand family by family
//! (docs/migration-0.8.0.md). `usize::MAX - n` marks an address not
//! carried and REVIEW a value not yet confirmed: both only in families
//! `ENABLED` leaves off (the verifier refuses either in one that is on).
//!
//!
//! Game 0.7.4 (its Steam update of 2026-11-25), carried from 0.7.3 by
//! tools/draft_version.py, a function map seeded by panic locations, and by
//! hand (docs/migration-0.7.4.md, 1.7.6-dev3): every family, each value read
//! again from the 0.7.4 executable. The explanations below were carried with
//! the values; addresses they name in the text may be an older version's.
//!
//! Game 0.7.3 (its Steam update of 2026-11-18), carried from 0.7.2 by
//! tools/draft_version.py, a function map seeded by panic locations, and by
//! hand (docs/migration-0.7.3.md, 1.7.5-dev6): every family, each value read
//! again from the 0.7.3 executable. The explanations below were carried with
//! the values; addresses they name in the text may be an older version's.
//!
//! Game 0.7.2 (Steam update of 2026-11-12): the signal family `SIGNALS`
//! (the ping orders, the team call and the signal probe in research builds),
//! carried from 0.7.1 on 2026-11-14 (docs/migration-0.7.2.md section 5):
//! every value read again from the 0.7.2 executable and checked by the
//! verifier against the `SIGNAL_*` and `CALL_*` anchors in
//! tools/native_profiles/0.8.0b1.json.
//!
//! The explanations below were written for 0.7.0 and 0.7.1 and carried with
//! the values: the addresses and offsets they name in the text are those
//! versions'. What 0.7.2 changed is in docs/migration-0.7.2.md section 5:
//! the simulation's fields were reordered (the AI environment moved from its
//! start to `SIGNAL_SIM_ENV`; the world tick and the units table moved), the
//! brain grew (its fields moved), the team plan starts at brain + 0x100, and
//! the AI environment's kind-0 object grew.

/// The AI environment inside the simulation: a trait object, data pointer
/// then vtable (`mov rcx, [sim + 0x380]; mov rax, [sim + 0x388]; call
/// [rax + 0x40]` in the receive handler's cases; at the simulation's start
/// on 0.7.1).
pub(crate) const SIGNAL_SIM_ENV: usize = 0x380;

/// The per-player AI step's call to the broadcast.
pub(crate) const SIGNAL_SITE: usize = 0x10b406f;
pub(crate) const SIGNAL_BYTES: [u8; 5] = [0xe8, 0x8c, 0xf5, 0xff, 0xff];
/// The broadcast itself, and its opening bytes.
pub(crate) const SIGNAL_ORIGINAL: usize = 0x10b3600;
pub(crate) const SIGNAL_PROLOGUE: [u8; 19] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0x88,
    0x01, 0x00, 0x00,
];
/// The first argument's three lists, each a vector {capacity, pointer,
/// length}: queue A (40-byte entries the broadcast appends and the delivery
/// drains), queue B (40-byte entries, also appended by the broadcast) and
/// list C (24-byte entries).
///
/// Superseded 2026-11-03: the first argument is not a team planner but one
/// player's AI brain (its caller `0xf19810` stores that player's next
/// decision tick in it, worked out from the athlete's stats, and the dev4
/// probe saw a different one for each player). Queue A is that player's
/// inbox: the delivery checks every entry against the owner's own state,
/// whatever the entry's index, so the index at +8 is the sender (read from
/// the code; the dev4 note "the receiving teammate" is superseded too).
/// Entry: due tick @0, sender @8, 15 @0xc (the game's delay), tag @0x10,
/// lane @0x11, Mia's missing enemy @0x14, target entity id @0x18 (seen in
/// game).
pub(crate) const SIGNAL_TEAM_QUEUE_A: usize = 0x2648;
pub(crate) const SIGNAL_TEAM_QUEUE_B: usize = 0x2600;
pub(crate) const SIGNAL_TEAM_LIST_C: usize = 0x2618;
/// The player planner state: its index in the team (0..4, a dword) and its
/// side (0 or 1; superseded 2026-11-03: read as an identity until the dev4
/// log showed only 0 and 1, one value per team).
///
/// Superseded 2026-11-03: dev4 and dev5 read the delivery's delay at
/// player + 0x12f8 (a guess, marked so). The delivery reads it from the
/// receiver state instead: `[[receiver + 8] + 0x12f8]` (0xe75c80), which is
/// why the dev4 log showed values such as 528 and 1198509630577458497.
pub(crate) const SIGNAL_PLAYER_INDEX: usize = 0x910;
pub(crate) const SIGNAL_PLAYER_SIDE: usize = 0x880;
/// The receiver state (the step's fifth argument; the delivery's pair at
/// +8): its mode byte (0..8; the gate accepts a call only in some modes,
/// by the sender's slot) and the object holding the delay the delivery adds
/// to a due tick.
pub(crate) const SIGNAL_RECEIVER_MODE: usize = 0x38;
pub(crate) const SIGNAL_RECEIVER_STATE: usize = 0x8;
pub(crate) const SIGNAL_STATE_DELAY: usize = 0x12f8;
/// The simulation's current tick (the broadcast and the delivery compare
/// due ticks with it).
pub(crate) const SIGNAL_WORLD_TICK: usize = 0x390;
/// The player state's owner: his champion's entity id, a u64 (seen in game:
/// the dev6 log, two matches, 2026-11-03, every brain's own champion at
/// +0x8, and the same at +0x8c0; not read from the code). Since 1.7.1-dev7
/// the mapping reads it at every step.
///
/// Superseded 2026-11-03: dev5's scan bounds (`SIGNAL_PLAYER_SCAN`,
/// `SIGNAL_BRAIN_SCAN`) are gone with the scan.
pub(crate) const SIGNAL_PLAYER_ENTITY: usize = 0x8;

/// The brain's call-join counters (the game's CallJoinStats, serialised at
/// 0xf4d660 in this order; incremented in the scene opener 0xe662f0, which
/// has a second caller besides the one hooked below, so these count both):
/// eight u64 from +0x12c0: recv, ignored, in_battle, no_help, too_far,
/// low_hp, bail, join.
pub(crate) const SIGNAL_JOIN_STATS: usize = 0x1540;

// Delivery (1.7.1-dev6), read from the code on 2026-11-03. The delivery
// 0xe75a60 (called from 0xe381b0 and 0xe4dc10) drains the inbox entries
// whose due tick has passed. An entry older than due + delay is late: only
// the queue-B removal runs (site LATE) and it is never heard. Otherwise the
// gate runs (site GATE): it returns at once for the receiver's own call,
// then accepts the call only when the receiver's mode is allowed for the
// sender's slot, then calls the receive handler at one of two sites (HEARD;
// the first also writes a trace record). For Battle and BattleHelp the
// handler opens a scene when the target exists (site SCENE).
//
// Each site is a `call rel32`; the hook calls the original first and
// returns its result unchanged.
//
// Superseded 2026-11-05 (1.7.3-dev1): the hooks at LATE and GATE (the
// research delivery probe) are gone; the text above stays as the
// description of the game's delivery.

/// The two calls of the receive handler 0xe67300(brain, context, ?, player
/// state, pair, sender, &signal, extra).
pub(crate) const SIGNAL_HEARD_SITES: [usize; 2] = [0xfe2845, 0xfe2a0f];
pub(crate) const SIGNAL_HEARD_BYTES: [[u8; 5]; 2] = [
    [0xe8, 0x26, 0x14, 0x00, 0x00],
    [0xe8, 0x5c, 0x12, 0x00, 0x00],
];
pub(crate) const SIGNAL_HEARD_ORIGINAL: usize = 0xfe3c70;
pub(crate) const SIGNAL_HEARD_PROLOGUE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x88,
    0x05, 0x00, 0x00,
];
/// The handler's Battle, BattleHelp and BattleDive cases opening a scene:
/// `call 0xe662f0(brain, context, ?, player state, pair, sender, reason,
/// target, extra)`, reason 1 Battle (0xe673be), 2 BattleHelp (0xe67538), 3
/// BattleDive (0xe674dc), one call for all three. Each case first asks the
/// AI environment its kind (`call [vtable + 0x40]`) and opens nothing in
/// kind 0 (see `SIGNAL_ENV_VTABLES`).
///
/// Superseded 2026-11-03 (1.7.1-dev7): dev6 read reason 3 as Battle and
/// the call before it as a target lookup; the tick stamped at brain +
/// 0xc40 belongs to tag 1 (Mia), not BattleDive.
pub(crate) const SIGNAL_SCENE_SITE: usize = 0xfe3f13;
pub(crate) const SIGNAL_SCENE_BYTES: [u8; 5] = [0xe8, 0xf8, 0xec, 0xff, 0xff];
pub(crate) const SIGNAL_SCENE_ORIGINAL: usize = 0xfe2c10;
pub(crate) const SIGNAL_SCENE_PROLOGUE: [u8; 19] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0xe8,
    0x0b, 0x00, 0x00,
];

/// The AI environment (a trait object at the start of the simulation, the
/// step hook's fourth argument): its vtables by RVA, with the kind method
/// slot 0x40 returns (`signal_fate::ENV_WRAPPER` for the wrapper, whose
/// slot 0x40 forwards to an inner environment `[[sim]] / [[sim] + 8]`). In
/// kind 0 the receive handler opens no scene for a call (read from the
/// code, 2026-11-03; both dev6 matches were kind 0, seen in game).
pub(crate) const SIGNAL_ENV_VTABLES: &[(usize, u8)] = &[
    (0x472f380, u8::MAX),
    (0x483ed80, 0),
    (0x479dc50, 0),
    (0x483f120, 1),
    (0x483f478, 2),
    (0x479d5a0, 2),
];

// The scene call's answer (1.7.1-dev8), read from the code on 2026-11-03:
// what the scene opener 0xe662f0 reads and writes for the probe's
// before-and-after lines around the mod's own call.

/// The mod's mark at inbox entry + 0x14 (signal word + 4), the ASCII bytes
/// "GPTL" (0x4c545047, "LT PinG" read backwards). The mod's choice, not a
/// game value. That word is free for BattleHelp (tag 4), read from the
/// code: only tag 1 (Mia) reads it, in the receive handler (0xe6750b), the
/// compatibility check (0xfcd67e) and the late drop's queue-B match
/// (0xe76149); the gate passes the signal on, and the inbox's other
/// readers are the broadcast, its clone and its drop, which copy or free
/// whole entries.
pub(crate) const SIGNAL_MARK: u32 = 0x4c54_5047;
/// The brain's current scene kind (a u64; read as a dword at 0xe7292d):
/// at most 1 means in battle. In the in-battle branch, for kind 0 with the
/// target within 150 units, the scene opener itself sets it to 1 and its
/// argument (+0x16a8) to the target unit's [+0x5b8] (0xe66566).
pub(crate) const SIGNAL_SCENE_KIND: usize = 0x1bd0;
pub(crate) const SIGNAL_SCENE_ARG: usize = 0x1bd8;
/// The scene block the set-scene function 0xe72740 writes after a join
/// (0xe729ee..0xe72a83): +0x15f0 = 1, the world tick, the target's
/// position (x, y), the distance (milli-units), a byte. It returns before
/// writing when the distance is under 250 units (0x3d091).
pub(crate) const SIGNAL_SCENE_BLOCK: usize = 0x18a0;
pub(crate) const SIGNAL_SCENE_TICK: usize = 0x18e8;
pub(crate) const SIGNAL_SCENE_POS: usize = 0x18f8;
pub(crate) const SIGNAL_SCENE_DIST: usize = 0x1908;
pub(crate) const SIGNAL_SCENE_FLAG: usize = 0x1938;
/// A join pushes an Ok reply onto list C (`SIGNAL_TEAM_LIST_C`, 24-byte
/// entries): tag 9 at +0, a qword 0 at +8 (0xe66f59), then `join` rises.
/// The probe logs the new entry's tag as read (`replyC=`).
/// The simulation's units, two sides of five pointers: the unit of player
/// (side, index) is `[sim + 0x238 + (side * 5 + index) * 8]` (the receive
/// handler's own read at 0xe67387, the scene opener's at 0xe664e5).
pub(crate) const SIGNAL_SIM_UNITS: usize = 0x210;
/// A unit's fields the scene opener judges by (u64 each): position x (y 8
/// bytes on), move speed, max hp and hp (low_hp: hp * 100 / max hp under
/// 50, an unsigned division).
pub(crate) const SIGNAL_UNIT_POS: usize = 0x6e0;
pub(crate) const SIGNAL_UNIT_SPEED: usize = 0x6c0;
pub(crate) const SIGNAL_UNIT_MAX_HP: usize = 0x6a8;
pub(crate) const SIGNAL_UNIT_HP: usize = 0x6f0;

// Per-player levers (1.7.1-dev10), read from the code on 2026-11-03 (see
// docs/investigation-team-ai.md, sections 3, 4 and 6). Three tests ride on
// the step hook above and the inbox write; no new hook site.

/// The team plan inside the brain (TeamPlan, Debug formatter 0xe801a0):
/// the objective setter's first argument is `brain + SIGNAL_TEAM_PLAN`.
pub(crate) const SIGNAL_TEAM_PLAN: usize = 0x100;
/// The objective, 3 bytes (tag, byte 1, byte 2; tag 0xff none): the setter
/// writes them at team plan + 0xd5d (0xec3a5f, 0xec3a69); the HideLine case
/// tests the tag for 0xff (0xe6782d).
pub(crate) const SIGNAL_OBJECTIVE: usize = 0xfe9;
/// The team plan's trace flag (team plan + 0x748): when it is not 0 the
/// setter allocates a trace record (0xec3851); the probe then does not call
/// it.
pub(crate) const SIGNAL_TRACE_ON: usize = 0x908;
/// The objective setter `0xec3820(team plan, objective u24 in edx,
/// &Location)`. With tracing off (0xec3a28..0xec3a7f) it clears side
/// fields by the new tag and writes the 3 bytes, calling nothing; the
/// Location is read only with tracing on. Its first 30 bytes.
pub(crate) const SIGNAL_OBJECTIVE_SETTER: usize = 0x1139670;
pub(crate) const SIGNAL_OBJECTIVE_PROLOGUE: [u8; 30] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0x08, 0x01, 0x00, 0x00, 0x48,
    0x8d, 0xac, 0x24, 0x80, 0x00, 0x00, 0x00, 0x48, 0xc7, 0x85, 0x80, 0x00, 0x00, 0x00,
];
/// The big plan's tag (a u64; raw 0 and 1 Battle, else the variant index +
/// 2) and its first payload word. The same fields as `SIGNAL_SCENE_KIND`
/// and `SIGNAL_SCENE_ARG`: dev8 named them the scene kind (superseded
/// 2026-11-03, investigation-team-ai.md section 11); the dev8 lines keep
/// the old names.
pub(crate) const SIGNAL_BIG_PLAN: usize = 0x1bd0;
pub(crate) const SIGNAL_BIG_PLAN_ARG: usize = 0x1bd8;
/// The brain's believed enemy positions (VisionTrackingState, formatter
/// 0xe7ab30), five entries per field by the enemy player's index (+0x8b0
/// of his player state, 0xecbf86): position (x, y u64, 1000 per unit; 16
/// bytes an entry), last seen and last checked ticks, and the distance.
/// Between the position and the ticks lie the Mia stamps (+0xc40), after
/// the distance the hp ratios (+0xce0): the probe never writes either.
///
/// Read from the code (the vision update 0xec9270, 0xecbfe0..0xecc050):
/// the "distance" is the squared distance, dx * dx + dy * dy over unsigned
/// differences in milli-units, with no square root; 10^12 ((1000 units)^2)
/// stands for an enemy whose unit is missing (0xecc09e). The team-AI
/// document and the dev10 brief call it a distance.
pub(crate) const SIGNAL_VISION_POS: usize = 0xd88;
pub(crate) const SIGNAL_VISION_SEEN: usize = 0xe00;
pub(crate) const SIGNAL_VISION_CHECKED: usize = 0xe28;
pub(crate) const SIGNAL_VISION_DISTANCE: usize = 0xe50;
// The inbox's HideLine (tag 6; tag 7 HideLineToo takes the same case,
// 0xe67353, jump table 0x400feac): after its lane rules, a receiver with
// no objective, in roster slot 0, 2, 3 or 4, told its own lane gets
// Gank(lane) through the setter (0xe67872). Superseded 2026-11-04
// (1.7.1-dev21): `SIGNAL_HIDE_LINE`, which only the research key F5 sent;
// the verifier still checks the case (tag 6), which guards the objective
// and plan offsets.

// 1.7.1-dev12, read from the code on 2026-11-03: two read-only fields for
// the standing request and the plan's lane.

/// The objective handlers' drop reason, one byte at `team_plan + 0xc8`:
/// 0x20 the mode gate (0xeb72d0), 0x21 the Serpen respawn rule (0xeb74ac,
/// the tick at `team_plan + 0xd0`); 0x24 and 0x23 in the Morgard handler
/// (0xeb7831, 0xeb7871), meaning not read. Read only.
pub(crate) const SIGNAL_OBJECTIVE_REASON: usize = 0x1c8;
/// The big plan's lane by its tag, from its Debug formatter 0xe766c0 (jump
/// table 0x4010114 by tag - 2; every payload at `big plan + 8`) and each
/// payload's own formatter: PassiveLine (3) `line` at payload + 0x11c
/// (0x1127729), SinglePlanLine (4) at + 0x19 (0x100b54d), LineGanker (10)
/// at + 0x33 (0x10e7339), AttackNexus (13) at + 8 after its u64 `team`
/// (0x112762c). One byte each, the game's Line enum: its formatters' name
/// tables give 0 Top, 1 Mid, 2 Bottom. Read only.
pub(crate) const SIGNAL_PLAN_LANES: &[(u64, usize)] =
    &[(3, 0x1e35), (4, 0x1bf1), (10, 0x1c8b), (13, 0x1be0)];

// 1.7.1-dev13, read from the code on 2026-11-04: the ping orders' reads
// and calls (docs/investigation-team-ai.md section 14; the handler's cases
// in docs/investigation-ai-signals.md section 4).

/// The tick the drop reason was written, a u64 at `team_plan + 0xd0`, next
/// to the byte (`mov [rcx + 0xd0], rax` at 0xeb74b3 after the 0x21 store;
/// `mov [r13 + 0xd0], rax` at 0xeb72d8 after the 0x20 store, both the world
/// tick). A standing request stops on a permanent reason only when this
/// tick is newer than its own write. Read only.
pub(crate) const SIGNAL_OBJECTIVE_REASON_TICK: usize = 0x1d0;
// Superseded 2026-11-04 (1.7.1-dev17): the inbox's BattleStop (tag 5) and
// Mia (tag 1) calls, inert in kind 0 (their cases end at the environment's
// kind check), and dev15's BattleStop record (brain + 0x890, the research
// key F10) are no longer sent or written; their constants are gone. The
// cases stay anchored in the profile (SIGNAL_MIA_CASE, SIGNAL_STOP_CASE).

// The Mia stamps the inbox's Mia case writes in kinds other than 0
// (`mia_call_ticks`, five u64 by enemy index, `brain + 0xc40 + index * 8`,
// case 0xe6750b). Superseded 2026-11-04 (1.7.1-dev21): `SIGNAL_MIA_STAMPS`,
// which only the research key F9 wrote; the verifier still checks the
// place (between `SIGNAL_VISION_POS` and `SIGNAL_VISION_SEEN`).

// 1.7.1-dev17, read from the code on 2026-11-04: the driven windows
// (docs/investigation-team-ai.md sections 20 to 26; the author's spec
// design/pings-spec-stage1.md section 10.3). Written at the step hook
// above, which runs before the same think's plan update and sub plan
// choice (section 20), each only while the big plan is the variant that
// owns the field.

/// The big plan's tags the windows read (`SIGNAL_BIG_PLAN`): Battle is raw
/// 0 or 1, PassiveLine raw 3 (the plan formatter's case table by tag - 2,
/// section 3; the support rule's `cmp dword [r10 + 0x16a0], 3` at
/// 0xe40b7d).
pub(crate) const SIGNAL_PLAN_BATTLE: [u64; 2] = [0, 1];
pub(crate) const SIGNAL_PLAN_PASSIVE_LINE: u64 = 3;
/// PassiveLine's flags, brain offsets (payload at `SIGNAL_BIG_PLAN_ARG`;
/// formatter 0x1127710). The sub plan choice 0x1105f80 reads `regroup_now`
/// first (`cmp byte [rdx + 0x11a], 0` at 0x1106003: LineWait at the own
/// tower) and `hold_wave` next (`cmp byte [rdx + 0x116], 0` at 0x110601c:
/// LineWait with the wave). The builder writes `hold_wave` and `waiting`
/// together (`mov word [rsi + 0x116], 0x101` at 0xe56886) and `push_basis`
/// (`mov byte [rsi + 0x11f], 5` at 0xe568a8). `line` is PassiveLine's entry
/// of `SIGNAL_PLAN_LANES` (0x17c4).
pub(crate) const SIGNAL_PLAN_HOLD_WAVE: usize = 0x1e2f;
pub(crate) const SIGNAL_PLAN_WAITING: usize = 0x1e30;
pub(crate) const SIGNAL_PLAN_SPLIT_ROLE: usize = 0x1e31;
pub(crate) const SIGNAL_PLAN_REGROUP_NOW: usize = 0x1e33;
pub(crate) const SIGNAL_PLAN_PUSH_BASIS: usize = 0x1e38;
/// The fight plan's run-away latch `well_runaway` (BattlePlan + 0x20 and +
/// 0x28 with the plan at brain + 0x16a0): an Option, the tag u64 and the
/// tick it runs to. Its update reads it at every think outside the fountain
/// (`cmp byte [rdi + 0x20], 0` at 0xefd014, `cmp rax, [rdi + 0x28]` at
/// 0xefd025 with rax the world tick) and forces the sub goal RunAway while
/// the tick is ahead; once reached it clears it (`mov qword [rdi + 0x20],
/// 0` at 0xefd8ae). The fountain exit writes (1, now + 5 x the clock word
/// `[[receiver + 8] + 0x12f8]`, `SIGNAL_STATE_DELAY`) at 0xefcde7..0xefce01.
/// RunAway does not end the plan: the done test ends a Battle only at sub
/// goal End (`cmp dword [rcx + 0xe0], 4` at 0xf15928).
pub(crate) const SIGNAL_BATTLE_RUNAWAY: usize = 0x1bf0;
pub(crate) const SIGNAL_BATTLE_RUNAWAY_TICK: usize = 0x1bf8;
/// The handler's bottom-support rule (0xe40a6b..0xe40dd3), which sets
/// `hold_wave` and `waiting` itself before the sub plan choice. Its gates,
/// in order:
/// - the roster slot (`cmp dword [rbp + 0x1b90], 4`);
/// - in AI kind 0, the receiver's mode byte (`SIGNAL_RECEIVER_MODE`, read
///   at 0xe40aa6) in mask 0x1ab (`mov eax, 0x1ab` at 0xe40b49), and either
///   simulation word at 0x218 or 0x220 zero (0xe40b5e, 0xe40b6f);
/// - the plan PassiveLine (0xe40b7d);
/// - a unit at `sim + 0x258 + [rbp + 0x1518] * 8` (not mirrored: its index
///   was not read);
/// - `split_role` 0 (0xe40ba8);
/// - the objective not Gank or Dive on the plan's own lane
///   (0xe40bb6..0xe40bd0).
///
/// Kinds other than 0 take mask 0x1a1 and the first-Serpen time instead
/// (0xe40ad7..0xe40b1d); the viewed match is kind 0.
pub(crate) const SIGNAL_SUPPORT_SLOT: u8 = 4;
pub(crate) const SIGNAL_SUPPORT_MODES: u16 = 0x1ab;
pub(crate) const SIGNAL_SUPPORT_SIM_WORDS: [usize; 2] = [0x1f0, 0x1f8];

// The pits' clock (1.7.1-dev18 and dev22), read from the code on
// 2026-11-04 (docs/investigation-team-ai.md section 29), published once a
// second by the step hook for the client (`ping_step::publish_pits`): the
// rally point the Serpen builder `0xed4520` (Morgard `0xed1ae0`) walks to,
// at `[receiver + 0x20] + rally + side * 0x10` (x, then y), Serpen 0x7108,
// Morgard 0x70e8 (0xed46fc, 0xed1bf8); none when the dword at + 0x7168 of
// that object is not 0 (the builder's other branch, 0xed46e8, 0xed1be2).
// The spawn ticks are words of the AI environment's kind-0 object (its kind
// method 0x16ab380 returns `rcx + 0xf078` beside kind 0): Serpen + 0x1e0
// (0xed4726), Morgard + 0x1b0 (0xed1c22); Serpen is alive while + 0x1d8 is
// not 0 (0xed4ad0). The addresses here are 0.7.0's.
//
// Superseded 2026-11-05 (1.7.3-dev1): the take order's team play (the
// publisher pick, the shared sync and its records, the hunt plans, the plan
// replace helper with ForcePassive, the builder's walk rule): a pit order is
// the team strategy's and is never planted.
pub(crate) const SIGNAL_RECEIVER_WORLD: usize = 0x20;
pub(crate) const SIGNAL_WORLD_OTHER_RALLY: usize = 0x7168;
pub(crate) const SIGNAL_RALLY: [usize; 2] = [0x7108, 0x70e8];
pub(crate) const SIGNAL_RALLY_STRIDE: usize = 0x10;
pub(crate) const SIGNAL_ENV_OBJECT: usize = 0x147d0;
pub(crate) const SIGNAL_SPAWN_TICK: [usize; 2] = [0x1e0, 0x1b0];
pub(crate) const SIGNAL_SERPEN_ALIVE: usize = 0x1d8;

// The team call (1.7.3-dev6; the shared halves are `native_adapter/team_call.rs`
// and `windows/team_call.rs`), read from the 0.7.1 code on 2026-11-05 and
// 2026-11-06 (docs/investigation-morgard-call.md sections 9 to 13) and
// anchored as `CALL_*` in tools/native_profiles/0.7.1.json. Superseded
// 2026-11-06: the commit probe of 1.7.3-dev2 to dev5 (`PROBE_*`), which also
// read the hesitation roll and Morgard's team plan fields at every step.

/// Body 2's two calls of the team play commit 0xe9ab70: a at 0xeafc79 (the
/// normal case), b at 0xeaf922 (a monster spawns in 7 to 12 s). Each passes
/// (team plan, ?, player state, context; three on the stack) and tests `al`.
pub(crate) const CALL_COMMIT_SITES: [usize; 2] = [0x11386fc, 0x1138446];
pub(crate) const CALL_COMMIT_BYTES: [[u8; 5]; 2] = [
    [0xe8, 0xaf, 0xa6, 0xfe, 0xff],
    [0xe8, 0x65, 0xa9, 0xfe, 0xff],
];
pub(crate) const CALL_COMMIT: usize = 0x1122db0;
pub(crate) const CALL_COMMIT_PROLOGUE: [u8; 19] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0x18,
    0x07, 0x00, 0x00,
];
/// The direct hunt commit 0xe96e90 for Morgard after the commit's loop
/// (0xe9b60e: edx = 1, r8d = 0; twelve arguments, it reads up to the
/// twelfth): `al` true commits the team (the commit then returns true).
pub(crate) const CALL_HUNT_SITE: usize = 0x1123855;
pub(crate) const CALL_HUNT_BYTES: [u8; 5] = [0xe8, 0x86, 0xa3, 0xff, 0xff];
pub(crate) const CALL_HUNT: usize = 0x111dbe0;
pub(crate) const CALL_HUNT_PROLOGUE: [u8; 19] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0x28,
    0x07, 0x00, 0x00,
];
/// The same direct hunt for Serpen: the Morgard pass's detour (0xe9b56c:
/// r8d = 1, edx = 0; taken when Morgard's slack is over 4 s) and the call
/// after the Morgard one (0xe9b64e: edx = 0, r8d = 0).
pub(crate) const CALL_DETOUR_SITE: usize = 0x11237ad;
pub(crate) const CALL_DETOUR_BYTES: [u8; 5] = [0xe8, 0x2e, 0xa4, 0xff, 0xff];
pub(crate) const CALL_SERPEN_HUNT_SITE: usize = 0x1123895;
pub(crate) const CALL_SERPEN_HUNT_BYTES: [u8; 5] = [0xe8, 0x46, 0xa3, 0xff, 0xff];
/// Inside the direct hunt: the count of enemies going for the monster
/// 0xe92650 (four arguments in registers; `cmp eax, 2; jbe` after it,
/// refusal 9 above 2, 0xe97a10).
pub(crate) const CALL_ENEMIES_SITE: usize = 0x111e999;
pub(crate) const CALL_ENEMIES_BYTES: [u8; 5] = [0xe8, 0x22, 0xb1, 0xff, 0xff];
pub(crate) const CALL_ENEMIES: usize = 0x1119ac0;
pub(crate) const CALL_ENEMIES_PROLOGUE: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38,
];
/// Inside the direct hunt: the threat check 0xe99ee0 behind refusal 10,
/// asked when the teammates in reach are fewer than the mask count + 2
/// (five arguments; `test al, al; je` after it: true goes on to refusal 10
/// unless the strong flag is set, false to the strength check; 0xe97ac8).
pub(crate) const CALL_THREAT_SITE: usize = 0x111ec16;
pub(crate) const CALL_THREAT_BYTES: [u8; 5] = [0xe8, 0x65, 0x33, 0x00, 0x00];
pub(crate) const CALL_THREAT: usize = 0x1121f80;
pub(crate) const CALL_THREAT_PROLOGUE: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x68,
];
/// Inside the direct hunt: the final strength check 0xe945c0 (six
/// arguments; `test al, al; je` after it, refusal 11 when false,
/// 0xe97bb1).
pub(crate) const CALL_STRENGTH_SITE: usize = 0x111edb0;
pub(crate) const CALL_STRENGTH_BYTES: [u8; 5] = [0xe8, 0x0b, 0x6b, 0xff, 0xff];
pub(crate) const CALL_STRENGTH: usize = 0x11158c0;
pub(crate) const CALL_STRENGTH_PROLOGUE: [u8; 11] = [
    0x48, 0x83, 0xec, 0x48, 0x4c, 0x8b, 0x11, 0x41, 0x83, 0x3a, 0x01,
];
/// Inside the direct hunt (1.7.5): the Serpen-or-push rule 0xeced00 (0xea03fa: r9 = the team plan from its frame slot; `test al,
/// al; je` to the code-3 store at 0xea0734). Four
/// arguments in registers; false is refusal 3 (Serpen while a team holds
/// the Morgard buff). Read from the code 2026-11-18.
pub(crate) const CALL_RULE_SITE: usize = 0x111de22;
pub(crate) const CALL_RULE_BYTES: [u8; 5] = [0xe8, 0xf9, 0x39, 0x11, 0x00];
pub(crate) const CALL_RULE: usize = 0x1231820;
pub(crate) const CALL_RULE_PROLOGUE: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x68,
];
/// Team plan offsets, as the direct hunt reads them off its first argument
/// (the commit's, passed on): the record's None byte, + 0xb6b + k * 0x20
/// (2 = no play; 0xe97cb5), and the hunt's answer record, + 0x4f8 + k * 0x10
/// (the tick, 0xe9730a; the reason code at + 8, 0xe970df; 12 = committed,
/// 0xe97bdc; two detail bytes at + 9 and + 0xa).
pub(crate) const CALL_RECORD_NONE: usize = 0xb6b;
pub(crate) const CALL_RECORD_STRIDE: usize = 0x20;
pub(crate) const CALL_ANSWER: usize = 0x4f8;
pub(crate) const CALL_ANSWER_STRIDE: usize = 0x10;
/// For the play watch (1.7.13-dev1, read from the code 2026-12-01): the
/// record's phase (the commit's store of 0x102, Assemble with battle, at
/// it), the play's common arrival and its deadline (the direct hunt's
/// stores), and the last stop of a play (body 1: the tick, the code 1 to 5
/// at + 8).
pub(crate) const CALL_RECORD_PHASE: usize = 0xb68;
pub(crate) const CALL_ARRIVE: usize = 0xe58;
pub(crate) const CALL_DEADLINE: usize = 0xe48;
pub(crate) const CALL_STOP: usize = 0x550;
/// The damage a tick predicted on monster k (`obj_pred_dpt`, by 8; the
/// commit tests it, 1.7.13-dev3).
pub(crate) const CALL_PRED_DPT: usize = 0xe88;
/// The hold (1.7.13-dev2, read from the code 2026-12-01): body 1's call of
/// the strength check while a hunt runs (`test al, al; jne` goes on with the
/// play; k in rdx, the player state in r9).
pub(crate) const CALL_HOLD_SITE: usize = 0x112b723;
pub(crate) const CALL_HOLD_BYTES: [u8; 5] = [0xe8, 0x48, 0x02, 0xff, 0xff];

pub(crate) const CALL_HOLD: usize = 0x111b970;
pub(crate) const CALL_HOLD_PROLOGUE: [u8; 19] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0xf8,
    0x00, 0x00, 0x00,
];
pub(crate) const TEAM_CALL: Option<crate::native_adapter::team_call::TeamCall> =
    Some(crate::native_adapter::team_call::TeamCall {
        commit_sites: CALL_COMMIT_SITES,
        commit_bytes: CALL_COMMIT_BYTES,
        commit: CALL_COMMIT,
        commit_prologue: &CALL_COMMIT_PROLOGUE,
        hunt_site: CALL_HUNT_SITE,
        hunt_bytes: CALL_HUNT_BYTES,
        hunt: CALL_HUNT,
        hunt_prologue: &CALL_HUNT_PROLOGUE,
        detour_site: CALL_DETOUR_SITE,
        detour_bytes: CALL_DETOUR_BYTES,
        serpen_hunt_site: CALL_SERPEN_HUNT_SITE,
        serpen_hunt_bytes: CALL_SERPEN_HUNT_BYTES,
        enemies_site: CALL_ENEMIES_SITE,
        enemies_bytes: CALL_ENEMIES_BYTES,
        enemies: CALL_ENEMIES,
        enemies_prologue: &CALL_ENEMIES_PROLOGUE,
        threat_site: CALL_THREAT_SITE,
        threat_bytes: CALL_THREAT_BYTES,
        threat: CALL_THREAT,
        threat_prologue: &CALL_THREAT_PROLOGUE,
        strength_site: CALL_STRENGTH_SITE,
        strength_bytes: CALL_STRENGTH_BYTES,
        strength: CALL_STRENGTH,
        strength_prologue: &CALL_STRENGTH_PROLOGUE,
        rule_site: CALL_RULE_SITE,
        rule_bytes: CALL_RULE_BYTES,
        rule: CALL_RULE,
        rule_prologue: &CALL_RULE_PROLOGUE,
        record_none: CALL_RECORD_NONE,
        record_stride: CALL_RECORD_STRIDE,
        answer: CALL_ANSWER,
        answer_stride: CALL_ANSWER_STRIDE,
        record_phase: CALL_RECORD_PHASE,
        arrive: CALL_ARRIVE,
        deadline: CALL_DEADLINE,
        stop: CALL_STOP,
        pred_dpt: CALL_PRED_DPT,
        hold_site: CALL_HOLD_SITE,
        hold_bytes: CALL_HOLD_BYTES,
        hold: CALL_HOLD,
        hold_prologue: &CALL_HOLD_PROLOGUE,
    });
