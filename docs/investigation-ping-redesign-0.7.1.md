# Investigation: the game AI on 0.7.1, for the ping redesign

Read 2026-11-05, reading only, on the research copies of 0.7.0 and 0.7.1
(`research/game-builds/`). The question from the author: the ping system
(1.7.1) carried about 140 native anchors on 0.7.0 and none of them were
carried to 0.7.1, where the signal family is off. Before redesigning it:
what did 0.7.1 change in the AI, and what does that mean for each lever a
ping can pull?

Labels: **read from the code** (static analysis of the executables),
**seen in game** (with build and game version), **guess**.

Earlier documents this builds on: `docs/investigation-team-ai.md` (the
planner, the levers, sections 1 to 31), `docs/investigation-ai-signals.md`
(the inbox calls), `design/pings-spec-stage1.md` (the current pings), and
`docs/migration-0.7.1.md` (the carry and why the signal family is off).

## 1. Short answer

- **Read from the code.** The AI's design is the same: the same 82 source
  files (one new, `geometry.rs`), the same planner layers (handler, team
  plan, big plan, sub plan), the same call vocabulary (Battle, BattleHelp,
  Mia, HideLine, Serpen and Morgard Setup, Gank, Dive …), the same
  objectives, and the same team strategy document, field for field and
  option for option.
- **Read from the code.** What changed is inside: the planner's memory
  grew by 0x360 bytes, inserted at several places, so nearly every field
  a native ping lever reads or writes moved (section 3); and about a
  quarter of the AI's code was rewritten, most of it in skill valuation,
  team opportunities, fight checks and the finishing race (section 4),
  which is what the patch notes say ("champions make more active use of
  their unique effects", "decision-making logic in engagements,
  objectives, and sieges").
- *Superseded in part 2026-11-05 (1.7.2-dev5): the native levers named
  below are now carried to 0.7.1 and the signal family is on there
  (docs/migration-0.7.1.md section 6).*
- **Read from the code.** The one lever that survived the update with no
  work is the official interface's team strategy
  (`strategy_get_json` / `strategy_set_json`): the SDK is unchanged and so
  is the document. Every native lever (objective setter, inbox calls,
  driven windows, believed enemy positions) still exists in the same form
  but has to be found again, on every game update, at about 140 places.
- **Guess.** Future updates will do the same: the AI is where the
  developer is working ("this work is still in progress and will continue
  in future updates"). A ping design that leans on native AI levers buys a
  migration of comparable size with each AI update.

## 2. What did not change (read from the code)

| What | 0.7.0 | 0.7.1 |
| --- | --- | --- |
| AI source files (`game-ai/src/…`, from panic locations) | 82 | 83 (adds `geometry.rs`) |
| Signal enum (inbox calls) | Battle, Dive, BattleHelp, BattleStop, Mia, HideLine, HideLineToo, DefenseLine, Ok, Reject, Cancel, Press, PressChange, Repair, Serpen/Morgard Prepare/Setup, MorgardHunt, Gank, Dive, PressTower, ComebackPick, Serpen/Morgard Disband, RunAway … | identical list |
| Team strategy document (`Strategy`) | `focused`, `early_jungle`, `early_serpen`, `early_serpen_top`, `object_buildup`, `object_battle`, `morgard_use`, `tower_press`, `morgard_defense`, `object_finish`, `minion_wave`, `game_finish`, `dm_tactic`, each option name as on 0.7.0 | identical |
| Personal tactics | Brawl, Poke, FocusFire | identical |
| Mod interface (`mod-sdk-stable/`) | 0.7.0 | identical apart from `base_version.txt` |
| Brain field names (the agent's Debug formatter) | 27 fields | the same 27, same order |
| Objective setter (0.7.0 `0xec3820`) | | `0xeb0bc0`: all 152 instructions align with field offsets masked; 10 of its 24 field uses moved |

## 3. What moved: the planner's memory (read from the code)

`tools/field_shifts.py` over the objective setter, the vision update, the
call handler and the per-player step (0.7.0 → 0.7.1). The brain's fields
moved by an amount that grows through the planner, so new fields were
inserted at several points:

| 0.7.0 offset | 0.7.1 offset | Shift | What it is (team-AI document) |
| --- | --- | --- | --- |
| `+0x4f8` | `+0x5b0` | +0xb8 | inside TeamPlan |
| `+0x748`..`+0x9e0` | `+0x808`..`+0xaa0` | +0xc0 | TeamPlan |
| `+0xb08`..`+0xd28` | `+0xbe8`..`+0xe08` | +0xe0 | `VisionTrackingState` (believed enemy positions, from `+0xbf0`) |
| `+0xd58`..`+0xd5f` | `+0xe40`..`+0xe48` | +0xe8, +0xe9 | TeamPlan |
| `+0xe45` | `+0xf2e` | +0xe9 | **the objective** (3 bytes) |
| `+0x16a0`..`+0x17c4` | `+0x1868`..`+0x198c` | +0x1c8 | **the big plan** (tag at +0x16a0; PassiveLine flags `hold_wave`, `waiting`, `regroup_now`, `line`, `push_basis` at +0x17be..+0x17c7) |
| `+0x1eb8`..`+0x2b80` | `+0x2210`..`+0x2ed8` | +0x358 | **the sub plan** (+0x1f00) and what follows |
| `+0x2c70` on | `+0x2fd0` on | +0x360 | `small_action`, `events`, `next_input_tick` … (everything after the planner) |

So the planner gained 0x360 bytes in at least six places. Every
native ping write (objective, plan flags, run-away latch, believed
positions) and read (plan tag, scene kind, lane, hp) moved.

## 4. What was rewritten: the AI's code (read from the code)

Each source file's functions (those naming it in a panic location),
paired between the versions by best alignment with registers and frame
slots masked; "kept" is the share of its code that aligns. Overall 0.77
of 2.9 MB. Field moves (section 3) lower the score of functions that
touch the brain a lot, so a low score there is partly layout, not logic.
Growth in size is the clearer sign of new logic.

| File | Kept | Size 0.7.0 → 0.7.1 | Reading |
| --- | --- | --- | --- |
| `buff_value.rs` | 0.46 | 17 KB → 38 KB | skill value of buffs: new terms (section 5) |
| `plan/team_plan/opportunities.rs` | 0.46 | 14 KB → 30 KB | team opportunities (objectives, engagements) |
| `small_action.rs` | 0.43 | 8 KB → 16 KB | the small action layer |
| `fight_check.rs` | 0.82 | 42 KB → 64 KB | fight checks |
| `finish_race.rs` | 0.97 | 27 KB → 63 KB | the finishing race (sieges) |
| `position_eval.rs` | 0.77 | 44 KB → 61 KB | positioning |
| `action_score.rs`, `score_parameter.rs` | 0.75, 0.82 | 63 → 77 KB, 57 → 69 KB | skill and action scores |
| `plan/big_plan/fight_model.rs`, `battle.rs` | 0.79, 0.82 | 69 → 84 KB, 85 → 101 KB | the fight plan |
| `plan/team_plan/objective_handlers.rs`, `cascade.rs` | 0.68, 0.64 | 58 → 67 KB, 56 → 63 KB | objective rules |
| `plan/handler*.rs` (the planner step) | 0.58 to 0.70 | about +3 KB each | mostly the field moves (the step touches the brain everywhere) |
| `plan/big_plan/passive_line.rs` | 0.86 | 31 KB → 31 KB | the laning plan (the PassiveLine flags the pings drive) |
| `plan/handler/signal.rs` | 0.83 | 6 KB → 6 KB | the inbox call step |

Unchanged or nearly (0.95 and up): jungle, recall, line wait/safe, death
battle, defense nexus, the reinforcement-learning layer (`rl.rs`),
item purchase, game finish.

## 5. New decision labels (read from the code)

The planner labels some decisions in Korean. Labels in 0.7.1 that 0.7.0
lacks (translated):

- Skill value: "ally: damage to enemies around the ally", "ally: the share
  the caster also takes", "enemy: crowd-control defence value (blocks
  damage aimed at our bodies)", "enemy: the auto-attacks I would take
  during a taunt", "enemy: debuff value", "enemy: self-buff on hit".
- Fights: "battle: attack buff while disengaging", "the battle engine
  picked another target".

The team chatter labels (reply reservations, the 30 s same-kind limit,
"another line interrupted the exchange") and the AI's install message are
not new; they were in 0.7.0 already.

## 6. Each lever on 0.7.1

| Lever | Pings using it (spec 10.2) | 0.7.1 status | Carry cost per game update |
| --- | --- | --- | --- |
| **Team strategy** (SDK `strategy_set_json`) | Poke, All-in | **Works unchanged** (read from the code; seen in game on 0.7.0, dev9) | None |
| Objective setter | Take here, Defend here (lanes, pits, base) | Same function, objective moved to `+0xf2e` | Low: one function and a few offsets |
| Inbox calls (fight call, scene opener, gate) | Assist me, Take here on an enemy | Same call types; the receive handler `0xe6aef0` aligns 313 of 339 with fields masked, 23 field uses moved | Medium: the queues, gates and handler cases |
| Driven windows (PassiveLine flags, run-away latch) | On my way, Enemy missing, Retreat | Same flags, moved +0x1c8; the plan code around them changed little (0.86) | Medium: the step hook and each flag |
| Believed enemy position (`VisionTrackingState`) | Enemy missing (fog write) | Moved +0xe0; the vision update was rewritten in part | Medium |
| The walk (take order at a pit, dev22/23) | Take here at a pit | The walk and the team plan around it changed most (opportunities, cascade, objective handlers) | High: logic, not only offsets |

*Superseded 2026-11-05 (1.7.2-dev5): every lever in this table is carried
to 0.7.1, the walk included (docs/migration-0.7.1.md section 6); the status
column is the state before.*

## 7. Decisions for the redesign

Each with the options and a recommendation; the author decides.

1. **Which levers to build on.**
   - A: the official strategy interface first (update-proof, team-wide
     only), native levers only where a ping cannot work without them.
   - B: native levers everywhere, as 1.7.1 (per player, stronger, about
     140 anchors per update).
   - C: the strategy interface only (no native AI hook at all; pings
     become team calls, no per-player orders).
   Recommendation: **A**. The team strategy covers the macro calls
   (focus a side, push or poke, gather or split, Morgard and Serpen plans,
   waves) and survives updates. The per-player orders the author
   wanted ("order one named player", "On my way") need the objective
   setter or the driven windows; those are the few native pieces worth
   their carry cost, and each can be turned off on a version where it is
   not carried yet, as now.
2. **Which pings exist.** The current eight slots plus V, or a new set
   built from what the strategy document can express (for example
   "focus top / bottom", "group", "split", "take Serpen / Morgard",
   "give up Serpen", "wave priority").
3. **Order or suggestion.** A ping that the AI then weighs (the game's
   own rules may overrule it) or one the mod holds for a window (stronger,
   more native work). The earlier rule from the author: first every call
   the AI can act on, then human-like refusal.
4. **Per version.** Build the redesign on 0.7.1 only (the live game) and
   leave 0.7.0's pings as they are, or keep both working.
5. **What stays.** The input model (G and V, click and wheel) and the
   visuals are not tied to the AI and carry over unchanged unless the slot
   set changes.

## 8. Not read

- The new logic itself: what the rewritten opportunity, fight-check and
  finishing-race rules decide (only their size and alignment were
  measured).
- Whether the team chatter (reply reservations) can carry ping replies.
- The game's own readers of the strategy document on 0.7.1 (assumed as on
  0.7.0, where about 60 call sites read it fresh at every decision).
