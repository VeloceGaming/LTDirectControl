# Investigation: how the team AI starts a Morgard (or Serpen) play, and where its chat lines come from

Read 2026-11-05. This was a reading-only pass over the research copies of
the game: `research/game-builds/0.7.0/` and `0.7.1/`. No code was changed
and nothing was built or played. Every finding is **read from the code**
or a **guess**. The only **seen in game** facts are the author's ones,
quoted from the question (build 1.7.3-dev1 on game 0.7.1, 2026-11-05).

The question: in a normal AI match the team sometimes decides to take
Morgard or Serpen. One athlete says "let's take Morgard", the others
answer, everyone walks there and takes it. The author wants the mod's
"Take Morgard" and "Take Serpen" pings to trigger exactly that mechanism.
Today the pings write the team strategy and walk the teammates. For
Serpen the team takes the monster, but nobody says anything in chat. For
Morgard the team arrives at the pit, then the AI walks away.

Addresses are for 0.7.0 unless marked; section 5 has the 0.7.1 ones.

**Offsets.** "TeamPlan +x" means an offset inside the team plan, which
sits at brain +0xe8. "Brain +x" means an offset inside the agent itself.
"Player +x" means the per-player state the AI is passed. "Kind-0 object
+x" means the object that environment slot 0x40 returns (sim +0xf078).

Earlier documents this builds on: `docs/investigation-team-ai.md`
(sections 4, 5, 27 to 32), `docs/investigation-ai-signals.md` and
`docs/migration-0.7.1.md`.

## 1. Short answer

- **One teammate starts a team play, through one function** (read from
  the code). Each team has one "publisher" brain, normally the lowest
  living slot.
  - *Superseded 2026-11-05 (section 9):* "normally the lowest living
    slot". The game's blackboard keeps the publisher until it dies or is
    masked, then picks a new one at random.
  - When the publisher has nothing else to do (no objective, none of the
    higher rules apply), it calls `0xeb4a00`. Its trace calls the
    decision `OBJCOMMIT`.
  - That function tries Morgard, then Serpen. It has four ways to commit
    the team:
    - three "assemble" commits (gather, cut, stall), which need a finite
      predicted kill time;
    - a direct "hunt" commit through `0xeb1730`.
  - Guess: the direct hunt commit is the usual "out of nowhere" Morgard
    start, because the assemble commits need that prediction.
  - On a commit the publisher writes the team's record, the arrival
    time, the deadline and the number of teammates needed, and rebuilds
    its own plan. At the end of the same decision it publishes the
    record, and every teammate copies it at its next decision.
- **The comparison the earlier notes pointed at is not the Morgard
  start.** `0xec2c6d` compares a per-side timer against 10 seconds and
  then calls `0xeabda0`.
  - Read from the code: `0xeabda0` starts a **Serpen** play.
  - Read from the code: the timer is loaded when a team takes Morgard,
    in the same code that writes the match-log line
    `match.log.blue_epic` / `red_epic`. It counts down from there.
  - Guess: it is the Morgard ("epic") minion buff
    (`epic_minion_buff_duration` is in the game data). If so, the rule
    reads "while our Morgard buff has more than 10 s left, try Serpen;
    otherwise push a lane".
- **No strategy field starts Morgard** (read from the code). The Morgard
  commits read no strategy field. `early_serpen` only matters before the
  first Serpen (until 30 s before its first spawn), and only to forbid an
  early Serpen ("Giveup"). "Must" does not start anything.
- **The chat lines come from game-core's chat pipeline, not from the
  play start** (read from the code).
  - Each AI athlete's "what am I doing" status reaches the pipeline as a
    game event, together with the calls and replies the AI sends.
  - The status is derived from the athlete's current plan. It says
    "hunting Morgard" only when the plan becomes the Morgard hunt plan
    (EpicHuntAndPoke).
  - Guess: today's walk leaves teammates on their lane plans, so the
    pipeline never hears it. A native commit rebuilds plans, so the
    lines should come by themselves.
- **Recommendation:** first a free probe (no new hook) that logs which
  gate stops the publisher during a ping window. Then, only at the gate
  the probe names, a one-instruction override that holds only while a
  Take window is active. Each candidate site costs one hook and one or
  two profile anchors per game version (section 5). Whether the team
  then plays it out is a guess until played.

## 2. The Morgard start decision

### Who decides

Read from the code:
- The cascade `0xec4090` runs for each brain at each decision.
  1. It copies the team's shared record into the brain (the "mirror").
  2. It runs body 1 `0xeb9e60`, which takes a play that is already
     running, if any.
  3. Only when nothing is running, it runs body 2 `0xebf4d0`, a switch
     on the objective (TeamPlan +0xd5d).
- With **objective none**, body 2 runs a priority chain of the team's
  options, in this order:
  1. Nexus (`0xeb62c0`).
  2. Defend the nexus (`0xeb6df0`).
  3. Defend a lane, via `0xe9e220` (Mid, then Bottom, then Top).
  4. The post-fight rules, within 8 s of `last_battle_tick`.
  5. Gank and push-tower windows (`0x103b3e0`, `0x103bba0`).
  6. Comeback pick (`0x103d2c0`).
  7. Then the play start.
- An option that fires sets an objective and ends the chain.
- The play start `0xeb4a00` is called only by the publisher (TeamPlan
  +0xd5a `sync_follower` == 0):
  - at `0xec21ce`, when Serpen or Morgard spawns in 7 to 12 s;
  - at `0xec2b0b`, otherwise, which is the normal case with the
    monster up.
- If it does not commit, the tail runs the Morgard-timer rule below.

### The commit function `0xeb4a00` (`objective_handlers.rs` about 1290 to 1482)

Read from the code. It returns true when it committed, and body 2 then
stops.

**Entry.** If the publisher's player +0x2c0 is 1, a seeded random roll
`0x18c3470` runs. A "not now" result stops the whole function
(`0xeb4a4e`, `0xeb4abd`).
- Its inputs are the tick, the match seed, player +0x818, the clock,
  player +0x210 (capped at 100), +0x278 and +0x298.
- Guess: these are athlete stats, so this is the athlete's hesitation.

**Order.** It loops over the monsters: Morgard first, then Serpen (k = 1,
then 0; table at `rbp+0x438`, `0xeb4af2`).

**Presence, per monster.**
- Morgard: the mode byte is not 1 to 6, and the kind-0 object +0x1a8 is
  set.
- Serpen: the mode is in mask 0x1a1, and +0x1d8 is set. Before the first
  Serpen spawn minus 30 s, `early_serpen` == Giveup skips it.

**`remain`.** This is `0xeb06c0` (`obj_contest.rs:234`): the monster's hp
× 1000 / `obj_pred_dpt[k]` (TeamPlan +0xd08 + k·8), plus the idle time
since `obj_pred_idle_since`.
- It is "infinite" while `obj_pred_dpt[k]` is 0.
- `obj_pred_*` is written in the cascade (`0xec6154`..`0xec64b9`) from a
  fight model (`0x10e04d0`, `fight_check.rs`). The model runs over the
  units around this side's rally point for the pit, when at least 3
  units qualify.
- Guess: these are our own units, so `remain` is the team's predicted
  time to kill the monster. Whose units are counted was not read.

| Path | Gates | Commit when | Writes |
| --- | --- | --- | --- |
| **Contest** (`0xeb4d8c`..`0xeb4f07`) | `0xead280`: at least 3 enemies (hp ≥ 30 %) believed to be going for it, after a reaction delay (`obj_enemy_gather_since`, TeamPlan +0xcf8). The lock gate passes. `window_intent` (+0xd4a) ≠ 2. Then `0xeac130` agrees, or the strength test `0xeb8040` agrees, or three shared-block words pass. | `remain` ≤ third-fastest teammate's arrival + 6 s ("gather", `0xeb4f07` → `0xeb54f5`, rebuild at :1346) | Assemble record, quorum 3 |
| **Normal** (`0xeb5016`..) | `remain` > 3 s. At least 3 teammates allowed to go (`0xeb7e30`). The lock gate passes or `remain` ≤ 12 s. At least 3 can arrive 2 s before `remain`. | Morgard quorum = all of them (up to 5). Commit when slack (`remain` minus the slowest needed arrival) ≤ 4 s ("cut", `0xeb5375` `jbe` → `0xeb5a81`, :1435) | Assemble record, quorum q |
| **Stall** (`0xeb57cc`, Morgard only) | Exactly 2 can arrive in time; a position-based list of at least 3. | ("stall", :1482) | Assemble record |
| **Direct hunt** `0xeb1730` (`objective_handlers.rs` 1159 to 1274) | See below. | Its own tests pass | **Hunt** record (phase 3) with battle, through `0xec32e0(…, 3)`; `hunt_call_pending` (+0xd48) = 1; a rebuild at :1274 |

**Who may go.** "Allowed to go" (`0xeadc20`, used by `0xeb7e30`) means:
- alive, with hp of 50 % or more;
- not released (`obj_released`, TeamPlan +0xd50+k);
- not masked (shared +0xe9e);
- slot 0 before the first Serpen also needs `early_serpen_top`;
- not sitting out by `0xeb0bb0`, a stat-based seeded roll that applies
  only after an earlier commit.

**When `remain` is infinite** (nobody predicted to be killing it), the
contest and cut commits cannot fire, because both compare against
`remain`. The function then reaches `0xeb1730` at:
- `0xeb53ef`..`0xeb5402`: in the Morgard iteration, with k = 0 (Serpen)
  and flag 1. The k = 0 is literal (`xor edx, edx`); why it is Serpen
  here was not read.
- `0xeb5499`..`0xeb54e4`: after the loop, Morgard first and then
  Serpen, with flag 0. This is the uncontested start.

**Gates of the direct hunt commit `0xeb1730` for Morgard (k = 1)**,
partly read from the code:
1. Mode not 1 to 6, and Morgard present (`0xeb17b0`..`0xeb17f1`).
2. `window_intent[1]` ≠ 2 (`0xeb198b`).
3. The lock gate passes (`0xeb19a5`).
4. At least 3 allowed teammates, the third arriving within the time
   limit `T` (`0xeb1a09`..`0xeb1a25`). With flag 0, `T` is 20 s; with
   flag 1 it is max(20 s, `remain`).
5. Then: a position and fight lookup (`0xf8f850`, `0x10e17f0`); the
   mask `0xeb34f0`; for Serpen only, `0xeb2510` (`early_serpen`); at
   most 2 enemies going for it (`0xead280`); and `0xeb3370`, `0xeb25f0`,
   `0xeb4390`, `0xeaefb0` (`ai_utils.rs:787`). **These were not read.**

**What a commit writes** (read from the code; `0xeb54f5`, `0xeb5a81`,
`0xeb5f05`, and `0xeb2053` for the hunt commit):
- The lock for k is cleared; `obj_released[k]` = 0; the play flag
  TeamPlan +0x730+k = 1.
- The record at TeamPlan +0xa70 + k·0x20:
  - assemble commits: {0, 0, −1, phase 2 Assemble, with battle}
    (`mov dword [..+0xa88], 0x102` at `0xeb559e`);
  - hunt commit: phase 3 Hunt, with battle.
- For the assemble commits, a signal on its own `TeamPlan.signals`:
  tag 0x11 + 3k, that is 17 SerpenHunt or 20 MorgardHunt (`0xeb55db`).
- `obj_arrive_at` = now + the needed arrival; `obj_deadline` = now + 4 s
  + twice that arrival; `obj_quorum_k`; `obj_commit_at` = now (TeamPlan
  +0xcd8, +0xcc8, +0xce8, +0xd38 + k·8).
- A trace line, then its own plan replaced with ForcePassive through
  `0xec3ba0`, so the plan is rebuilt from the record in the same
  decision.

At the end of the cascade the publisher packs the record into
`sync_out`. It always packs (`0xec835a`..`0xec8913`); there is no
"no play" case. The teammates mirror it, body 1 takes it, and the
handlers run the phases (investigation-team-ai.md section 28).

### The lock gate `0xec3510`

Read from the code. The lock for k (TeamPlan +0x7f8 + k·0x40) holds
thresholds stored when the lock was set. While it is set, the gate
passes only when all of these hold:
- the monster is present;
- three values from `0xece0c0` have reached the stored ones;
- the **enemy side's number of present units** has reached the stored
  value;
- our advantage (`0xecdf30` minus the enemy count) is now greater than
  the stored one.

Guess: this is why Morgard is often taken "after the team killed 1 or 2
enemies". After a failed or abandoned play the monster stays locked
until the numbers swing our way.

**Not read:** who sets the lock.

### The intent byte `window_intent`

Read from the code, cascade loop `0xec65a8`..`0xec6a04`. For Morgard
the value is:
- 0 when Morgard is down and more than 15 s from respawning;
- 3 when a record exists, when 3 or more enemies go for it, or when
  `obj_pred_dpt[1]` is set;
- otherwise 1, rising to 3 when two per-side words on the AI context
  (+0x2d8 and +0x2e8, plus side·8) are over 2 and at least 3.

Morgard never gets 2, so `window_intent` does not block the Morgard
commits.

### The comparison at `0xec2c6d`

Read from the code. After the commit has failed, body 2's tail reads
the kind-0 object +0x240 + side·8 (sim +0xf2b8 + side·8):
- If it is over 10 × the clock word (10 s), body 2 calls `0xeabda0`.
- Otherwise it clears `press_signal_line` (TeamPlan +0xd5c).
- If the word is 0 and neither monster is up, it may pick PressTower
  instead (objective_handlers.rs:1710).

Read from the code, about the word itself:
- The simulation `0x16b4050` loads it from config +0x1370 at
  `0x16b82b1` and `0x16b8a65`, in the blocks that build the match-log
  keys `match.log.blue_epic` (index 0) and `red_epic` (index 1).
- It counts it down (`0x16b450a`).
- Guess: config +0x1370 is `epic_minion_buff_duration`, and the index
  is the side that took Morgard.

Read from the code, about `0xeabda0` (`epic.rs:222`):
- It checks the mode gate and `obj_pred_dpt[0]`; `0xed54f0`
  (`serpen.rs:50`) must agree, and so must the lock gate for Serpen.
- If all pass, it writes the **Serpen** record {Setup, with battle},
  clears the Serpen lock and pushes tag 16 (SerpenSetup).
- Otherwise it chooses a lane to push (`0xed1780`) and pushes tag 12 or
  13 (Press, PressChange).

**Superseded 2026-11-05:** the lead in investigation-team-ai.md section
31 ("Not read") that this comparison is "the body 2 case that reaches
the play start". It is a Serpen-or-push rule that applies only while
the Morgard timer runs.

### Gates that are not start gates

Read from the code. The reasons 0x23 (mode 1 to 6) and 0x24 (respawn
more than 15 s away) drop a Morgard objective that a brain already
holds, inside the Morgard handler `0xeb7770` and the cascade
(investigation-team-ai.md section 14).

## 3. Serpen: does `early_serpen` Must reach the same start?

- **No** (read from the code). `early_serpen` (strategy +0x13; Must = 0,
  Flexible = 1, Giveup = 2 by the name order in the executable) is read
  at:
  - `0xeb4a00` and `0xeb1730`: only "Giveup skips Serpen before the
    first spawn minus 30 s";
  - `0xeb2510`: before the same time, it returns 0 for Must and 2
    otherwise, into the cascade's intent rules and into `0xeb1730`.
- After the first Serpen window it is not consulted. `early_serpen_top`
  is likewise limited to slot 0 before the first Serpen (`0xeadc20`).
- The real Serpen start is the same `0xeb4a00` with k = 0, through the
  same four commits, with Morgard always tried first.
- `object_buildup` and `object_finish` act after a commit (gathering;
  finishing a fight). `morgard_use` is read only in the plan builder
  and lane rules: no read in `0xeb4a00` or in the functions it calls
  (checked with a script over slot 0x108 calls).
- Guess: what was **seen in game** (the team takes Serpen, no chat) fits
  the walk doing the work while the teammates' plans stayed as they
  were.

## 4. The chat lines: producer and trigger

Read from the code:
- **The producer is game-core's chat pipeline**
  (`game-core/src/simulation/game/chat_pipeline.rs`).
  - Its entry is `0x1880930` (the "chat pipeline" POV hooks on 0.7.0;
    reference only). The simulation calls it with each frame's game
    events (0x90-byte entries).
  - It keeps a history ring and runs the evaluator `0x1883140`, a
    switch on the event tag (jump table `0x40e1d80`).
- **What the pipeline can say.** The words come from the text sheet
  `asset/base/text/chat` in `bundle.game_data`. The line keys, resolved
  in game-view at `0x2f31da0`, include:
  - `call.morgard`, `call.serpen`, `propose.morgard`;
  - `morgard.{prepare, setup, check, enemy_hunt, assemble, hunt, battle, give_up, steal.*}` and the same for `serpen`;
  - `ok`, `reject`, `cancel.*`, `ready.*`, `decline.*`.
  - Each has `_broken` and `_very_broken` variants. Guess: these are
    used for athletes weak in the language.
- **AI input 1: a per-athlete status.**
  - Each brain's step calls `0xe74370` (`handler/obs.rs:292`). It maps
    the current big plan (brain +0x16a0) to a status: 1 gank, 2 lane,
    3 attack nexus, 4 defend nexus, 5 recall, 6 Serpen hunt
    (SerpenHuntAndPoke), 7 Morgard hunt (EpicHuntAndPoke), 8 and 9
    fight.
  - It also sets a flag. For 6 and 7 the flag means "within reach of the
    pit with hp of 50 % or more".
  - When the status changes it is stored as pending (brain
    +0x1098..+0x10a8).
  - The simulation (`0x18d97a0`, `mode.rs`) takes it through the
    agent's method at vtable +0x170 (`0xf3f650`; vtable at `0x401ca58`:
    drop `0xf0da00`, size 0x47f0) and emits game event **0x1a** with
    side and slot (`0x18db9d2`).
  - The pipeline stores each athlete's status (case 0x1a, `0x1883bcf`).
    It then tracks per side since when anyone has been on status 6 or 7
    and since when anyone has been near the pit (`0x1885335`..).
- **AI input 2: the calls and replies the AI sends.**
  - The simulation takes them through vtable +0x160 (`0xf10bf0`, which
    builds them from the brain's reply lists; not read in full).
  - It delivers them with a random "misheard" roll and emits game event
    **0x17** for each. The pipeline handles 0x17 (case 23).
- **Seen not to be an input:** `scene_feedback.rs`'s list (brain
  +0xe60, vtable +0x178) becomes game event 0x15, which the pipeline
  skips (case 21).
- **Not read:** whether `TeamPlan.signals` (tags 15 to 20, 26, 27) reach
  the chat, through `0xf10bf0` or otherwise. The chat vocabulary
  (prepare, setup, hunt, give up with the disband reasons) mirrors
  those signal kinds.
- **Throttles**, labels in the executable (Korean, translated):
  - "info, same kind, 30 s";
  - "reply reservation: dead" and "reply reservation: speaker himself";
  - "same speaker reaction 5 s" and "same kind 5 s";
  - "exchange: another line cut in";
  - "situation: no teammate out of combat";
  - "common-language utterance roll".
  - Guess: a random roll and these limits mean one silent take proves
    little.

**Verdict.**
- Read from the code: the pipeline learns about a Morgard play from the
  athletes' **plans** (status 7 and the near-pit flag), from their sent
  calls and replies, and possibly from their signals. It does not learn
  it from the commit as such.
- Guess: a native commit should bring the lines with it. It rebuilds the
  publisher's plan to the hunt plan in the same decision, pushes tag 20,
  and teammates rebuild when they join.
- Guess: under today's pings the walked teammates keep PassiveLine and
  the like, so no status 6 or 7 is ever sent.
- **Not read:** the rule that picks `call.morgard` against
  `morgard.assemble` and who speaks first; what game event 0x19
  (`0x1896cf0`, `mode.rs:480`) carries.

## 5. Levers, ranked by cost

The step hook `0xf16de7` runs **before** the cascade. Every brain field
the commit depends on (records, locks, `obj_*`) is overwritten by the
mirror at the start of the cascade. Read from the code: the publisher
always publishes. A write survives only between the mirror and the
publish, that is, inside body 1 or body 2 or the commit.

Read from the code: calling the commit a second time in the same
decision gives the same answer. Its rolls are seeded by the tick, and
body 2 already calls it whenever the publisher has no objective and no
higher pick fired. A lever therefore has to flip the gate that refuses;
calling the function again does not help.

| Rank | Lever | New native addresses (per version) | What the game then does by itself | Risks; what stays a guess |
| --- | --- | --- | --- | --- |
| 0 | **Probe** (below) | 0 | — | Decides which of 2 to 4 is needed. |
| 1 | **SDK only, walk to the rally point** | 0 | Guess: three or more of our units around the pit's rally point make the cascade compute `obj_pred_dpt`. That gives a finite `remain`, sets `window_intent` to 3 and opens the contest and cut commits. | Not proven: whose units the fight model counts was not read. The author saw walkers arrive at Morgard and the AI leave, so this alone was not enough there. Making walkers hit the monster is the dev8/dev9 inting risk. The strategy writes add nothing to the start. |
| 2 | **Hesitation override**: the call at `0xeb4abd` (0.7.1 `0xe9ac31`) answers "go" while a Take window is active and the brain is that side's publisher | 1 hook; 2 anchors (the call with its target, the `cmp byte [r8+0x2c0], 1` before it) | Every other gate stays. | Only helps if the probe shows player +0x2c0 = 1 and the roll refusing. It overrides the athlete's own hesitation: the author's call (first "every call it can act on", then human-like refusal). |
| 3 | **Lock override**: the lock gate's calls answer "open" for the pinged monster while a window is active | 1 hook per call site: `0xeb4dad`, `0xeb514f` and `0xeb19a5` (0.7.1 `0xe9af23`, `0xe9b2aa`, `0xe97148`); about 2 anchors each | The game's own commit, quorum and phases. | Only helps if the probe shows the lock set. The lock is the game's "not until the numbers change" rule after a failed play, so overriding it is a design call. Three sites. |
| 4 | **Direct hunt test override**: the deciding compare inside `0xeb1730` (0.7.1 `0xe96e90`) | 1 hook; 2 anchors once the site is read | The game's own Hunt commit, plan rebuild and phases. | That compare was not read (section 2, step 5). |
| 5 | **Add a commit call where body 2 never reaches it**: replace the cascade's `call body2` (`0xec82f0` `e8 db 71 ff ff`; 0.7.1 `0xea9e03` `e8 e8 0e 00 00`). After body 2, if the window is active, this brain publishes, and its objective and Morgard record are still empty, call the commit with body 2's arguments 1, 2, 4, 5, 6, 7 and 8 (as body 2 passes them at `0xec2b0b`). | 1 hook; about 5 anchors (call site and target, the eight-argument setup, the commit's prologue, its record store, one body-2 call of it) | As 2 to 4. | Helps only if the probe shows body 2 returning without reaching the commit while the objective stays none (for example the post-fight or Gank branches). Morgard is tried before Serpen: a Serpen ping may commit Morgard. |
| 6 | **Write the team's shared record** (shared `ObjSceneSync` at +0xd8) before the publisher's cascade | 0 hooks, about 6 to 8 layout anchors | Mirrored, then re-published. | It re-implements the commit with made-up numbers and skips the publisher's rebuild and the signal. It relies on the unknown shared writer. Not recommended. |
| — | Call `0xeabda0` or the commit from the step hook (route G) | — | Overwritten by the mirror (investigation-team-ai.md section 30). | Rejected. |

**The probe.** No new hook is needed. In the existing step hook, log
these fields on the pinged side's publisher at each of its decisions
during a Take window. 0.7.1 offsets, read from `0xe9ab70` and
`0xeb08b0`; TeamPlan-relative, so add 0xe8 for brain offsets:

| Field | 0.7.0 | 0.7.1 |
| --- | --- | --- |
| objective | +0xd5d | +0xe46 |
| `sync_follower` | +0xd5a | +0xe42 |
| Morgard record None byte | +0xaab | +0xb8b |
| Morgard lock tag (dword) | +0x838 | +0x8f8 |
| `obj_released` (Morgard) | +0xd51 | +0xe39 |
| `window_intent` (Morgard) | +0xd4b | +0xe33 |
| `obj_pred_dpt[1]` | +0xd10 | +0xdf0 |
| `obj_commit_at[1]` | +0xd40 | not read (guess +0xe20) |
| `hunt_call_pending[1]` | +0xd49 | not read (guess +0xe31) |
| player +0x2c0 | +0x2c0 | +0x2c0 |

Also log each teammate's hp % and the kind-0 object +0x1a8 (Morgard
present).

The log tells which gate refuses:
- an objective or a higher pick;
- the lock;
- the roll;
- fewer than 3 healthy teammates (an honest refusal: nothing to fix);
- an unknown gate inside `0xeb1730`.

It also shows whether the controlled athlete's own brain is the
publisher. Guess: the player's brain still plans. `simulation.rs` only
replaces the input, and nothing read here skips that brain's cascade,
but the native step hook was not checked for that.

### Sites on 0.7.1 (`bd011c42…`)

Read from the code. The pairs are matched by shared panic locations
(file and line), by call structure and by the instruction bytes
quoted. The AI functions are not in `function-map-0.7.0-to-0.7.1.json`.

| Role | 0.7.0 | 0.7.1 | Evidence |
| --- | --- | --- | --- |
| Cascade (play part) | `0xec4090` | `0xea62c0` (publisher pick `0xeb1430`) | docs/migration-0.7.1.md |
| Body 1 | `0xeb9e60` | `0xea0800` | called at `0xea9bd1`; 0.77 location match |
| Body 2 | `0xebf4d0` | `0xeaacf0` | called at `0xea9e03`; calls the commit and the Serpen start |
| Cascade → body 2 call | `0xec82f0` | `0xea9e03` | same eight-argument shape |
| **Commit** | `0xeb4a00` | `0xe9ab70` | record store `0x102` at +0xb68+k·0x20 (`0xe9b81a`); tag `add eax, 0x11` (`0xe9b853`); rebuild locations :1481, :1572, :1621 |
| Commit calls in body 2 | `0xec21ce`, `0xec2b0b` | `0xeaf922`, `0xeafc79` | |
| Publisher test before it | `0xec2ad1` `cmp [rsi+0xd5a],0` | `0xeafc3b` `cmp [rsi+0xe42],0` | |
| **Hesitation test and call** | `0xeb4a4e`, `0xeb4abd` → `0x18c3470` | `0xe9abbe`, `0xe9ac31` → `0x14a7ae0` | bytes `41 80 b8 c0 02 00 00 01`; function map |
| **Lock gate and its calls** | `0xec3510`; `0xeb4dad`, `0xeb514f`, `0xeb19a5` | `0xeb08b0`; `0xe9af23`, `0xe9b2aa`, `0xe97148` | 0.7.1 body: `cmp qword [rax+rcx+0x8b8], 1` |
| **Direct hunt commit** | `0xeb1730` | `0xe96e90` | called 6 times from the commit and once from the cascade on both versions; Hunt record through `0xeb0680` |
| Morgard-timer comparison | `0xec2c88` | `0xeafde5` | `cmp [rdx+side·8+0x240], 10·clock` |
| Serpen start (`epic.rs`) | `0xeabda0` (call `0xec2ca6`) | `0xe91050` (call `0xeafe07`) | exact location match |
| Enemy count, `remain`, eligibility, sit-out, record writer | `0xead280`, `0xeb06c0`, `0xeadc20`, `0xeb0bb0`, `0xec32e0` | `0xe92650`, `0xe95de0`, `0xe92ff0`, `0xe962d0`, `0xeb0680` | location match 0.6 to 0.94 |
| Serpen and Morgard handlers | `0xeb7060`, `0xeb7770` | `0xe9d8b0`, `0xe9e010` | `SIGNAL_REASON_SERPEN` lies in `0xe9d8b0` |
| Chat status (`obs.rs`) | `0xe74370`; brain +0x1080..+0x10a8 | `0xe78b50`; brain +0x1288..+0x12b0 | stores read; the plan tag at +0x1868 |
| AI-status event 0x1a | `0x18d97a0` @ `0x18db9d2` | `0x1965230` @ `0x1967102` | function map |
| Chat pipeline entry, evaluator | `0x1880930`, `0x1883140` | `0x18cc060`, `0x18cea70` | function map; 29/30 locations |

Unchanged (read from the code): the kind-0 object is still sim +0xf078
(`SIGNAL_ENV_KIND0_BODY`), and the commit's reads of +0x1a8, +0x1d8 and
+0x240 are the same offsets.

**The layout did not shift uniformly** (read from the code): the brain's
records moved +0xe0, `window_intent` +0xe8, the say record +0x208 and
the plan +0x1c8.

**0.7.1 differs inside the commit:**
- The structure is the same: the hesitation, the Morgard and Serpen
  loop, the commits.
- It calls four functions 0.7.0's does not: `0xe9e8f0`, `0xe9e6e0`,
  `0xe99040` (`simulation.rs`) and `0xe9a480` (`ai_utils.rs`).
- They were not read. The gate tables of section 2 are 0.7.0's.

*Superseded 2026-11-05 (second pass, section 7):* three of the four are
0.7.0's own checks at new addresses. Only `0xe9a480` is new.

## 6. Not read

- The remaining tests of the direct hunt commit `0xeb1730` (section 2,
  step 5), and why the Morgard iteration calls it with k = 0.
- Whose units the `obj_pred_*` fight model counts
  (`0xec6154`..`0xec64b9`, `0x10e04d0`), and so whether lever 1 can work.
- Who sets the lock (TeamPlan +0x7f8 and +0x838, 0x40 bytes each), and
  what `0xece0c0` and `0xecdf30` count.
- Player +0x2c0 (the hesitation switch): `runner.rs:559` clears it for
  one player; its other writer was not found.
- `0xeac130` and `0xeb8040` in full. Guess: `0xeb8040` is a two-team
  strength estimate around the pit, built from unit methods +0xf8,
  +0x168 and +0x28 and from hp. Also the mask `0xeb34f0` and the
  "stall" commit's geometry.
- The two per-side words behind `window_intent` (AI context +0x2d8,
  +0x2e8 and +0x2f8, plus side·8).
- What config +0x1370 is (guess: the Morgard minion buff duration) and
  whether index 0 is the side that took Morgard.
- The chat pipeline's rule that chooses `call.morgard`, the replies and
  the speaker. Also whether `TeamPlan.signals` reach it (`0xf10bf0`),
  game event 0x19's content, and the game-view resolver's enum values.
- 0.7.1's new calls inside the commit, and the 0.7.1 offsets marked
  "not read" in the probe table.
- Whether game event 0x15, made from `scene_feedback.rs`'s list, is the
  unknown writer of the shared block (+0xd8 and the kind-5/6 team
  scenes). A lead for investigation-team-ai.md section 31.
  - *Superseded 2026-11-05 (section 9):* the writer of shared +0xd8 is
    the game's blackboard (`blackboard.rs`, 0.7.0 `0x18ba720`, 0.7.1
    `0x14a2370`). Whether event 0x15 feeds the blackboard's team scenes
    was not read.
- The Morgard handler `0xeb7770` and builder `0xed1ae0` site by site.

Scripts (scratch only, not in git): `ann2.py`, `callers.py`, `jt.py`,
`insnbytes.py`, `strs.py`, `strat.py`, `vt.py` (copied from the
earlier pass); new `path.py` (reachability inside a function),
`setcalls.py` (objective-setter calls with their values), `immstores.py`
and `opscan.py` (stores of an immediate; operands with an offset),
`fmtarr.py` (TeamPlan field names from its Debug formatter),
`evpush.py` (who pushes a game event tag), `locrefs.py`, `locsig.py`,
`locfuzzy.py` (panic-location maps and cross-version matching),
`keyref.py` (who uses a chat key), `kstr.py` (UTF-8 labels).

---

# Second pass (2026-11-05): the remaining checks, the controlled brain, the publisher, the probe

This pass answers the author's choice "A": first a probe build that only
logs, then a one-instruction bypass only at the checks that actually
refuse a ping. It also answers a question from the author: can the
athlete the user controls be made the publisher while a ping window is
active?

It was reading only; nothing was played. Addresses are for 0.7.1 (the
live version) unless marked 0.7.0. Labels are as in the first pass.

## 7. The remaining checks of the commit

### Three of 0.7.1's "four new calls" are old checks

Read from the code. Each one sits where 0.7.0 called an old function, is
called with the same arguments, and its result is used the same way.

| 0.7.1 call | Site in `0xe9ab70` | Same as 0.7.0 | How it was matched |
| --- | --- | --- | --- |
| `0xe9e8f0` | `0xe9afb1` | `0xeb8040` (two-team strength) | followed by `cmp rax, rdx; jae` and the three shared words compared with −2, as at `0xeb4e34` |
| `0xe9e6e0` | `0xe9b01f`, `0xe9b1df` | `0xeb7e30` (travel-time list of the teammates allowed to go) | the same out-buffer and tag-byte arguments; followed by the `remain` call `0xe95de0` |
| `0xe99040` | `0xe9b307`, `0xe9b6f3` | `0xeb34f0` (teammate mask) | the same `{0x100, 1}` and `{0x101, 2}` stack buffers, and the result's bits are counted the same way |
| `0xe9a480` (`ai_utils.rs:838`) | `0xe9b740`, `0xe9bd7d`, `0xe9c2ef` | **new** | It runs before each commit's record write. It stores a u64 and the tag 0x10 into a 24-byte entry at TeamPlan +0x520 + k·0x18 (`0xe9b758`). |

Guess: `0xe9a480` is an arrival or path estimate kept per monster. It is
not a gate: no branch follows its result.

### The direct hunt commit (0.7.0 `0xeb1730`, 0.7.1 `0xe96e90`)

**When it runs** (read from the code):
- The uncontested Morgard start is the call after the loop: 0.7.0
  `0xeb54a4`; 0.7.1 `0xe9b60e` (`edx = 1`, `r8d = 0`). The Serpen one
  follows: `0xeb54e4` / `0xe9b64e`.
- The Morgard iteration also calls it once with k = 0 (Serpen), at
  0.7.0 `0xeb5402` and 0.7.1 `0xe9b56c` (`xor edx, edx`, `r8d = 1`).
  - This happens when the cut commit was not taken because the slack is
    over 4 s.
  - Guess: "Morgard is not worth it now; see whether Serpen can be
    hunted straight away". Why the code does this was not read further.

**Its order of tests**, k = 1, flag 0 (read from the code, 0.7.0
`0xeb17b0`..`0xeb2053`). Any refusal leaves through `0xeb23a7` or
`0xeb23f8`, which return false.

| # | Test | Refuses when |
| --- | --- | --- |
| 1 | Mode and presence (`0xeb17b0`..`0xeb17f1`) | The mode is 1 to 6, or Morgard is not present (kind-0 object +0x1a8 is 0) |
| 2 | `window_intent[1]` (`0xeb198b`) | It is 2 (never true for Morgard) |
| 3 | The lock gate (`0xeb19a5`; 0.7.1 `0xe97148`) | The lock is set and the numbers have not swung (section 2) |
| 4 | Travel list (`0xeb19d5`, then `0xeb1a09`..`0xeb1a25`) | Fewer than 3 allowed teammates, or the third one needs more than 20 s |
| 5 | A fight model of those teammates at the monster: `0xf8f850` (`objective_handlers.rs:1206`, filtered by the "allowed" test `0xeadc20`), then `0x10e17f0`, which calls the fight model `0x10e04d0` (`fight_check.rs`) | Not a refusal by itself. Its flag decides which branch the commit takes. Guess: "can these teammates kill it or win there". |
| 6 | Mask `0xeb34f0` (`simulation.rs`, units): a bit per allowed teammate; `r12` = their count | It feeds 7 and 9 |
| 7 | Enemies going for it, `0xead280` (`0xeb1f5d`) | More than 2 |
| 8 | `0xeb3370`: each lane's word on the AI context (+0x2d8 + lane·0x10 + side·8) is at least 3 | If it fails, the commit goes on to test 9 without test 8's fight check. Guess: the three towers of each lane are still standing. |
| 8b | `0xeb25f0` (when 8 passes): fight model plus travel list | Sets the "strong" flag `cl` |
| 9 | When the mask is not empty: the needed count = `0xeb2510` (Serpen early rule; 0 for Morgard, guess) + the mask count. Compare with the count of teammates within 20 s. | Enough teammates go straight to 10 |
| 9b | (flag 0 only) `0xeb4390` (`objective_handlers.rs:951..957`, uses the mask) | Refuses if it is true and `cl` is not set |
| 10 | Final: commit if `cl` is set, else commit only if `0xeaefb0` (`ai_utils.rs:787`) agrees | `0xeaefb0` false |

Only tests 1 to 4 and 7 were read in full. The meaning of 5, 8b, 9b and
10 is a guess: fight and threat estimates.

**How a probe can tell the hunt commit refused.**
- Tests 1 to 4 can be computed from fields (section 10): Morgard present
  and the mode; the lock tag (+0x8f8); the teammates' hp (50 % or more)
  and their distance; `obj_released`.
- Tests 5 to 10 cannot be read from memory.
  - Their combined result is visible: after the decision, is the
    Morgard record still None (+0xb8b), or Some with phase 3 Hunt
    (+0xb88), with `hunt_call_pending` +0xe31 = 1?
  - Which of them refused needs read-only call-site hooks: the return of
    the call at `0xe9b60e`, then the sub-calls if needed (section 10).

### The commit's other refusals, and how a probe can tell each

| Refusal | Visible from fields at the step hook | Needs a read-only call-site hook |
| --- | --- | --- |
| The publisher holds an objective, or a higher pick fired | objective (TeamPlan +0xe46) is not 0xff after its decision | No |
| Not the publisher | `sync_follower` (+0xe42) is 1 | No |
| Morgard down, or mode 1 to 6 | kind-0 object +0x1a8; receiver mode | No |
| The roll (player +0x2c0 == 1) | player +0x2c0 says only whether the roll **can** run | Yes: the return of `call 0x14a7ae0` at `0xe9ac31` |
| The lock | Tag +0x8f8 == 0 means the gate passes. When it is set, the result depends on `0xece0c0` and `0xecdf30`. | Yes, if the tag is set: the calls of `0xeb08b0` at `0xe9af23`, `0xe9b2aa`, `0xe97148` |
| Fewer than 3 healthy teammates | units' hp and max hp; `obj_released` +0xe38 | No (approximation: the "allowed" test also uses shared +0xf16 and the sit-out roll) |
| The direct hunt tests 5 to 10 | outcome only | Yes: `0xe9b60e` (return) |
| Did the commit run at all, and what did it return | Indirect: `obj_commit_at[1]` (+0xe28) == this tick; the record changed | Yes, for a direct answer: `0xeafc79` and `0xeaf922` (body 2's two calls; return in `al`) |

## 8. Does the controlled athlete's brain still plan?

**Yes. The mod skips nothing.**

Read from the code, in the mod:
- The step hook (`windows/signal_hook.rs`) replaces the per-player AI
  step's call to the broadcast. 0.7.1: `SIGNAL_STEP_CALL` at
  `0x10244f7` in the step `0x1024470`.
  - It calls the game's broadcast first and returns its result
    unchanged.
  - Only then does it observe, inside `catch_unwind`, on the viewed
    match's worker thread, once per brain and tick.
  - It never returns early for the game.
- `ping_step.rs` acts only on the controlled athlete's teammates.
- `simulation.rs`'s `think` (the SDK per-player AI) receives the game's
  own input (`base`) and may replace it. It does not stop the game's AI
  from running.
- The movement and combat hooks (`movement.rs`, `combat.rs`) act on the
  input dispatcher, after the AI.

Read from the code, in the game (0.7.1 step `0x1024470`):
1. The broadcast, with the step hook (`0x10244f7`, context
   `[rbp+0x120]`).
2. The planner wrapper `0xe54080` (`0x1024640`, the same context in
   `r8`) → `0xe3a040` → the publisher pick and cascade `0xeb1430`.
3. The chat status `0xe78b50` (`0x1024678`).

So every brain, the controlled one included, runs its handler, its
cascade and its team decision at each AI step. Its plan and chat status
are computed as for any AI athlete; only its unit's input is the
player's.

**How the step hook knows the controlled athlete** (read from the code,
`signal_call.rs` `step_owner`, `Owners::step`):
- Each brain is keyed by side and index: player +0x820
  (`SIGNAL_PLAYER_SIDE`) and player +0x8b0 (`SIGNAL_PLAYER_INDEX`).
- Its champion is player +0x8 (`SIGNAL_PLAYER_ENTITY`). It is matched
  against the SDK roster's controlled champion, and the match gives
  `controlled_brain()` = (side, index).
- The index is the slot number the publisher rule uses (the pick
  compares shared +0x80 with player +0x8b0, `0xeb1921`).

## 9. The publisher on 0.7.1

### The pick (`0xeb8490`, called from `0xeb1430` at `0xeb1917`)

Read from the code:

```
shared = [ctx + 0x10] + side * 0xf18
if shared.byte[+0x78] != 0:       found, slot = shared.qword[+0x80]
else:                            lowest present unit slot whose bit in
                                 shared.byte[+0xf15] is clear
                                 (0.7.0: +0xe9d), else "none"
```

- `sync_follower` (TeamPlan +0xe42) = 1 unless the pick found a slot
  equal to this brain's index: `mov byte [rsi+0xe42], al` at
  `0xeb1933`, written once per decision before the cascade.
- 0.7.0 is the same: `0xeceb50`, written at `0xec45cb`.

### Who writes shared +0x78/+0x80 and the mask: the game's blackboard

Read from the code. 0.7.0 `0x18ba720`, 0.7.1 `0x14a2370`
(`game-core/src/simulation/game/blackboard.rs`). It is called from the
simulation's AI phase (0.7.0 `0x18d97a0` at `0x18deccb`; 0.7.1
`0x1965230` at `0x196a456`), once for each side, in a loop after the
code that calls the players' AI. It rebuilds that side's shared block
from the brains' outputs.

1. **It reads the old publisher**: flag = +0x78, slot = +0x80
   (`0x14a240d`, `0x14a2417`).
2. **It publishes the record from that slot only.**
   - For the player whose index equals the old slot, when the flag is
     set (`cmp [rbp+0x208], rbx` at `0x14a2ad3`), it takes that brain's
     `sync_out` through agent vtable +0xb0 (`0x14a2af5`).
   - It copies it into shared +0xd8 (0x160 bytes, `0x14a2b08`).
   - Read from the code: **this is the writer of the shared
     `ObjSceneSync`** that the first pass and investigation-team-ai.md
     section 31 listed as unknown.
3. **The masks.** +0xf15 gets one bit per slot whose per-player record
   (+0x880 + slot·0x20) holds 4 (`0x14a32c8`.., stored at `0x14a32e6`).
   +0xf16 = that mask with more bits (`0x14a333e`). Guess: 4 means dead
   or recalling.
4. **The new publisher.**
   - If the old one is still present and not masked, it stays
     (sticky).
   - Otherwise a slot is chosen **at random** among the present,
     unmasked ones, seeded by the tick, the side and the match seed
     (`0x14a349c`..).
   - Written as +0x78 = 1, +0x80 = slot (`0x14a352b`, `0x14a352f`).

**What this changes** (read from the code):
- After the first rebuild +0x78 is always 1, so every brain's pick
  simply reads +0x80. The "lowest present slot" branch only covers the
  start of a match.
- *Superseded 2026-11-05:* investigation-team-ai.md section 28's "the
  publisher is the lowest roster slot … With the player at slot 2 this
  is usually slot 0", and this document's section 1 "normally the lowest
  living slot". The publisher is whoever the blackboard last chose, and
  it changes only when that athlete dies or is masked.

**Two brains acting as publisher in one tick.**
- Read from the code: only the brain whose index equals shared +0x80
  (as it was before the rebuild) has its `sync_out` copied. Any other
  brain that packed a `sync_out` (because its own `sync_follower` read
  0) is ignored, and its record is lost at its next mirror.
- So changing one brain's `sync_follower` alone, by a hook at the
  pick's result or the `+0xe42` test, would **not** make it publish: the
  blackboard would still copy the old publisher's record.

### The two designs

| | (a) Act on the current publisher's decision | (b) Make the controlled athlete the publisher while a window is active |
| --- | --- | --- |
| How | Bypasses (roll, lock, direct hunt) fire when the brain at the hook is the pinged side's publisher (its `sync_follower` 0, or its index == shared +0x80). | In the existing step hook, during the **controlled brain's own** step (before its planner), write shared +0x78 = 1 and +0x80 = its index. Its pick in the same step then finds itself, and the blackboard copies its `sync_out` at the end of the tick. When the window ends, write the old slot back (or clear +0x78 and let the game choose at random). Bypasses then fire only on the controlled brain. |
| New native sites | Only the bypass hooks (1 per refusing check) | **No new hook** for the switch itself (a data write from the existing hook), plus the same bypass hooks |
| New anchors | Per bypass about 2 | For the switch about 6: `0xeb849e` `48 8b 42 10` (shared base at context +0x10), `0xeb84a2` `4c 69 c9 18 0f 00 00` (stride), `0xeb84ad` `42 80 7c 08 78 00` (flag), `0xeb84b5` `49 8b 90 80 00 00 00` (slot), `0x14a2ad3` and `0x14a2b08` (the blackboard copies from that slot), `0x14a352b` and `0x14a352f` (it rewrites them). Plus about 2 per bypass. |
| AGENTS.md ("turns away anything that is not the controlled athlete before taking a lock") | Acts inside a teammate's decision. It can still keep the rule's letter (an atomic window flag and the publisher test before anything else, no lock), but it is the exception the rule tries to avoid. | **Fits**: every hook turns away every brain except the controlled athlete's first. |
| What the game does by itself | The team's real publisher decides, with its own position and health; the play is the AI's. | The player's own athlete makes the team's call: its plan becomes the hunt plan, its chat status changes (guess: the call line comes from the user's athlete), and teammates follow through the mirror. Fits "play as one athlete". |
| Risks | The publisher may be any slot and may change at a death. A bypass on the wrong brain is harmless (followers' commits are dropped). | **The publisher runs the whole play** (0.7.1: 9 publisher-only tests in body 1 `0xea0800`, 6 in the cascade, 2 in body 2), and its own unit is the player's. Guess: if the player walks away, the publisher's own rules may disband or stall the play. The old publisher may also commit in the same tick before the switch; that record is dropped. If the controlled slot is masked (+0xf15), the next rebuild picks someone else at random, so the write must be repeated at each of its steps. Not read: whether +0x80 is used for anything besides `ObjSceneSync`. **To confirm in the probe:** that the step hook's context +0x10 is the shared base the pick uses. *Superseded 2026-11-06 (section 14): it is not; the pick's context is the step's fourth argument.* |

**Recommendation: (b), after the probe.**
- It is the smallest native change: no new hook for the switch. It obeys
  the AGENTS.md rule, and the call is literally the user's athlete's,
  which suits the direction.
- It keeps the game's real play machinery.
- The cost of the publisher switch is about 6 anchors. Each bypass the
  probe shows to be needed adds 1 hook and about 2 anchors.
- What stays a guess: that the play runs well with a player-driven
  publisher.
- The probe should log the switch candidate's fields (shared +0x78,
  +0x80, +0xf15) so the second build can be judged against them.

## 10. The probe list for 0.7.1

Read at the existing step hook. Each brain's step is logged only during
a Take window, and only for the pinged side. Offsets are TeamPlan-
relative (TeamPlan = brain +0xe8, `SIGNAL_TEAM_PLAN`) unless marked
brain, player, kind-0 object or shared. The step hook runs **before**
the brain's planner, so it shows the brain's previous decision; the next
step shows the result.

### On every brain of the pinged side

| # | Field | Offset, size | Meaning | 0.7.1 anchor (RVA, bytes) |
| --- | --- | --- | --- | --- |
| 1 | side, index | player +0x820 u64, +0x8b0 u32 | who; controlled or not | existing `SIGNAL_PLAYER_SIDE`/`INDEX` |
| 2 | `sync_follower` | +0xe42 u8 | 0 = this brain published last decision | `0xeb1933` `88 86 42 0e 00 00` |
| 3 | objective | +0xe46 (3 bytes) | 0xff = none; a held objective blocks the commit | existing `SIGNAL_OBJECTIVE` |
| 4 | Morgard record None byte, phase, battle | +0xb8b u8, +0xb88 u8, +0xb89 u8 | 2 = no play; phase 2 Assemble, 3 Hunt | `0xeb18e7` `80 be 8b 0b 00 00 02`, `0xeb18f0` `80 be 88 0b 00 00 03`; the commit's store `0xe9b81a` `c7 84 01 68 0b 00 00 02 01 00 00` |
| 5 | Morgard lock tag | +0x8f8 u32 (the 0x40-byte lock at +0x8f8) | 1 = locked | `0xeb1e88` `83 be f8 08 00 00 01`; gate `0xeb08cd` `48 83 bc 08 b8 08 00 00 01` |
| 6 | `window_intent[1]` | +0xe33 u8 | 0, 1, 3 for Morgard | `0xe9af66` `80 bc 0e 32 0e 00 00 02` |
| 7 | `obj_released[1]` | +0xe39 u8 (bit per slot) | released teammates are not allowed to go | `0xe93028` `0f b6 8c 11 38 0e 00 00` |
| 8 | `obj_pred_dpt[1]` | +0xdf0 u64 | 0 = `remain` infinite (contest and cut cannot fire) | `0xe9b4f3` `48 83 bc d6 e8 0d 00 00 00` |
| 9 | `obj_enemy_gather_since[1]` | +0xde0 u64 | −1 = no enemies seen going for it | `0xe92668` `48 8b 8c c1 d8 0d 00 00` |
| 10 | `obj_commit_at[1]` | +0xe28 u64 | == the tick of a commit (all kinds) | `0xe9b934` `49 89 84 ca 20 0e 00 00` |
| 11 | arrive, deadline, quorum [1] | +0xdc0, +0xdb0, +0xdd0 u64 | written by a commit | `0xe9b893` `48 89 84 d1 b8 0d 00 00`, `0xe9b8ac` `48 89 84 d1 a8 0d 00 00`, `0xe9b8b4` `48 c7 84 d1 c8 0d 00 00 03 00 00 00` |
| 12 | `hunt_call_pending[1]` | +0xe31 u8 | 1 = the direct hunt commit fired | `0xe97ca2` `c6 84 16 30 0e 00 00 01` |
| 13 | `TeamPlan.signals` length | +0xaa8 u64 (pointer +0xaa0, 24-byte entries) | a new tag 20 entry = MorgardHunt pushed | `0xe9b829` `48 8b b9 a8 0a 00 00`, `0xe9b878` `48 89 b9 a8 0a 00 00` |
| 14 | the hesitation switch | player +0x2c0 u8 | 1 = the roll can refuse | `0xe9abbe` `41 80 b8 c0 02 00 00 01` |
| 15 | big plan tag | brain +0x1868 u64 | 11 = EpicHuntAndPoke (the Morgard hunt plan) | existing `SIGNAL_BIG_PLAN`; `0xe78be2` `4c 8b a1 68 18 00 00` |
| 16 | chat status, current and pending | brain +0x1288 u8 (+0x1289 sub, +0x1290 u64 aux, +0x1298 flag); pending +0x12a0 u8, +0x12b0 u8 (2 = none) | 7 = on the Morgard hunt; flag = near the pit with hp ≥ 50 % | `0xe78ded` `40 88 a9 88 12 00 00`, `0xe78e07` `40 88 a9 a0 12 00 00`, `0xe78e1b` `88 81 b0 12 00 00` |
| 17 | own unit hp, max hp, position | units table, existing | healthy ≥ 50 %; distance to the pit | existing `SIGNAL_SIM_UNITS`, `SIGNAL_UNIT_HP`, `SIGNAL_UNIT_MAX_HP`, `SIGNAL_UNIT_POS` |

### Once per step for the side (any brain's step will do)

| # | Field | Offset, size | Meaning | 0.7.1 anchor |
| --- | --- | --- | --- | --- |
| 18 | Morgard present, its spawn tick | kind-0 object +0x1a8 u64, +0x1b0 u64 | present / when | existing `SIGNAL_ENV_OBJECT`, `SIGNAL_SPAWN_TICK`; `0xeafce3` `48 83 ba a8 01 00 00 00` |
| 19 | the Morgard timer for the side | kind-0 object +0x240 + side·8 u64 | over 10 s means the Serpen-or-push rule runs instead | `0xeafde5` `48 39 84 fa 40 02 00 00` |
| 20 | shared base | context +0x10, stride 0xf18 by side | **to confirm**: that the step hook's second argument is the context the pick uses. *Superseded 2026-11-06 (section 14): wrong object (dev2 crashed); use the step's fourth argument.* | `0xeb849e` `48 8b 42 10`, `0xeb84a2` `4c 69 c9 18 0f 00 00` |
| 21 | publisher flag, slot | shared +0x78 u8, +0x80 u64 | which index publishes | `0xeb84ad` `42 80 7c 08 78 00`, `0xeb84b5` `49 8b 90 80 00 00 00` |
| 22 | masks | shared +0xf15 u8, +0xf16 u8 | masked slots cannot publish (+0xf15) or go (+0xf16) | `0xeb84e3` `41 f6 80 15 0f 00 00 01`; writer `0x14a32e6` `88 86 15 0f 00 00` |
| 23 | the shared sync tag, Morgard record None byte | shared +0xd8 u64 (−1 = None), +0x193 u8 | what every brain mirrors | `0xeb194e` `4d 8b 94 01 d8 00 00 00`; +0x193 read at `0xeb1a19` |

That is 23 entries, about 30 offsets; about 22 new anchors, the rest
are already in the 0.7.1 profile. No new hook is needed for any of them.

**Questions the fields cannot answer.** Each would need a read-only
call-site hook: replace the call, call the original, log its return,
change nothing.
- Did body 2 call the commit, and what did it return: `0xeafc79` and
  `0xeaf922` (`e8 f2 ae fe ff`, `e8 49 b2 fe ff`).
- Did the roll refuse: `0xe9ac31` (`e8 aa ce 60 00`).
- Did the lock gate refuse (only when tag 5 is set): `0xe9af23`,
  `0xe9b2aa`, `0xe97148`.
- Did the direct hunt commit refuse: `0xe9b60e`. Which of its tests 5
  to 10 refused would need its sub-calls in a later round.

Recommended minimum: field-only first. A refusal then shows as "the
publisher was free, not locked, ≥ 3 teammates healthy and allowed,
Morgard up, and no commit". Add the two body-2 call sites and
`0xe9ac31` (3 hooks) only if the field log leaves the cause open.

## 11. Not read in this pass

- The meaning of the direct hunt commit's tests 5 to 10 (`0xf8f850`,
  `0x10e17f0`, `0xeb25f0`, `0xeb4390`, `0xeaefb0`), and why the Morgard
  iteration tries Serpen (k = 0).
- `0xe9a480` (0.7.1's one new call in the commit).
- What per-player record value 4 (shared +0x880 + slot·0x20) means;
  whether shared +0x80 is used for anything besides `ObjSceneSync`.
- Whether `0xe3a040` passes the step's context unchanged to the pick
  (the probe's item 20).
- How the publisher-only steps of body 1 behave when the publisher's
  unit is driven by the player (design b).
- The exact order, inside one simulation tick, of the players' AI steps
  and the blackboard rebuild. Read from the code: the rebuild loop comes
  after the code that calls the players' AI in `0x1965230`. Whether
  every player's step runs in that same call was not traced.

Scripts added in this pass (scratch only): `memcpy160.py` (copies of a
given size). The rest are as in section 6.

---

# Third pass (2026-11-06): the refusals in the dev3 probe log

This pass reads the code again (0.7.1) against the author's 1.7.3-dev3
match. The log is `probe.log`, the lines starting `PING probe`.

**Seen in game** (the author's match, 1.7.3-dev3, game 0.7.1), as
logged:
- Brain 2, the controlled athlete, was the publisher most of the match.
- In the Morgard windows n=11, 12, 14 and 17 every commit attempt
  failed: commit site a returned 0, the roll passed, the direct hunt
  returned 0. At the same time: lock 0, `gather` −1, `dpt` 0, and
  `window_intent` 1.
- n=22 committed Serpen during a Morgard ping.
- n=26 committed Morgard through the direct hunt.
- n=31, a Serpen ping, committed Morgard, and the chat said "Let's take
  Morgard".

Everything else here is **read from the code** or a **guess**.

## 12. The direct hunt commit on 0.7.1, and which test refused

### 0.7.1 keeps its own refusal record

Read from the code. 0.7.1's direct hunt `0xe96e90` writes **why** it
refused into the team plan, per monster k (0 Serpen, 1 Morgard):

| Field (TeamPlan-relative) | Size | Meaning |
| --- | --- | --- |
| +0x4f8 + k·0x10 | u64 | the tick of the last answer |
| +0x500 + k·0x10 | u8 | the reason code (table below) |
| +0x501 + k·0x10 | u8 | detail, for codes 6, 9, 10, 11, 12: the count of teammates in reach |
| +0x502 + k·0x10 | u8 | detail: the mask count (codes 9 to 12) |

So for Morgard read +0x508 (tick), +0x510 (code), +0x511, +0x512. A
plain field read at the step hook tells exactly which test refused, with
no new hook. None of it is in the dev3 log.

| Code | Written at | Test that failed (k = 1, flag 0 unless noted) |
| --- | --- | --- |
| 1 | `0xe970ff` | The monster is not present, or the mode is 1 to 6 (`0xe96f40` `cmp [rdx+0x1a8], 0`) |
| 2 | `0xe9725a` | Serpen only: `early_serpen` == Giveup before the first Serpen |
| 3 | `0xe97334` | Serpen only: the Morgard-timer rule `0x10a6f80` says no |
| 4 | `0xe970df` | `window_intent[k]` == 2 (`0xe970c1`) |
| 5 | `0xe971ef` | The lock gate `0xeb08b0` refused (`0xe97148`) |
| 6 | `0xe97312` | Fewer than 3 allowed teammates reach the pit within `T` (20 s with flag 0; `0xe971c2` `cmp [rax+0x10], r15` on the third arrival). The detail byte is the count in reach. |
| 7 | `0xe97582` | The monster's unit could not be looked up (environment slot 0x208) |
| 8 | `0xe97864` | Only when the fight model's flag is set: kill time + 4 s + the third arrival + travel exceeds the caller's limit (`0xe97845` `cmp rdx, rcx`) |
| 9 | `0xe97a3f` | More than 2 enemies going for it (`0xe92650`, `0xe97a16` `cmp eax, 2`) |
| 10 | `0xe979f6` | The mask holds bits and the teammates in reach are fewer than 2 + the mask count (`0xe979b5` `cmp rdi, rcx`). Then `0xe99ee0` (`objective_handlers.rs:1072..1078`) said yes, and the "strong" flag is not set. |
| 11 | `0xe97ffe` | The final strength check `0xe945c0` (`ai_utils.rs:838`) said no while the "strong" flag is not set (`0xe97bc0`) |
| 12 | `0xe97bdc` | **Success**: the commit was made. Detail: teammates in reach, mask count. |
| 13 | `0xe9b666` (in the commit `0xe9ab70`) | Serpen only: written after the loop when neither direct hunt committed |

**The "strong" flag** (`[rbp+0x550]`):
- Read from the code: it is set only through `0xe98140` (`0xe97a9c`,
  the 0.7.0 `0xeb25f0` twin). That call is reached only when the lane
  test `0xe98ec0` passes (`0xe97a5e`).
- The lane test (the 0.7.0 `0xeb3370` twin) requires every lane's word
  on the AI context (+0x2d8 + lane·0x10 + side·8) to be at least 3.
- Guess: those words count standing towers.

### Which test most likely refused in n=11 to 17

Read from the log and the code together:
- Codes 1, 2, 3, 4, 5 and 7 are ruled out by the logged fields: Morgard
  present, lock 0, `window_intent` 1, mode 0. Code 9 is ruled out by
  `gather` −1: the enemy count reads 0 when `obj_enemy_gather_since` is
  −1 (`0xe92650` entry, read from the code).
- Code 6 is unlikely. At least 3 teammates had hp ≥ 50 % within
  700 units of the rally point, which is under 20 s of travel (guess).
  Brain 4 was under 50 % in n=11 to 14, and brain 3 in n=14 to 17, so
  the count was 3 or 4.
- Code 8 needs the fight model's flag; not knowable from this log.
- The remaining ones are **11** (the final strength check
  `0xe945c0` said no) and **10** (the mask path).
  - In n=26, the commit that worked, all five were healthy at the pit on
    the hunt plans.
  - In n=11 to 17, two teammates were recalling (plan 8) or low.
  - Guess, ranked: 11, then 10, then 6.
  - The next probe reads the record above and settles it.

### The smallest bypass

The aim: during a Take Morgard window, on the controlled athlete's brain
only, let the direct hunt commit Morgard while keeping all its own
writes. Those writes are the Hunt record (`0xeb0680`), `hunt_call_pending`,
arrival, deadline, quorum 3, the plan rebuild (`0xe96c40` and the rest),
and the success record 12.

1. **Main site: the final strength check.** Replace `call 0xe945c0` at
   `0xe97bb1` (`e8 0a ca ff ff`).
   - The stub returns 1 when all hold: a Morgard window is active;
     `rdx` (k, set by `mov rdx, r10` at `0xe97ba7`, `4c 89 d2`) is 1;
     and `r9` (the player state, `mov r9, [rbp+0x608]` at `0xe97baa`,
     `4c 8b 8d 08 06 00 00`) has the controlled athlete's side and index
     (player +0x820, +0x8b0).
   - Otherwise it calls the original.
   - This turns refusal 11 into a commit.
   - Anchors: the call site with its target, the target's prologue, the
     two argument setups, and the code-11 store `0xe97ffe` `b1 0b` as a
     guard. **About 4 anchors, 1 hook.**
2. **Only if the probe shows code 10:** replace `call 0xe99ee0` at
   `0xe97ac8` (`e8 13 24 00 00`) so it returns 0 under the same
   conditions. The direct hunt then falls through to the final check,
   which site 1 answers. About 3 more anchors, 1 more hook.
3. **Not to bypass:** codes 6, 8 and 9 (too few teammates, cannot finish
   in time, enemies contesting). They are the game's honest refusals, in
   line with "human-like refusal".

Design (b) of section 9 is assumed: the controlled athlete is the
publisher. The log shows it already was, most of the match (seen in
game).

**Follow-up probe** (no new hook): read the refusal record at +0x4f8
and +0x508 (k = 0 and 1) at every step of a window.
- Anchors: `0xe970df` `66 42 c7 84 26 00 05 00 00 04 00` (code 4, k-indexed
  `[rsi+r12+0x500]`) and `0xe9730a` `48 89 84 0e f8 04 00 00` (the
  tick).
- Also the kill-time record at TeamPlan +0x570 + k·0x10 (tick u64,
  +0x578 u16 kill time in seconds, +0x57a u16 capped at 60000), written
  at `0xe97601`..`0xe97612` from the fight model. It shows what the AI
  thinks the team's kill time is.

## 13. The Serpen detour

**Why the Morgard pass tries Serpen** (read from the code, 0.7.1
`0xe9b4b9`..`0xe9b56c`; 0.7.0 `0xeb535a`..`0xeb5402`). In the Morgard
iteration's normal path:
1. The slack is `remain` minus the q-th arrival.
2. If the slack is 4 s or less (`0xe9b4ed` `jbe 0xe9bce2`), the cut
   commit for **Morgard** is made.
3. Otherwise, with k = 1 (`0xe9b513` `cmp rdx, 1`), it calls the direct
   hunt for **Serpen** (`0xe9b56c`: `xor edx, edx`, `r8d = 1`), with the
   limit `T` = max(20 s, `remain`).
   - If that commits, the commit function returns true for Serpen.
   - Guess: "Morgard is in no hurry (lots of slack), so take Serpen in
     the meantime". Code 3 and the Serpen-only checks still apply.

**n=22 fits this exactly.**
- Read from the log: `obj_pred_dpt[1]` = 6652 had been set at t=16489,
  when the enemies were seen going for Morgard (`gather` set at the same
  tick). It was still set at t=16991, after they left (`gather` −1
  again).
- So `remain` was finite and the slack large, and the detour committed
  Serpen.
- Read from the code: the dev3 probe did not hook `0xe9b56c`, so no
  `hunt` line appears for that commit. The probe's `hunt` hook sits only
  on the post-loop Morgard call `0xe9b60e`, and `commit ret=1` was
  logged alone.
- Guess: `obj_pred_dpt` measures damage the AI expects on the monster at
  the pit, including the enemy's. It stays after they leave until the
  cascade clears it (`0xec61b8`.. on 0.7.0: after 12 s of idleness).

**Keeping each ping on its monster** (smallest changes; all three wrap
the same function, the direct hunt `0xe96e90`, so they share its
prologue anchor):

| Ping | Site | Stub behaviour (controlled brain, window active) | Effect |
| --- | --- | --- | --- |
| Take Morgard | `0xe9b56c` `e8 1f b9 ff ff` (the detour) | return 0 | The Morgard pass falls through instead of going to Serpen. The post-loop Morgard direct hunt (`0xe9b60e`) then runs, with the section 12 bypass. |
| Take Serpen | `0xe9b60e` `e8 7d b8 ff ff` (post-loop Morgard direct hunt) | return 0 | The Serpen direct hunt after it (`0xe9b64e`) gets its turn (seen: n=31 committed Morgard here). |
| Take Serpen | the Morgard iteration's presence test in the commit (0.7.0 `0xeb4c4b`; its 0.7.1 site was not placed) | treat Morgard as absent | Only needed if Morgard's cut, gather or stall commit fires during a Serpen ping. Guess: rare, because each needs Morgard's `remain` to be finite. |

Cost: 2 call-site hooks, about 3 anchors (the two call sites with their
target, the target's prologue). Read from the code: the Serpen iteration
(k = 0) can still commit Serpen through its own contest or cut path
during a Morgard ping. Guess: rare, for the same reason.

## 14. The publisher pick and the shared block

**The pick reads no captain and no athlete stats** (read from the code,
0.7.1 `0x14a3344`..`0x14a352f`). Its inputs are:
- the old flag and slot (+0x78, +0x80);
- presence: each slot's unit pointer in the side's units table
  (`[rbp+0x2b8]`);
- one mask, the per-player "record = 4" bits (+0xf15) or'ed with two
  masks built during the same rebuild from team-scene members
  (`[rbp+0x278]`, `[rbp+0x280]`, filled at `0x14a2d75`.. while the
  team scenes are written). Guess: slots busy in another team play;
- the tick, the side and the match seed (`[ctx+0x1c0]`), for the random
  choice.
- Seen in game: brain 2 publishing most of the match, consistent with a
  sticky publisher that is re-picked only when it is missing or masked.
- Guess: the captain plays no part.

**Where the real shared block is.** Read from the code (0.7.1):
- The per-player step `0x1024470` is called as `step(brain, context,
  player, pair)`.
  - The fourth argument (`r9`) is saved in `rsi` (`0x1024496`
    `4c 89 ce`). Its `[0]` is the simulation object the hook receives,
    and its `[+8]` is the receiver.
  - It is passed as the planner's fifth argument: `0x102462e`
    `48 89 74 24 20` → `0xe54080` (`0xe5414f`, its `[rbp+0x280]`) →
    `0xe3a040`'s `[rbp+0x2fd0]` → the pick function `0xeb1430`
    `[rsp+0x230]` (`0xeb1471`, `0xeb190c`).
- So the pick's context is the step's **fourth** argument, and the
  shared blocks are at `[pair + 0x10]`.
- **Superseded 2026-11-06:**
  - section 9's "to confirm: the step hook's context +0x10 is the shared
    base", and section 10 item 20 ("context +0x10").
  - Seen in game (dev2): reading the hook's second argument +0x10
    crashed the game.
  - Read from the code: that argument is the step's `rdx`, a different
    object.
- **The step hook does not receive `pair` itself.** It gets `[pair]` as
  "simulation" and `[pair+8]` as "receiver" (`0x10244d4`..`0x10244f4`).
- **The cheapest way to reach it:** when the step hook is entered at
  `0x10244f7`, the step's `rsi` register still holds `pair`.
  - `rsi` is callee-saved and the step does not change it between
    `0x1024496` and the call.
  - A few-instruction entry shim that saves `rsi` before the Rust hook
    runs would give the shared base as `[rsi + 0x10]` + side · 0xf18.
  - Anchors: `0x1024496` and the existing `SIGNAL_STEP_ARGUMENTS`.
  - Guess until tried. It depends on no instruction between `0x1024496`
    and `0x10244f7` writing `rsi`; that is read from the code for 0.7.1
    only.

## 15. Corrections and open items from this pass

**Superseded 2026-11-06:**
- Section 12 ("The direct hunt commit") replaces section 7's 0.7.0 test
  table for 0.7.1 decisions: 0.7.1 numbers its refusals.
- Section 10's probe list: add the refusal record (+0x4f8..+0x512) and
  the kill-time record (+0x570..+0x57b). Item 20's offset is wrong
  (section 14).

**Open:**
- Which of codes 10 and 11 refused in n=11 to 17 (the next probe reads
  it).
- What `0xe945c0` and `0xe98140` weigh.
- What the AI-context lane words are.
- Whose damage `obj_pred_dpt` counts.
- The 0.7.1 site of the Morgard presence test inside the commit.
- Whether the `rsi` shim is acceptable under AGENTS.md (it is still a
  change at the existing hook, no new site).

Scripts: none new. The log was read with grep.

## 16. As built (1.7.3-dev4 to dev6, 2026-11-06)

- **dev4 and dev5, seen in game by the author on 0.7.1.** With refusals 9,
  10 and 11 answered and both detours to Serpen not run, every Take
  Morgard ping committed the team to Morgard (the dev5 log: 56 commits in
  four windows; the game's own threat check said yes and its strength
  check no every time). The author: "It works well." The only refusal left
  in the log was 6 (fewer than 3 teammates in reach).
- **Superseded 2026-11-06:** "Leave codes 6, 8 and 9 alone" (section 12).
  The author asked for 8 and 9 to be bypassed too ("starting objective
  itself is a way to bait out the enemy team and force a fight"); 8 is
  never asked on the direct Morgard hunt after the loop (its flag argument
  is 0, read from the code at `0xe9b5fa`); 10 was bypassed in dev5 after
  the dev4 log showed it refused every ping.
- **Read from the dev4 log; the mask's meaning is a guess:** refusal 10's
  mask count was 4 or 5 on every refused ping and 3 on the game's own
  commit; the mask likely counts the enemies who could contest.
- **dev6:** the probe became the team call (`native_adapter/team_call.rs`,
  `windows/team_call.rs`, `CALL_*` anchors); one commit per ping; Take
  Serpen through the same answers; no walk and no strategy for a Take at a
  pit (they remain for a Defend and where the call is not built).

## 17. What can still refuse a Take at a pit (1.7.3, game 0.7.1)

Read from the code unless marked; the answer codes are the direct hunt's
(`PING call … refused why=code/…` in probe.log).

**The commit is never asked** (no `PING call` line for the ping):
- the team's publisher is busy with something more urgent: the game's own
  play already running, defending the base or a lane, a nexus push, the
  8 s after a fight, a gank or tower-push window, a comeback pick;
- the publisher's hesitation roll says "not now" (stat-based, seeded;
  never seen refusing in the logs).

**The commit is asked and refuses** (kept on purpose):
- 1: the monster is not up (or the match is in a mode 1 to 6);
- 2: Serpen before its first spawn with the team strategy on Giveup (the
  ping sets Must for 20 s, so only if that write failed);
- 3: Serpen while a team's Morgard buff timer runs (the game's
  Serpen-or-push rule); *superseded 2026-11-18 (1.7.5-dev1): answered for
  the ping, see below*;
- 4: "too late": the predicted time until the monster dies is shorter than
  the third teammate's arrival plus 2 s (Serpen; guess: the enemy is
  already on it);
- 5: the lock after a failed or abandoned play there, until the numbers
  swing our way;
- 6: fewer than 3 teammates can reach the pit within 20 s (alive, hp 50 %
  or more, not released or masked; before the first Serpen the top laner
  counts only with `early_serpen_top`, which the ping sets);
- 7: the monster's unit could not be found;
- 13: Serpen: no direct hunt committed (after the others). *Superseded
  2026-11-29 for 0.7.4 (section 19): the publisher's hesitation roll said
  "not now"; 0.7.1 not rechecked.*

**Answered for the ping, so they no longer refuse:** 9 (more than 2
enemies coming), 10 (the threat check when outnumbered), 11 (the final
strength check), 3 (the Serpen-or-push rule, since 1.7.5-dev1), and the
detours to the other monster. 8 (kill time) is
never asked on this path.

**On 0.7.0**, or when the hooks did not go in, a Take uses the team
strategy and the walk (1.7.2), with its own answers.

## 18. Refusal 3 answered for the ping (1.7.5-dev1, game 0.7.1 and 0.7.2)

Read from the code on 2026-11-18. Seen in game before the change: the
author's Serpen pings on 0.7.2 (1.7.4) were refused with code 3 in three of
four windows (`PING call … refused why=3/0/0`) while the teammates stayed in
mid lane (the author: "they sometimes rather stand in midlane, do nothing
and just look at the enemy in midlane instead of follow my calls to rush
Serpen").

- **Where code 3 is decided:** inside the direct hunt, one yes/no call
  before the record checks: 0.7.2 `0xea03fa` → `0xeced00`, 0.7.1
  `0xe970b4` → `0x10a6f80` (the same function, 96 % aligned, the same
  opening bytes), four register arguments (the team plan in `r9`), `test
  al, al; je` to the code-3 store (0.7.2 `0xea0734`, 0.7.1 `0xe97334`). It
  is skipped by the game in the receiver modes of mask `0x1a1` when the
  team plan's word at `+0xe88` (0.7.1 `+0xde8`) is set. The same function
  has three other callers (the team play and a sibling), which are not
  hooked.
- **The hook** (`windows/team_call.rs` `rule_hook`): the game's answer is
  called first and noted (`own_rule=` in the `PING call` lines), then
  answered true while the window's force is on, as the threat and strength
  checks are.
- **Still refusing:** 1 (not up), 4 ("too late": decided from a per-monster
  state byte in the team plan, `+0xed2 + k` on 0.7.2, not a call; not
  answered), 5, 6, 7, 13, and the "not asked" case (the publisher busy).

## 19. Before a spawn, and the rows (1.7.11-dev2, game 0.7.4)

Read from the code on 2026-11-29 (game 0.7.4) unless marked. The author's
request: a Take ping up to 15 s before a spawn means "prepare for the
objective", and the rows should not read "no" for a refusal that clears by
itself.

**The game never commits before a spawn.**
- Body 2's second commit call (site b, `0xebffd4`) runs only while the
  monster is not up and spawns in 7 to 12 s, with the same arguments as
  site a: the commit cannot tell them apart.
- The commit loop `0xeacdc0` skips a monster that is not up without a code
  (Morgard `0xeacfd7`, `0xead006`; Serpen `0xead02f`, `0xead14f`). The
  direct hunt `0xea8ba0` stores code 1 at `0xea8e7c` for the same tests.
  Neither reads a spawn tick.
- So a ping 15 s before a spawn met code 1 (or 13) until the spawn, then
  had about 5 s of its 20 s window left.

**Code 13 on 0.7.4** is written for both monsters at `0xead898..0xead8c6`
when the hesitation roll `0x1be7010` says "not now" (`js` at `0xeace8b`),
the commit's only code-13 store.

**The game's own "set up and wait".**
- The play record of monster k (Serpen 0, Morgard 1) is at team plan +
  `0xb50` + k * 0x20; its phase byte (+ 0x18) is 1 Setup, 2 Assemble, 3
  Hunt; + 0x1b = 2 means no record. Body 1's record player `0xeb2160`
  turns a live record into the objective {k xor 1, phase, battle}.
- The record writer `0xec0b80` (0.7.3 `0xec5270`, the same bytes) takes
  (team plan, k, phase): it clears the lock, calls `0xea7390` only when a
  play was flagged, flags the play and writes the record.
- The early Serpen setup (body 1 `0xeb7cd0`, state byte + `0xee9`) calls it
  with phase 1 when Serpen spawns within 12 s, before the first Serpen
  only, and ends at a commit, a deadline (+ `0xe48`, spawn + 44 s) or a
  spawn moving further away.
- The Morgard handler `0xeafac0` and the Serpen handler `0xeaf300` keep a
  phase-1 objective while the monster is not up and spawns within 15 s
  (dropped beyond, reasons 0x24 and 0x21); with the monster up, the Morgard
  handler moves on to the hunt (`0xeb0008..0xeb00ca`).
- Not read: whether phase 1 makes the athletes walk to the rally point
  (guess: the plan builder, `0xfd9540` reads Morgard's rally point), what
  `0xea7390`, `0xeb1830` and `0xfd9540` decide, what ends a planted Setup
  the window never commits (the Morgard-buff Setup `0xea2f20` sets no
  deadline either).

**Built in 1.7.11-dev2.**
- Prepare: during a Take window, inside the pinged side's publisher's
  commit call, once per window, when the pinged monster is not up, spawns
  within 15 s and the team has no record for it, the mod calls the record
  writer with phase 1 (`PING call ... setup pit=...` in probe.log). The
  window then lasts until 20 s after the spawn, and so does the early
  Serpen rule the ping lifts.
- The rows: declined at once only on 2, 5 or 7; any other refusal keeps
  them waiting until a commit or the window's end; while waiting they stay
  up for the window.
- Needs a test in game: whether the athletes go to the pit and wait, and
  whether the team commits at the spawn.

## 20. Prepare removed; "already on it" (1.7.11-dev3)

**Seen in game (the author, 1.7.11-dev2, game 0.7.4):** a Take Serpen
pinged 9 s before its spawn: "they waited for 20s and refused". The log:
`setup pit=serpen`, one commit call refused with 1 before the spawn, then
no commit call for the rest of the window (`calls=2`). A Take pinged while
the team already took the monster stayed waiting.

**Read from the code (0.7.4), why:**
- The cascade `0xec2020` runs body 1 `0xeb7cd0`, whose record player
  `0xeb2160` returns true whenever a record was live, and body 2 (the only
  caller of the commit, `0xebffd4`, `0xec049c`) is then skipped. A planted
  Setup, like any running play, silences the commit the window answers.
- At the spawn the monster's handler (Serpen `0xeaf300` at `0xeaf894`,
  Morgard `0xeafac0` at `0xeb0008`) asks two checks of its own (`0xeb1830`
  with `0xed3d90` or `0xfd9540`) before the hunt; refused, the team stays
  in Setup. What they check was not read. Answering them would need two
  hooks per monster.
- The early Serpen machine's gate (`0xebb14f..0xebb43e`): its state byte
  + `0xee9` is set to 2 every decision outside the first Serpen window, so
  it cannot drive a planted Setup.
- The objective (brain + `SIGNAL_OBJECTIVE`, the team plan's + `0xee6`): tag
  0 Morgard, 1 Serpen; phase 1 Setup, 2 Assemble, 3 Hunt.

**Decided by the author (2026-11-29):** no more hooks; prepare removed
("remove"). **Superseded:** section 19's "Built in 1.7.11-dev2" prepare.

**Built in 1.7.11-dev3.** A Take before a spawn only waits: its window lasts
until 20 s after the spawn, where the commit is answered as for a monster
up. When a brain on the pinged side already holds the pinged monster as
its objective (phase 1 to 3), the rows read accepted at once
(`PING call ... already pit=... phase=...`).

## 21. "Already on it" not seen; a 10 s call (1.7.11-dev4)

**Seen in game (the author, 1.7.11-dev3, game 0.7.4):** "already on it"
still failed. The log: the team committed to Serpen at t=16198 (window
3); a new Take Serpen at t=16630 (window 4) met no commit call until
t=17198 (a play ran, as section 20 says), then 81 calls refused with 1;
no `already` line, so no brain on the pinged side showed objective tag 1
with phase 1 to 3 at the steps the hook saw. Why is not known (guesses:
the play is held elsewhere than the objective, the tag or phase values
differ on 0.7.4, or the objective is unset at the hook's moment).

**Built in 1.7.11-dev4.** "On it" also when the team's play record for
the monster is live (the record's None byte not 2, team plan + 0xb6b +
k * 0x20, `CALL_RECORD_NONE`); each brain's view (objective, record None
byte, big plan raw tag) is logged once per window (`PING call n=... view
...`). The big plan is logged only: its tags' numbering on 0.7.4 was not
read. The author: "20s are too long for an answer": the call is 10 s (after
the spawn for a monster not up); the ping row's countdown runs over the
call and stops at the team's first answer.

**Seen in game (the author, 1.7.11-dev4, 2026-11-30, game 0.7.4):** "already
on it", the 10 s countdown and a ping before a spawn passed. In the log the
match came from the play record in all three cases (`record_none=1`), while
the objective was empty (`0xff/0`): during the team's own Serpen play the
brains hold no objective, which is why dev3's check never matched. The big
plan read 12 in two of them and 0 in one (guess: 12 is SerpenHuntAndPoke,
as section 11's table numbers it).

## 22. Who comes to a committed play, and what stops it (0.7.4, 2026-12-01)

**Seen in game (the author, 1.7.12, game 0.7.4):** a Take Serpen was
answered "on it", the team did not come at once, the enemy zoned the player
off, a Defend ping brought nobody. **The log:** committed at t=7445 (the
game's own answers: 3 enemies, a threat); the bot laner's and the support's
big plan became 12 within 0.3 s; a second Take at t=7886 read "already";
the Defend's walks ended by the pit-area enemy rule after 72, 146 and 225
ticks. Nothing logged the jungler's and the top laner's plans.

Read from the code on 0.7.4 unless marked.

**The record's bytes** (the writer `0xec0b80`, the commit's `0x102` store
at `0xeada74`): + 0x18 phase, + 0x19 with_battle, + 0x1a stance_grind,
+ 0x1b take_born, where 2 means no record (field names: team-ai section
27). A commit and a Setup both write take_born 0 and with_battle 1. So
`record_none=0` in the dev4 lines says nothing about the phase.
**Rejected 2026-12-01:** "0 means not ready to fight".

**Who joins a Serpen hunt** (the plan builder's `0xed58a0`, 0.7.0
`0xed4520`; Hunt and Assemble):
1. Slot 0 before the first Serpen also needs `early_serpen_top`.
2. Not released from the play (team plan + 0xed8, a bit per slot), not
   masked (shared + 0x100b).
3. `0xea3720`: false when, for an enemy within 250 units of the pit that
   the team sees or saw in the last 2 s, or heads there by its last known
   objective, `0xf17640` is true. That compares two results of the
   simulated duel `0xf1a100` with one second. **Guess:** "this enemy kills
   me fast, whether I fight or leave".
4. `0xea4fe0` (the own team's skills near the pit, then a fight model).
   When false, someone over 250 units away does not go with less than
   half health, or with more than two other teammates at half health or
   more: a recall (guess: raw plan 8) or nothing.
5. **The common arrival:** nobody leaves before now + their own travel +
   2 s reaches `obj_arrive_at` (team plan + 0xe58 + 8k, `0xed64b7`). The
   near ones stay in lane until the slowest needed one is as close.
6. **The quorum:** slot 1 (guess: the jungler) goes then. For the others:
   the enemies counted for the pit plus one, at least 3, at most 5
   (`0xeaccf0`, `0xed6529`); the athletes of the side with half health or
   more who are allowed (`0xeda6e0`) are listed with their travel time, and
   only the first that many go (`0xed6652`; guess: sorted by time,
   `0xed66ef`). The loop takes all five slots, **the controlled one
   included**: a player at the pit takes one of the three places.
Anything else returns no plan, and the builder falls back to the lane.

**What ends it** (body 1 `0xeb2160`, the Serpen handler `0xeaf300`):
- After `obj_deadline` (+ 0xe48 + 8k) the handler turns Hunt into Setup
  when its first count of `0xeb0390` is below the second (guess: our
  strength near the pit against theirs), unless the monster is at 30 %
  health or less (guess on the percentage's reading).
- Body 1 removes the record with a stop note (+ 0x550 + 16k: the tick, then
  a code): 1 (`0xeb5b4a`, after `0xea6000`), 2 (`0xeb5cb9`), 3 the deadline
  passed (`0xeb61ce`), 4 `0xea32b0` said no (`0xeb70a1`), 5 `0xea4420`
  found nobody (`0xeb6f98`). Codes 1, 2, 4 and 5 were not read further.

**What this says about the match (guess):** points 5 and 6 fit "did not
come immediately" and "only some come"; point 3 fits "still not here" once
the enemy zoned the pit. Which of them it was needs the watch lines
(`PING watch`, 1.7.13-dev1).

**Levers, none built:**
- A: during a Take's play, the quorum counted as five (the one call
  `0xeaccf0` at `0xed6524` for Serpen, and Morgard's twin, not looked up):
  one hook per monster.
- B: the arrival taken as now for the pinged play: a write into the team
  plan, or a hook at the compare.
- C: no hook: the mod's walk (as for a Defend) brings the ones whose plan
  is not the hunt, then hands them back at the pit. They may be turned
  back by point 3 or 6 there.

## 23. Five Take calls with the watch (1.7.13-dev1, game 0.7.4, 2026-12-01)

**Seen in game (the author):** "It feels better, but due to the randomness
in a match, I can't for sure tell". The log's five calls (two matches):

| Ping | What the log shows |
| --- | --- |
| n=2 Serpen, t=8056 | Already gathering (Assemble): "on it". Top, jungler and the player's own AI on plan 12; the bot duo, 142 and 185 units away, stayed on plan 3 until t=8460..8520, about 5 s before the common arrival, as section 22 point 5 reads. The record and the monster were gone by t=8580..8640, up to 4 enemies seen in the area. |
| n=6 Serpen, t=15922 | Committed (own_threat=1, changed). All four on plan 12 within 0.6 s. **Stopped by the game at t=16060, code 2**, no enemy seen in the area; the plans went back to lane and the walkers turned round for 3 s; the game committed again by itself by t=16260; gone (up=0) by t=17040 with three at the pit. |
| n=8 Morgard, t=21000 | Every plan 13 (AttackNexus): the commit was never asked, the rows "no". |
| n=13 Serpen, pinged 8.8 s before its spawn | Committed at the spawn; all five on plan 12; gone by t=16560. |
| n=17 Serpen, pinged 5.4 s before its spawn | Committed 0.1 s after the spawn (own_threat=1, changed); all five on plan 12, four of them 617 to 735 units away; gone by t=24300 before the far ones arrived. |

The log does not say which team killed a monster. No Defend at a pit was
pinged: the new walk rule is not exercised.

**Section 22 point 6 weakened:** nobody was left out of a hunt with an
enemy count of 0 to 2 in the area. The count `0xeaccf0` asks the clock word
times 12 (`0xed650f`), so it is not the enemies at the pit (guess: those
who could be there within 12 s), and the quorum is then usually all five.

**Stop code 2, read from the code (0.7.4):** while a record is in phase 3
Hunt, with take_born set (`[rbp+0x7c7]`, loaded from + 0xb6b at
`0xeb21b0`) and team plan + 0xee2 clear, body 1 asks **the strength check
`0xea6240` again at each decision** (`0xeb4fa4`, the same function the Take
window answers at the commit, `CALL_STRENGTH`); false, then asks
`0xeaa330`; both false end the play with code 2 (`0xeb4fd5` to
`0xeb5bb4`). The window stops steering at the commit, so this answer is the
game's own.

**Lever D (built in 1.7.13-dev2, 2026-12-02: `CALL_HOLD_SITE`; 0.7.3's
call is `0xeb93c0`; k is the second argument, the player state the
fourth, `0xea6c8a`; superseded: "not built"):** hold that answer for the pinged monster while the
ping's 10 s last: one call-site hook (`0xeb4fa4`). It only fits a play stopped with code 2.

**A Defend at a pit (the author, 1.7.13-dev1, game 0.7.4, 2026-12-02):
seen in game, "it went well, my team came".** The log (Serpen, t about 7640;
Normal logging keeps the `PING` lines): four walkers, let go by an enemy
within 120 units of each after 2.4 s (support), 3.7 s (jungler), 4.1 s (bot)
and 6.0 s (top); up to 4 enemies seen in the area from about 2 s on; the
plans then read 0 and 1 (Battle) for most of the next ten seconds, all five
within 230 units; afterwards four went on with plan 12 and the record ended
at t=9420. The old rule would have let the first three go by about 2.7 s.
**Not shown:** that the new rule made the difference: the team already held
a Serpen play when the ping came (records live, plan 12 on the top and bot laners).

## 24. The hold in game, refusal 4 and a hunt that walks away (1.7.13-dev2, 2026-12-02)

**Seen in game (the author, game 0.7.4):** "Take doesn't seem to always
works. Retreat work tho, despite teammate refuses the call." The log is
kept in `research/logs/dev2/`.

- **The hold never acted** (`held=0` in every window): no play was called
  off with code 2 during a window.
- **Refusal 4 for 19 s** (pings n=5, 6, 10, 11, t=16157 to 17305): Serpen
  up, the team's record none, the player 60 to 110 units from the pit, the
  teammates 150 to 600, 0 or 1 enemy seen; every commit call refused with
  4, then committed at t=17305 without a change by the mod.
- **A committed hunt that walked away** (n=11, after t=17640): plan 12 and
  record phase Hunt on four, while their distances grew from 21 to 49 to
  140 to 617 units, 0 to 2 enemies seen. Guess: SerpenHuntAndPoke's own
  `flee` (`0xee9c40`, not read).
- **Retreat:** the drive's rows read "no" (`drive ended ... why=own_plan
  result=Declined plan=12`) while the walk-back (`disengage ... end
  why=window replaced=300`) moved them for its 5 s.

**Refusal 4, read from the code (0.7.4):** the direct hunt refuses when
`window_intent[k]` (team plan + 0xed2 + k, `0xea8e19`) is 2. Body 1
(`0xeb9ba0`, loop `0xeb9bb8`) writes it for Serpen: with Serpen up and no
record, when enough teammates may go (`0xea4420` over 2), it lists them
(`0xeb0180`) and sets 2 when, with at least three, the monster's predicted
time left (from `obj_pred_dpt`, team plan + 0xe88; none when nobody damages
it) is shorter than the third one's arrival plus 2 s (`0xeb9d5f` to
`0xeb9dd1`). Otherwise 1 or 3. **Guess:** someone was hitting Serpen, the
player perhaps, so the team judged it would be dead before they arrived.
Normal logging does not show the player's attacks or Serpen's health.

## 25. The hunt plan's update, and levers for refusal 4 (0.7.4, 2026-12-02)

Read from the code, partly. The author chose the line: "the call goes
through, and teammates may still say no for reasons the row shows"; the
hold stays.

**SerpenHuntAndPoke's update** is `0x1188c20` (its panic locations name
`game-ai/src/plan/big_plan/serpen/hunt_and_poke.rs`; `0x1188a00` builds
it, called from the builder at `0xed5e37`). Its first part, `0x1188d0c` to
`0x1188fb4`:
- it ends the plan (returns `0x8000000000000003`) when the slot's
  `obj_released` bit (team plan + 0xed8) is set (`0x1188f2d`, `0x1188f42`),
  or when `0xea57a0` says no after `0xea7c30` and `0x107cad0` (guess: the
  "can we win here" and own-health tests);
- `0xea7c30` reads `window_intent` (+ 0xed2, + 0xed3) and the arrivals (+
  0xe58, + 0xe60), the same "too late" ingredients;
- in phase 2 (Assemble) it holds back (`0x8000000000000010`) while the
  common arrival is not reached (`0x1188f80`).
**Not read:** the rest (from `0x1188fb4`, 4 KB), where the `flee` fields
are used. So why the n=11 hunters walked away while still on plan 12 is
open. The hold does not reach it: it is the plan's own moving, not a stop.

**Refusal 4, levers (none built):**
- It is a byte compare in the direct hunt (`cmp byte [rdi + r8 + 0xed2],
  2` at `0xea8e19`), not a call, so no call-site hook fits. Answering it
  would mean patching that instruction (AGENTS.md allows one instruction per
  hook) or the writer in body 1 (`0xeb9dd1`, `mov al, 2`).
- Under the author's line it is a refusal with a reason: shown as "too
  late" on the row rather than lifted. The watch's `monster=` and `dpt=`
  (1.7.13-dev3) say first whether it is the player's own damage.

## 26. dev3 in game: the hold acts, "too late" with no predicted damage (2026-12-02)

**Seen in game (the author, 1.7.13-dev3, game 0.7.4):** "Tested." The log
(`research/logs/dev3/`):
- **The hold acted:** ping n=1 (Serpen, the player alone at it, its health
  97 to 93 %) was refused with 4, committed 1.8 s later
  (`own_strength=0`, changed), then **held 14 times** in its 10 s: the
  game would have called it off. All five went on plan 12 within 2 s and
  walked in (from 570 to 76 units). After the window it stopped with code 2
  at t=8544 (Serpen at 31 %, 3 to 4 enemies seen), then gathered again.
- **Refusal 4 with `dpt=0`:** section 24's reading needs a predicted damage
  for its "too late" path; here it was 0. So 4 has another path among the
  `al = 2` sites of body 1 (`0xeba250`, `0xeba2e1`, `0xeba30f`, `0xeba422`,
  not read). **Superseded in part:** section 24's "Guess: someone was hitting
  Serpen" is not shown; the player was hitting it, but the prediction it
  names was not set.
- Retreat: every row yes; Morgard n=12, 13 to one teammate refused with 6
  (fewer than 3 in reach) and 1 (not up), the game's own reasons.
- **Frame rate:** the match averaged 63.9 fps (worst 10 s: 54), the mod
  0.42 ms a frame; 1.7.12 on 2026-12-01: 66.9 fps, 0.51 ms. Nothing in this
  log points at the build.
