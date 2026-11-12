# Investigation: the ping system's game addresses (2026-11-05)

The author's question after 1.7.2: can the ping system (the `SIGNALS`
family) use fewer native addresses, so a game update costs less? Only the
ping system; the other families stay as they are. A reading pass on the
0.7.1 tables (`probe/src/native_adapter/v071/signals.rs`, the `SIGNAL_*`
anchors of `tools/native_profiles/0.7.1.json`) and the code that uses
them (`native_adapter/windows/signal_hook.rs`, `signal_send.rs`,
`signal_fate.rs`, `ping_step.rs`).

Labels: **read from the code**, **seen in game**, **guess**.

## 1. What a game update costs for the pings (read from the code)

- 151 anchors in the profile (the instructions and tables the verifier
  ties the values to) and about 90 constants in `signals.rs` (6 hooked or
  called functions, the rest field offsets, enum values and byte patterns).
- On 0.7.1 they were the largest share of the hand work: the planner's
  fields moved, several functions were rewritten, and the verifier needed
  a register-masking rewrite (docs/migration-0.7.1.md section 6).
- They are 40 % of every address the mod has outside the tooltips.

## 2. The anchors by what they serve (read from the code)

| Group | Anchors | Used by | Note |
| --- | --- | --- | --- |
| Step hook and the brain mapping | 6 | every ping | the hook that runs at each teammate's AI step |
| AI environment (vtables, kind methods, the kind-0 object) | 23 | fight call, driven windows, pit clock | tells the viewed match's AI kind; in kind 0 the game opens no scene for a call |
| Fight call (send, the two heard hooks, the scene opener, answers, reach) | 26 | Assist me, a click on an enemy | |
| Objective setter (lanes, base, pit; drop reasons; lane by plan) | 25 | Take or Defend a lane or the base, Defend at a pit | |
| Driven windows (PassiveLine flags, the support rule, the run-away latch) | 20 | On my way, Enemy missing's regroup, Retreat in a fight | |
| Fog ping (believed enemy position) | 4 | Enemy missing | |
| Team play at a pit (publisher, shared records, plan rebuild, hunt test) | 23 | planted pit objectives | **since 1.7.2-dev10 only Defend at a pit**; Take is the team strategy's |
| Pit clock (spawn ticks, alive, rally points) | 13 | pits in fog, the walk's target | |
| Delivery probe (late drop, gate) | 11 | **research builds only** | a finished investigation's instrument |

## 3. What can go, and what each costs

**No feature lost:**
- **The research delivery probe:** 11 anchors, 9 constants, two hooks
  that only research builds install. The investigation they served is
  done (docs/investigation-ai-signals.md).
- **The team play at a pit:** 23 anchors, about 15 constants, the plan
  rebuild helper. Only Defend at a pit still plants a pit objective. If
  Defend goes the way of Take (the team strategy: `object_finish`
  BattlePriority as now, plus `morgard_defense` Battle or `early_serpen`
  Must, and the walk), nothing uses this group. **Guess:** Defend then
  plays like Take does since dev10; for play to show.

Together 34 anchors (23 %) and about 24 constants, and the verifier's
largest single check (`verify_take_play`).

**A ping changes how it works:**
- **Retreat and Enemy missing's regroup:** since dev8 both also steer the
  teammates' input (`pings/disengage.rs`). The native half (the run-away
  latch, `regroup_now`) could go; On my way still needs the PassiveLine
  flags, so this saves about 6 anchors, not the group.
- **Pit clock:** 13 anchors. Without it a pit counts only while its
  monster was seen lately (no spawn timer in fog), and the walk aims at
  the pit's own point instead of the side's rally point.
- **The AI environment:** 23 anchors. Every match seen so far was kind 0
  (seen in game, dev6 and later). Assuming kind 0 instead of reading it
  would drop the group, at the price of the safety check that keeps the
  writes to the kind they were read on. Not recommended.

**A ping moves to the official interface (a design change):**
- **Fight call** through the per-player AI (teammates within the game's
  5 s reach attack the target for a window, handed back on danger, as the
  walk does) instead of the game's own call: 26 anchors.
- **Lane and base orders** through the team strategy (`focused`,
  `tower_press`, `minion_wave`) or the walk instead of the objective
  setter: 25 anchors; a lane order would no longer name one teammate.
- With On my way and Enemy missing's believed position also gone, the
  whole family would go.

## 4. Recommendation

Stage 1, no feature lost: remove the research delivery probe, move Defend
at a pit to the team strategy and the walk, and remove the team play
group with the plan rebuild. 34 anchors fewer. Then decide the design
changes one ping at a time, from play.

## 5. Stage 1 as built (1.7.3-dev1, 2026-11-05)

Read from the code; **not seen in game**.

- Removed from the profiles: 35 `SIGNAL_*` anchors on 0.7.0 (146 to 111)
  and 39 on 0.7.1 (151 to 112). The verifier now checks 190 and 192
  anchors in all.
- Superseded 2026-11-05: "34 anchors fewer" (section 4). The count
  missed the walk's own hunt and rule anchors (`SIGNAL_WALK_SPEED`,
  `_RULE`, `_HUNT`, `_MORGARD_RULE`, `_MORGARD_HUNT`), which only the
  team play's rebuild used, and on 0.7.1 the four `SIGNAL_HUNT_CLASS*`
  anchors of the plan classifier.
- Removed from each `signals.rs`: 22 constants. Removed from the hook
  code: the plan rebuild, the publisher check, the late and gate hooks.
  The verifier's `verify_take_play` and `verify_hunt_class` gave way to a
  smaller `verify_pit_clock`.
- Defend at a pit is now a team strategy call with the walk, like Take.
  Serpen: `early_serpen` and `early_serpen_top` Must, `object_buildup`
  Gather, `object_finish` BattlePriority. Morgard: `morgard_use` Gather,
  `object_buildup` Gather, `object_finish` BattlePriority.
- Superseded 2026-11-05: "`morgard_defense` Battle" for Defend at
  Morgard (section 3). The game reads that field in its base defence
  (`defense_nexus.rs`, `assign.rs`, `engage.rs`), so it most likely
  answers an enemy Morgard's push, not a fight at the pit. Read from the
  code: the read sites only, not what they do there.

## 6. Not read

- Whether Defend at a pit through the strategy brings the team as well as
  the planted objective does (dev7 and earlier: the publisher problem).
- Whether any viewed match runs an AI kind other than 0.
