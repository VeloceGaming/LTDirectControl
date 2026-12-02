# Game 0.8.0 Beta 1: migration record

Game 0.8.0 Beta 1 reached the author's Steam install on 2026-12-02 (beta
branch, build 27076465). The author's go-ahead for step 1: one development
build for 0.7.3, 0.7.4 and 0.8.0 Beta 1, every family except the shop and
the item readers; 0.7.3 stays supported ("Wait don't drop 0.7.3").

Claims are labelled as in AGENTS.md: seen in game, read from the code,
guess, rejected.

## 1. What the update is

- **Baseline (seen in game, the author, 2026-12-02 13:17):** 1.7.13-dev3 on
  0.8.0 Beta 1, an Exhibition match: `INIT game=0.8.0 abi=13`, `NATIVE
  install ok=false Executable fingerprint differs; no hooks installed`, the
  match played through Lineup, StadiumEntrance, Match and InGame normally.
- **Copy:** `research/game-builds/0.8.0b1` (`tools/patch_migration.py
  snapshot`, 41 files verified). The executable grew from 94.5 MB (0.7.4)
  to 101.9 MB.
- **SDK:** `base_version` 0.8.0, `ABI_LEVEL` 11 to 13 (12:
  `save_namespace_ready`, `champion_roster_ready`, `may_bonus_range` and
  `range_bonus`; 13: a notice for the set MVP highlight replay). The
  interface is append-only and a mod declares `BASELINE_ABI_LEVEL` (1) by
  default, so one DLL built on the 0.8.0 SDK still loads on 0.7.3 and 0.7.4
  (read from the SDK, `entry.rs`, `lib.rs` rule 4). `tools/prepare_sdk.py`
  ran clean against it; the old `sdk/` copy (0.6.5) is kept in
  `research/sdk-backup-0.6.5`.
- **Patch notes** (2026-12-02): 8 new champions, an item overhaul (seven
  lines of five tiers, effect items, a Support line), position effects
  reworked, match AI changes, a set MVP highlight replay after each set,
  Exhibition on the title screen, play roles. See the patch note on Steam.

## 2. The draft

`tools/draft_version.py --old 0.7.4 --new 0.8.0b1`:

| Run | Functions mapped | layout.rs addresses exact / likely / unknown | Profile anchors exact / likely / unknown |
| --- | --- | --- | --- |
| First, from the compare report alone | 234 | 713 / 61 / 142 | 6 / 170 / 221 |
| Seeded with 2,757 location pairs | 5,378 | 696 / 124 / 96 | 17 / 164 / 215 |

**Location seeds (new, 2026-12-02):** a Rust function references the
`Location` records (file, line, column) of its own panics. A function whose
set of referenced locations and strings is unique in both builds is the same
function; where lines moved, the same files and columns with the same
strings. 2,757 pairs in 6 s; the 21 that the first map also had all agree.
The script is `research/game-builds/locseeds.py` (local). 3,704 of the 5,378
mapped functions are instruction for instruction equal; the hooked ones are
mostly not: the match engine, items and the AI were rewritten, as the patch
notes say.

Left by feature (profile anchors, before review): camera 3 unknown, combat
9, entity fields 14, movement 1, session 9, stat rules 12, tooltips 45,
pings and team AI 115; the shop's 6 stay off in step 1.

## 3. Review, family by family

Each line: the anchor, the 0.8.0 Beta 1 address, and what was read.

### Session

- `WORKER_SITE` 0x86166c, `WORKER_ORIGINAL` 0x88d430 (read from the code):
  the same call in the mapped caller (0xb84490 -> 0x861130), the same four
  register arguments; the caller's frame slots moved by 8 and it no longer
  stores one byte argument (`[rbp+0x1b6f]`) before the call. The worker
  function's prologue is identical.
- `VIEW_SITE` 0xeb1b90, `VIEW_ORIGINAL` 0x98bcb0 (read from the code): the
  same call, the same seven arguments from the frame (slots moved by about
  0x1d0); the callee is in the map (0xd24e80 -> 0x98bcb0).
- `INPUT_SITE` 0xee10a9, `INPUT_ORIGINAL` 0xe1a210 (read from the code):
  seven arguments in both, three on the stack (the callee reads them at
  `rbp+0x170/0x178/0x180`, 0.7.4 `+0x180/0x188/0x190`). 0.7.4's caller set
  `xmm3` (the hook's `dt`); 0.8.0 does not, and neither callee reads `xmm3`
  or `r9` before writing it, so `dt` is passed through unread.
- `WORKER_EXTRA_BYTES_0` 0x8618b2, `VIEW_DELAY_BYTES_0` 0x86123d (read from
  the code): the same instructions in the mapped worker caller.
- `VIEW_LAYOUT_PAUSE` 0x98be1b (exact).

### The full battlefield and vision (camera family)

- **The UI config grew by 0x40 bytes (read from the code):** the native
  layout toggle reads `+0x9274` (0.7.4 `+0x9234`) and the announcement
  bindings `+0x9273` (`+0x9233`). `VIEW_LAYOUT_UI_WIDE_BINDING` is
  `lea rdx, [rcx + 0x9274]` at 0x30ee3a9 (and 0x30ee3e5), in 0x30ee1d0,
  the function `VIEW_LAYOUT_CONTROLS_HIDE` (0x30f2624),
  `VIEW_LAYOUT_ANNOUNCE_*` and `VIEW_LAYOUT_KILLS_*` were drafted into, with
  the same instructions. The wide announcement and kill-feed functions the
  two calls reach are 0x31daf00 and 0x31db1b0 (0.7.4 0x2973430, 0x29736e0;
  no unwind data of their own, found through the calls).
- **The camera data grew too:** the follow flag `+0x2f8` is `+0x338` in the
  camera update 0x2f308c0 (0.7.4 0x239ece0). The update was restructured:
  0.7.4 read the flag once into `ebx` (`VIEW_LAYOUT_FOLLOW_SNAP_READ`,
  7 bytes); 0.8.0 reads it into `r13d` in three branches (0x2f30965,
  0x2f309ce, 0x2f30b04, 8 bytes each) and writes it at 0x2f31369 (the
  write's shape is unchanged). The snap test (`cmp edx, 1` after the
  mode read) is still to be found. **Open:** the hook takes one read; three
  reads mean a different hook shape.
- `VIEW_LAYOUT_COMPACT_SIDE` 0x2f366a6, `VISION_RENDER_FIELD` 0x2f33f5f,
  `VISION_FOG_ARGUMENT` 0x2f339ab, `VISION_UI_FIELD` 0x30ee62a,
  `VIEW_LAYOUT_NATIVE_TOGGLE` 0xe1b74d (with `+0x9274`),
  `VIEW_LAYOUT_INGAME_ARGUMENT` 0xeb1aa6, `VIEW_LAYOUT_INGAME_NODE_ARGUMENT`
  0xeb1b29 (read from the code): the same instructions and fields.
- **Open:** `ENTITY_BORROW_GETTER` changed shape (0.8.0 reaches the entity
  through a table at `+0x330` and a virtual call at `+0x58`, not the
  `+0x208` getter and the `+0x658` position); `DIRECT_STEP_PROLOGUE` has a
  different prologue (to confirm by its callers); `VIEW_LAYOUT_UI_DOWNCAST`,
  `VIEW_LAYOUT_UI_CONFIG_LINK`, `VIEW_LAYOUT_FULL_WIDTH` not yet placed.

### The unit record moved (all families)

**Read from the code, 2026-12-02:** the game's unit (entity) record grew.
Evidence: `tools/field_shifts.py` over 400 mapped function pairs that read
`+0x658` (`research/game-builds/field-shifts-0.7.4-to-0.8.0b1.txt`), and a
count of paired reads in the whole executable: `[r + X]` then `[r + X+8]`
is most common at `X = 0x658` on 0.7.4 (1814) and at `X = 0x6e0` on 0.8.0
(2137); 0.8.0 has no `+0x658` position pair left in the unit code.

Majority votes for the fields the shared hook code reads (old -> new,
instructions agreeing), then **each confirmed by instructions that read the
unit in both versions** (below the table):

| Old | New | Votes | What the mod reads there |
| --- | --- | --- | --- |
| 0x68 | 0xc8 | 210 | kind (15 = champion) |
| 0x70, 0x78, 0x80 | 0xd0, 0xd8, 0xe0 (guess: +0x60) | 45 / 5 / 5 | action, its two words |
| 0xb0, 0xb8, 0xc0, 0xc8 | 0x110, 0x118, 0x120, 0x128 | few | attack cooldown, skill cooldowns |
| 0x2a0, 0x2a8, 0x2b0 | to read | | the action queue |
| 0x2c0, 0x2c8 | 0x320, 0x328 | 10 / 10 | the effect list |
| 0x3f4 | 0x46c | 22 | attack speed |
| 0x430 | to read | | level bonus |
| 0x488, 0x498, 0x4a0, 0x4a8 | 0x500, 0x510, 0x518, 0x520 | 65 / 5 / 7 / 4 | attack metadata, ranges, start |
| 0x4b4, 0x4b8, 0x4c0 | 0x52c, 0x530, 0x538 | 3 / 82 / 56 | attack kind, timing, skill metadata |
| 0x4f8, 0x530 | 0x570, 0x5a8 | 28 / 20 | skill metadata |
| 0x5b8, 0x5c0 | 0x640, 0x648 | 615 / 50 | id, level |
| 0x620, 0x668 | 0x6a8, 0x6f0 | 235 / 370 | health, max health |
| 0x658, 0x660 | 0x6e0, 0x6e8 | 1550 / 1494 | position |

So three insertions (guess, from the votes): about 0x60 bytes before
`+0x68`, 0x18 between `+0x2c8` and `+0x3f4`, 0x10 between `+0x530` and
`+0x5b8`. The player record: `+0x818 -> +0x878`, side `+0x820 -> +0x880`,
index `+0x8b0 -> +0x910`. The brain's big plan `+0x1ba0 -> +0x1bd0`.

**Consequence:** the shared hook code reads these offsets as literals
(`combat.rs`, `movement.rs`, `outline.rs`, `view.rs`, `mod.rs`, the signal
code). Every one becomes a per-version constant before 0.8.0 can be added
(runbook section 3).

**Confirmed field by field (read from the code, 2026-12-02):**
- kind `+0xc8` (`cmp dword [rbx+0xc8], 0xf` at 0x1ca77e0);
- action `+0xd0/+0xd8/+0xe0` (`mov qword [rdi+0xd0], 3`, `+0xd8` 0, `+0xe0`
  at 0x1c97742, the attack start, 0.7.4 `ENTITY_ATTACK_ACTION`), the queue
  `+0x300/+0x310` (0x1ca79a5);
- the cooldown block `+0x110..+0x128` (0x1ca2a8b..0x1ca2ac5, the same
  `cmovb` budget code as 0.7.4 0x1bddc23, followed by the action read `+0xd0`);
- the effect list `+0x328/+0x320` (0x1ca6fd9, 0.7.4 `ENTITY_EFFECT_GATE`);
- attack speed and the ultimate's cooldown reduction `+0x470`, `+0x4dc`
  (0x1ca695a, 0.7.4 `ENTITY_ULT_CDR` `+0x3f8/+0x464`);
- level `+0x648`, the skill metadata `+0x538/+0x540/+0x548`, its per-level
  `+0x550`, the level bonus `+0x4a8` (0x1ca771e, 0x1ca779d, 0.7.4
  `ENTITY_LEVEL_RANGE`);
- the attack: the new function is 0x1c9c9f0 (0.7.4 0x1bd7630, 93 % of its
  panic locations shared): range `+0x648 * +0x518 + +0x500 .. +0x510`
  (0x1c9f102..0x1c9f134), attack type `+0x52c` (0x1c9cd24);
- id `+0x640` (0x1c976c8, the attack start 0x1c975d0).

So every block moved as a whole: the attack and three skill metadata blocks
(0x38 bytes each) `0x488/0x4c0/0x4f8/0x530 -> 0x500/0x538/0x570/0x5a8`,
inner layout unchanged.

### The camera and the in-game UI objects

**Read from the code (field_shifts over the camera update 0x239ece0 ->
0x2f308c0, the viewer 0xd24e80 -> 0x98bcb0 and the renderer 0x23a18c0 ->
0x2f33650, then instruction by instruction):** the camera object grew about
0x10 bytes before `+0x108` and 0x40 more after `+0x131`: zoom `0x110 ->
0x120`, centre `0x114/0x118 -> 0x124/0x128`, minimap placement `0x124 ->
0x134`, hidden `0x130 -> 0x140`, played ticks `0x290 -> 0x2d0`, follow flag
`0x2f8 -> 0x338`. Unchanged: the viewport rectangle `+0xf8..+0x104` (the
same reads after the compact-side test, 0x2f366ac..0x2f366d5) and the queued
ticks `+0x70` (0x98c40b). The in-game UI: the config link `+0x9150 ->
+0x9190` (0xadd8d2, 0.7.4 `VIEW_LAYOUT_UI_CONFIG_LINK`), the full-width flag
`+0x9234 -> +0x9274`.

### Minimap

**Read from the code:** the draft carried 53 of the 54 operands, each the
same instruction reading the same values as 0.7.4's. The 54th,
`marker_world_scale`, is `movaps xmm10, [rip]` at 0x2f37951 (0.7.4: `xmm12`
at 0x23a52f7), one slot earlier in the same block of loads, reading (3, 3,
0, 0) at 0x46d2fe0. As on 0.7.4, that constant is also the one
`camera_origin_scale` divides by.

### Movement

**Read from the code:**

- **Move:** the input dispatcher still jumps to it, at 0x1b9801e ->
  0x1ca6fb0. The draft's 0x1af2720 is cancel recall. It is the same function
  with four changes:
  - it first refuses in a new unit state (`+0x20` = 1 with `+0x30` and
    `+0x50` set, or `+0x20` != 1 with byte `+0x50` set);
  - its status list moved `0x2d8 -> 0x350`: `MOVE_BLOCK_STATUS.list`, kind
    0x13, entries 0x120, the name still `bombardier_deployed` (its two
    16-byte compare constants read);
  - it stores the step at `+0x710/+0x718`;
  - it ends by calling cancel recall itself instead of building the event
    inline.
- **Stop** 0x1af1750: unchanged.
- **Steer:** the call at 0x1ca31ec -> 0x1ca6150 sets up the same ten
  arguments as 0.7.4's at 0x1bddf27: id `+0x640`, position `+0x6e0/+0x6e8`,
  goal `+0xd8`. The function now begins with `push rbp`, which is why the
  draft was one byte off.
- **Direct step** 0x1c99170: the same function and the same eight
  arguments. Its 0.7.4-matching call is 0x1ca306e.
- **New in 0.8.0:** a second steer call (0x1ca2e70) and a second direct-step
  call (0x1ca232f). Both walk from temporary points toward another unit's
  position, found by the id at `+0x28`, and both run only in the new state
  the move refuses in. The mod hooks only the 0.7.4-matching steer call, so
  in that state the game moves the unit itself. Guess: a new champion's
  "tied to another unit" mechanic.
- **What the mod's own move check gates:** `can_stop_movement` (kind,
  action, effects, Bombardier) does not know the new state. It is used only
  to skip a repeated identical move and to let the hold key stop a moving
  unit. A move always goes through the game's function, so the game's
  refusal applies to the player too.

### Combat

**Read from the code:**

- **Calls and arguments:** each call sets up the same arguments as 0.7.4's;
  only the game's own stack slots differ:
  - attack 0x1b98063 -> 0x1c975d0;
  - Q 0x1b981a2 -> 0x1ca75f0, W 0x1b980fe -> 0x1c979a0, R 0x1b98246 ->
    0x1ca68e0;
  - the auto attack 0x1c9f2d2 -> 0x1c975d0;
  - the aim correction 0x1ca0bda -> 0x1ca9740, with its writes at 0x1caa110
    and 0x1caa121.
- **Skill queue reads:** each skill reads its queue at `+0x308` (the queue
  at `+0x300`), at 0x1ca79c2, 0x1c97da2 and 0x1ca6d22.
- **Entity getter:** the SDK's function table is at 0x499c078 (size 0x2d0,
  as on 0.7.4). Its entity-position slot +0x48 is 0x3a075a0
  (`ENTITY_GETTER`). It now passes `id - 1` to a small helper 0x3a70b10,
  which is the game object's method +0x208, the one the mod calls.
  - It then calls 0x3a71a10, which is only a null check.
  - It reads the position through 0x3a70af8 (`+0x6e0`).
  - The guard `ENTITY_BORROW_GETTER` becomes these three pieces
    (`ENTITY_BORROW_GETTER/_CALL/_POSITION`).
- **Hammerer W's skill method table:** 0x4818150. Its name, get-by-name and
  cooldown methods (0x1f74830, 0x1f74650, 0x15da280) are the same code
  apart from the string address.

### Outline

**Read from the code:**

- **The unit body renderer** is 0x2f22030. It was recompiled and is 40%
  longer (19190 bytes), with the same 8 arguments.
- **Its callers:** there are 15 calls, each in a function of the same size
  as a 0.7.4 caller. 0.7.4's two 340-byte unit draws are one here.
- **The unit view grew:**
  - the id `+0x100 -> +0x1a0`, read by the same instruction in the entity
    renderer;
  - the centre `+0x17c/+0x180 -> +0x23c/+0x240`, read by the renderer
    itself, so it holds for every caller;
  - the draw scale `+0x1b4 -> +0x274`, read at 0x2f34331.
  - The outline now reads the id and centre through `VIEW_UNIT_ID` and
    `VIEW_UNIT_CENTER`, one pair per version.
- **Shader setters:** float 0x2ecdfa0 and colour 0x2ecd4e0. Each body is 90%
  like 0.7.4's matching setter and 64% like the other. The renderer calls
  them 12 and 15 times. The draft's colour guess 0x24f5b0 was wrong.
- **Draw commands:** they are still 0xd0 bytes. Their clean-up function
  0x1cf6d0 is 179 of 179 instructions 0.7.4's, and its table 0x4613b74
  sends all 13 kinds to the same code. The draw-line write is at 0x2f25f4d.
- **Not checked:** the float fields inside a sprite command (`+0x68..+0x7c`,
  and a transform's scale at `+0x24/+0x28`). If they moved, the outline
  would be drawn in the wrong place, but nothing would crash. The in-game
  test checks this.

### Camera fields missed in 1.7.14-dev1 (corrected 2026-12-02, dev2)

**Seen in game (the author, dev1, 0.8.0 Beta 1):** clicks, casts, the cursor,
the outline and the camera keys did nothing. The log said every click was
ignored with "camera unavailable".

**Read from the code:** the frame reader in `view.rs` still used 0.7.4's
literal offsets for zoom, centre and extent. The draft had also carried the
frame clock and the pan velocity unchanged. With `tools/field_shifts.py`
over the viewer (0xd24e80 -> 0x98bcb0), the camera update (0x239ece0 ->
0x2f308c0) and the input handler (0xa813d0 -> 0xe1a210):

| Field | 0.7.4 | 0.8.0 |
| --- | --- | --- |
| extent | `0x11c/0x120` | `0x12c/0x130` |
| frame clock | `0x2f0` | `0x330` |
| pan velocity | `0x3f0` | `0x430` |

Unchanged:
- the viewport `0xf8..0x104`;
- the queued ticks `0x70`;
- the UI node's `0x230/0x238` (in the 0.8.0 guard bytes).

Lesson: a field offset the draft copies is indistinguishable from a
confirmed one to the checker. Every equal offset left in the folder was
listed and confirmed, or belongs to a family that is off.

### Open, for the in-game test

1. The new unit state (move refused, game-driven walk). Which champion or
   effect uses it is unknown.
2. The sprite command's float fields, as noted under Outline.
3. A new champion's view could differ from the old ones; the outline's id
   and nearness checks fail closed.

### Goblin's W and R are refused by the game's own rule (2026-12-02)

Seen in game (the author, dev2 to dev4 on 0.8.0 Beta 1): every Goblin W and
R the mod sends is refused by the game's input check
(`native-validation-rejected`), at any distance: dev3's `target_distance`
showed refusals at 5 to 10 (W range 35, R range 50). Candy Gel W and
Ferryman R work. dev3's guess (the game counts no target body) is
**rejected**.

Read from the code, starting from dev4's `SKILL CHECK DIAGNOSTIC` (Goblin's
Q, W and R all use the check at vtable 0x4825598, method 0x1dc56a0):

- 0x1dc56a0 looks up the target and calls 0x1d68ce0, which handles a few
  new natives by name (Witch, Mimic, Gorgon) and passes the rest to
  0x1d68b40. That function splits the effect name at `_` and calls the
  per-champion rule 0x202e2e0; Goblin's is 0x1b7c070.
- **W (`skill2`):** finds the nearest enemy champion (0x1b7c4d0); none, or
  farther than the skill's `threat_range` (30), refuses. Otherwise the
  escape test 0x1b7b7d0 decides, with `move_distance`, `escape_gain` and
  `safety_range`. The cast is only valid as an escape from a close enemy.
- **R (`ult`):** the target must be another unit of the same team; alive;
  a champion (+0x784); in action state 15 (**superseded 2026-12-03:**
  +0xc8 is the unit kind, `UNIT_KIND`; 15 is a champion's unit, not an
  action state); not under the crowd-control
  effects of mask 0x787; and without `mimic_swallowed`, `witch_toad` or
  `octopus_general_flail...`. The caster must not be riding (+0x20), and an
  enemy must be found. Last, the target must equal the unit 0x1af7380
  picks. Guess: that is the AI's own choice of mount.

The game's check holds the AI's decision rules. This is not a mod fault.
The author (2026-12-02): option A for now (accept the rule and explain the
refusal on the HUD); R as designed is "basically unplayable" for a player,
who cannot know which ally the AI would choose.

### Mimic's W, and which new skills the check lets through (2026-12-03)

Seen in game (the author, 1.7.14-dev7): Mimic's W can only be cast near an
enemy.

Read from the code:

- **The first check (0x1d68ce0)** names a few new natives before the
  per-champion rules. It lets these through for any target:
  `witch_ult`, `witch_skill2`, `gorgon_ult` and `gorgon_skill2`.
  `witch_skill1` needs a target that is not the caster. `mimic_skill1` on
  a champion's unit goes to its own check (0x213fb20, not read). Everything
  else, Mimic's W included, goes to the per-champion rule (0x202e2e0). That
  rule picks by name: skeleton, octopus_general, gorgon (0x21404c0),
  goblin (0x1b7c070), scarecrow, clockmaker, witch and mimic (0x213fdd0).
  The gorgon rule is the cone AI rule (`fan_angle`, `min_targets`,
  `required_stacks`, `threat_range`). The first check returns before it
  for Gorgon's W and R, so a player's Gorgon W and R are not refused by it.
- **Mimic's W (`skill2`, 0x213fee4):** it looks for an enemy champion's
  unit (alive, `UNIT_KIND` 15) that is acting on Mimic: its current action
  (`UNIT_ACTION` +0xd0, kinds 3 to 6) has Mimic as its target (+0xf0
  against Mimic's id +0x640), or a record at +0x38..+0x48 names Mimic
  within the last 180 ticks (guess: a recent attack). That enemy must also
  be within the skill's `radius` (30) plus both bodies (+0x708, scaled by
  +0x4e0). With no such enemy the cast is refused.
- So the W is valid only while an enemy within reach is attacking or
  casting at Mimic. The skill (60% damage reduction, then a stun) reads as
  a counter. Guess: the rule is the AI's "right moment" test, run for the
  player too because the mod's casts go through the same check.

### Reading pass: every per-champion cast rule (2026-12-03)

Asked by the author, who leans towards letting the player's casts skip the
AI's "right moment" tests (option B). No code changed. Read from the code
unless marked. Each rule's address is in 0x202e2e0's name dispatch. A
skill a rule does not name is accepted.

| Champion | Skill | What the game's check demands | Kind |
| --- | --- | --- | --- |
| Gorgon | W, R | nothing: 0x1d68ce0 accepts them before the rule | free |
| Witch | W, R | nothing: accepted before the rule | free |
| Witch | Q | a target other than Witch herself | physical |
| Goblin | Q | nothing: the rule (0x1b7c070) names only W and R | free |
| Goblin | W | an enemy champion within `threat_range`, and the escape test | AI moment |
| Goblin | R | the ally must be the one the AI picks (0x1af7380) | AI choice |
| Mimic | Q on a champion | the target must be the one the AI picks (0x213f4c0); `execute_hp_ratio` is read | AI choice |
| Mimic | Q on another unit (kind 6) | its own check 0x213fb20 with `execute_hp_ratio` (25); guess: the target must be under 25% health | maybe a real rule |
| Mimic | W | an enemy within `radius` acting on Mimic now (see above) | AI moment |
| Mimic | R | the target must be the one the AI picks (0x213f4c0) | AI choice |
| Octopus General | Q, R | the target must score highest of the enemy champions in range (score 0x1fdb270; what it scores is not read) | AI choice |
| Octopus General | W | an enemy within `radius` (30) | AI moment |
| Scarecrow | Q | target alive, an enemy, in range, and the one the AI picks (0x1fbbd40) | AI choice (the path to the pick is likely, not traced line by line) |
| Scarecrow | W | the ally must be the one the AI picks | AI choice |
| Scarecrow | R | at least `min_targets` (2) enemies within `radius` (45) | AI moment |
| Skeleton | Q | Skeleton is attacking (a champion, or a target it reaches) | AI moment |
| Skeleton | W | Skeleton lost `loss_threshold` (8%) of its health within `loss_window`, and an enemy is within `threat_range` | AI moment |
| Skeleton | R | always refused: the skill has no cast type (guess: it triggers by itself) | not castable |
| Clockmaker | Q | it lost `loss_threshold` (10%) within the rewind window (its own history +0x730) | AI moment |
| Clockmaker | W | an enemy champion in range; `travel_threshold` (25) is read (guess: the target moved that far within `rewind_ticks`) | AI moment, partly guessed |
| Clockmaker | R | at least `min_targets` (1) enemies within `radius` (50); `travel_threshold` (30) is read (guess as for W) | AI moment, partly guessed |

The author's answers in game (2026-12-03, on 1.7.14-dev8; they supersede
the table where they differ):

- **Octopus General Q and R:** seen in game: cast successfully every time.
  The "highest score" test (read from the code) has not refused once; what
  it scores is still unread (it may rarely differ, or the author's targets
  happened to be the AI's).
- **Scarecrow Q:** seen in game: never noticed a refusal. The "AI's pick"
  reading was marked likely; treat it as unconfirmed.
- **Mimic Q:** seen in game: castable on a monster at full health; on a
  minion only at low health. The skill's description: summons, and minions
  and normal monsters whose health is at most 25% of Mimic's maximum
  health, are swallowed. So the guess "the target under 25% of its own
  health" is **rejected**: the line is 25% of Mimic's maximum health. The
  description does not say a healthy minion cannot be bitten; the refusal
  reads as an AI test (do not spend Q on a minion it cannot swallow).
- **Octopus General W and Clockmaker R:** the "enemy within" distance is the
  skill's own area around the caster (both are cast on oneself), not a
  cast range; the author took it for one (Clockmaker W's "in range" is the
  cast range). Clockmaker's movement test
  (`travel_threshold`, a hidden distance) is bad for a player, on W and R.
- **Scarecrow R:** seen in game: refused with several enemies obviously
  close. Its description (fear on enemy champions within 45, links allies
  within 60) names no minimum of 2 enemies. So the rule holds more than
  `min_targets`. Read from the code but not yet understood: after the count
  it also needs a list from 0x1b7e8c0 (enemies around a unit) to be
  non-empty, and it walks units' effect lists against a crowd-control mask
  (0x7c7). Guesses: only enemy champions count (not minions), and the AI
  wants an ally under crowd control to link. The author: keep Octopus
  General W's and Clockmaker R's "someone in the area"; Scarecrow R goes on
  the list for option B.
- **Mimic Q on a champion:** seen in game: sometimes refused, seemingly at
  random. Fits the reading: the target must be the one the AI picks
  (0x213f4c0), by a score the player cannot see. On the list for option B.

So 16 skills carry an AI test: 9 a "right moment", 7 "only the AI's own
target". Not read yet, and needed before option B for each skill:
whether its effect still works without what the rule guaranteed (an
attacker to stun, an ally to ride, a rewind sample), and where the game's
physical checks (range, side, alive) run, so a bypass keeps them.

### Reading pass for option B: where the AI tests sit (2026-12-03)

Read from the code unless marked.

- **One layer holds every AI test.** The cast check for native skills
  (0x1dc56a0) runs in two parts. First it looks up the target unit and
  calls 0x1d68ce0, the per-champion layer. That layer holds the named
  natives (Witch, Gorgon, Mimic Q on kind 6), then 0x1d68b40, which runs
  the per-champion rule (0x202e2e0, the eight champions above) and
  Ferryman's two rules. If it says no, the cast is refused. If it says yes,
  the second part runs a check chosen by the skill's casting type (+0x30,
  table 0x47f3a7c): Targeting needs a unit target, the side check against
  `casting_target` (0x17f1750) and the range check (0x1fe3e50); Location
  needs a point; Direction a direction; None (3) always passes.
- **So skipping the layer for the controlled athlete keeps the physical
  checks.** Side and range still come from the second part. Guess: dead
  units fail the side check. One hook on the call at 0x1dc5714 would do it.
  The mod's own `valid` (the SDK's input validation) and the game's
  processing of the input both run this check.
- **Ferryman has rules in the same layer** (an older champion, 0.7.x):
  W (`ferryman_skill2`) must not target Ferryman himself; R (`ferryman_ult`)
  needs an ally that is not Ferryman, on the same side, at or below
  `ally_hp_ratio` (40%) of its health. The author has cast Ferryman R
  successfully (2026-12-02). Whether the 40% is in its description is not
  checked.
- **Physical checks inside the layer, lost by a full skip:**
  - Skeleton R has no casting type. Its rule always refuses it, and the
    mod sends a casting-type None skill as castable (`abilities.rs`
    `request_has_target`). It must stay refused.
  - "Not yourself": Witch Q (`BothChampion`) and Ferryman W
    (`BothChampion`, a Direction cast). Whether the side check already
    refuses the caster is not read.
- **Correction (2026-12-03, same day):** the per-champion layer runs only
  for a cast aimed at a unit. 0x1dc56a0 looks up a unit and calls the layer
  only when the input's target kind (`[r15]`) is 0; a point or direction
  input goes straight to the physical part. So Ferryman W (a Direction
  cast) and Scarecrow Q (Direction) are never checked by their rules when
  cast normally. That fits the author never seeing Scarecrow Q refused.
  The "not yourself" exception for Ferryman W is **rejected**: not needed.
  Witch Q (Targeting, `BothChampion`: damage on an enemy, heal on an ally)
  keeps it.
- **The author (2026-12-03):** Skeleton R is cast automatically on death
  (stays refused). Ferryman R's 40% is in its description, so it is a real
  rule and stays.
- **Whether each effect works without its rule is not read.** The 16
  effects are each 1 to 12 KB of code. Guess, supporting option B: the
  rule runs once, when the input is accepted, and the effect starts 12 to
  18 ticks later (`start_timing`). By then the attacker may have stopped
  or the ally moved, so the effects must already cope with their rule's
  condition being false. Each skill is best checked by one cast in game.

### Skill descriptions (tooltips family, build B, 2026-12-02)

Read from the code; not yet seen in game.

- **The built-in lookup** (0.7.4 0x1dc1a30, 0.8.0 0x1ea60a0) still returns
  61 tables with `lea rdx, [table]; jmp`. That is the mod table first, then
  the Illusionist's and 59 more, in the same order and with the same sizes
  (each pair compared). The mod table grew from 0xb38 to 0xf38 bytes.
- **The four data-defined tables** (the draft found none) were found by
  scanning the image for their Q method at slot +0xe0 (0.8.0 0x1d8ba20).
  Exactly four tables hold it, as on 0.7.4: 0x473b3e0, 0x4810358,
  0x48335e0 and 0x49999e8, each 0xe08 bytes (0.7.4 0x9f0). Their W and R
  methods are 0x1d8bcd0 and 0x1d8b8f0. The names A to D follow the order of
  0.7.4's drop pointers.
- **The lookup route is unchanged.** The info lookup 0x1eb9040 calls the
  data-defined path (0x1eb80a0), then the built-in lookup, with the same
  helpers as 0.7.4's 0x1dd49d0. A champion whose table is not in
  `TOOLTIP_TABLE_LAYOUTS` is refused ("unreviewed ChampionInfo
  implementation") and keeps the SDK text. Hovering each new champion's
  skills tests this.
- **The call is the same.** The tooltip consumer (0xbf341f) calls the sheet
  getter with "asset/base/setting/champion_info", then the info lookup,
  the description through the Arc's table, and the Arc drop 0x28b50. The
  game calls descriptions at +0xe0, +0xe8 and +0xf0 (0x35357b2, 0x3535d22,
  0x353627f) with rcx the output, rdx the Arc's data and r8 Assets, as on
  0.7.4.
- **The sheet getter** 0xc96d40 and its callee 0x1a30c0 are 0.7.4's
  instruction for instruction (field offsets included), so
  `TOOLTIP_ASSETS_READ_SIZE` stays 0x4c0.
- **Where the viewer passes Assets** (`TOOLTIP_VIEW_ASSETS`): 0x98c313, the
  first of the viewer's two calls of the tooltip consumer 0xbd58c0, with
  Assets at `[rbp + 0x148]` as before.
- **Item text is off on 0.8.0** until step 2 (the shop):
  `TOOLTIP_ITEM_TABLES` is empty, and the shared code then never asks the
  game for item text (item tooltips keep the SDK text).
- All 405 guards are read again from the 0.8.0 executable;
  `verify_native_profile.py` passes with the tooltips family on.

### Pings and the team call (signals family, build B, 2026-12-02)

Read from the code; not yet seen in game. The draft's carry of the
`SIGNAL_*` and `CALL_*` anchors failed on the rewritten AI functions
(masked alignment 0.18 to 0.6), so most were placed by hand: by refusal
codes, string references, byte searches and callers. Each anchor's
address and length is in
`research/game-builds/draft-0.8.0b1/signals/decisions.json`; the bytes
are read fresh from the executable by `build_anchors.py` beside it.

- **The brain grew.** Player side 0x820 → 0x880, index 0x8b0 → 0x910;
  queues A, B and list C 0x2598, 0x2550, 0x2568 → 0x2648, 0x2600, 0x2618;
  the big plan 0x1ba0 → 0x1bd0 (payload + 8); the scene block 0x1870 →
  0x18a0 (its fields + 0x30); the objective 0xfe6 → 0xfe9 (team plan
  + 0xee9; the setter's side fields moved 3 bytes with it). The join
  counters (0x1540), the team plan (brain + 0x100), the trace flag, the
  drop reason and its tick, and the vision table are unchanged.
- **The unit grew:** id 0x5b8 → 0x640, position 0x658 → 0x6e0, speed
  0x638 → 0x6c0, max hp 0x620 → 0x6a8, hp 0x668 → 0x6f0 (the same
  record as the unit fields above).
- **PassiveLine's payload grew** (its formatter 0x1238e80 reads `line` at
  payload + 0x25d): hold 0x1e2f, waiting 0x1e30, split 0x1e31, regroup
  0x1e33, line 0x1e35, push basis 0x1e38. The other lanes: SinglePlanLine
  0x1bf1, LineGanker 0x1c8b, AttackNexus 0x1be0.
- **The fight plan** keeps its run-away latch at + 0x20 and + 0x28 (now
  brain + 0x1bf0); its sub goal moved from + 0xe0 to + 0x110. The plan now
  lives in a frame slot (`[rbp + 0x298]`), so the set and the read use
  different registers loaded from it (`SIGNAL_RUNAWAY_PLAN_SLOT`).
- **The AI environment:** the kind-0 object at + 0x147d0 (0.7.4 0x14700),
  kinds 1 and 2 at + 0x14780; six vtables found again (0x472f380 wrapper,
  0x483ed80 and 0x479dc50 kind 0, 0x483f120 kind 1, 0x483f478 and
  0x479d5a0 kind 2). The wrapper's jump has lost its REX prefix (same
  instructions).
- **Serpen's alive word** (kind-0 object + 0x1d8) is no longer read by the
  Serpen builder 0x1190ed0, which now goes straight to the spawn tick
  (+ 0x1e0, unchanged). The direct hunt still tests it in its Serpen
  branch (0x111e17d), so `SIGNAL_WALK_ALIVE` is anchored there.
- **The team call.** Body 2 0x1133080 keeps the team plan in r15 (was rsi)
  and calls the commit 0x1122db0 at 0x11386fc and 0x1138446. The direct
  hunt is 0x111dbe0; its rule, enemy count and threat check are 0x1231820,
  0x1119ac0 and 0x1121f80. The refusals 9, 10 and 11 are now stored
  straight into the answer record (`mov byte ptr [rsi + k + 0x500], n`).
  The threat result is now `xor al, 1; or al, strong; jne` to the strength
  block. The answer, record, phase, arrival, deadline, stop and predicted
  damage offsets are unchanged.
- **The strength check is called through a closure.** At 0x111edb0 the
  hunt calls a one-argument closure 0x11158c0, which calls the six-argument
  check 0x111b970 (or, in one case, a variant 0x1121b30). The hold in body
  1 (0x112b723) calls 0x111b970 directly. So `TeamCall` gained `hold` and
  `hold_prologue`: the hold hook's own target. 0.7.3 and 0.7.4 set them to
  the strength check, as before.
- **Not checked by any tool:** `SIGNAL_PLAYER_ENTITY` (+ 0x8, the brain's
  own champion; a guess that it did not move). If it moved, the pings would
  find no brain for the player and do nothing.
- **Verifier changes:** the refusal may be a direct store; the threat
  result may be the xor/or/jne form; the strength call may be the closure
  (`CALL_STRENGTH_INNER` must call `CALL_HOLD`); the hold's arguments may be
  0.8.0's six lines; body 2's plan may be in r15; the objective formatter
  may use rcx; the lane field may be up to 0x400 into the payload; the
  sub-goal test's offset is not fixed; the play watch's hunt stores may go
  off rsi. 0.7.3 and 0.7.4 verify unchanged.
- `verify_native_profile.py` passes with the signals family on (199
  anchors).

### Athlete stat rules (stats family, build B, 2026-12-02)

All read from the code; nothing here is seen in game yet.

- **Unit fields:** derived Dodging moved to +0x758 (the producer
  0x1bcf23b: `imul rdx, rsi, 0xc8; mov [rax + 0x758], rdx`), the entity id
  to +0x640, the action state the entity producers trace to +0x378 (the
  switch at 0x1c9d3a5), the player seed to +0x878. The projectile caster
  (+0xf8), the projectile kind (+0x40) and Accuracy at +0x1f0 are
  unchanged.
- **The census** (`verify_stat_sites.census`, now given the version's
  Dodging offset) finds 11 hit tests, 11 floored hit tests, 9 Accuracy
  producers, 1 Dodging producer and the band gates. The 40 sites of 0.7.4
  map one to one, in the same order within each kind
  (`research/game-builds/draft-0.8.0b1/stats/gen_stat_sites.py` holds the
  map). Fields re-derived from the 0.8.0 code: both big-AI inputs read
  Dodging from frame slot 0x630; the two entity producers keep the caster's
  id in a frame slot across the lookup call (0x240, 0x180; the 0.7.1
  shape the hook already handles); one hit test adds Accuracy from
  `[rbx + 8]`.
- **The fifth gate's band** (0x11ce355) is laid out on two paths: `inc
  RANGE; jne scaled; add OUT, EXTRA` and `scaled: mul; add LOW, rdx; mov
  OUT, LOW; add OUT, EXTRA`. Same values as the old `je` form; the verifier
  accepts both.
- **Not hooked (new in 0.8.0):** two Accuracy-against-Dodging margins,
  0xf7b509 and 0x1260c39, and an Accuracy producer, 0x102a48c. Each margin
  is the target's +0x708 (raised by a percentage at +0x4e0) plus the
  Accuracy term minus the target's Dodging, floored at 0.
  - 0xf7b509 works the Accuracy term out inline, from the player's stats
    object (`[rcx + 0x288] x [rcx + 0x1f0]`, then `imul rax, rdx, 0x46`
    at 0xf7b502), with no lookup by id.
  - 0x1260c39 (in 0x1260a80) reads it through a closure: `[[closure +
    0x80]]`, a pointer to 0x102a48c's output slot `[rbp + 0xa0]`. The
    closure is built at 0x102a4b8..0x102a4f0. The only call of 0x1260a80
    in the executable is 0x102a4fc (scanned for direct calls and
    rip-relative loads). 0x1260a80 collects each unit with its margin, so
    it may be a choice of targets rather than a hit (guess).
  - So no hooked producer feeds an unhooked margin: the marker cannot
    reach them, and the three paths are consistently the base game's.
  - *Superseded 2026-12-02 (dev6), see "The three new Accuracy sites are
    AI decisions" below:* Which skills use them is not known. Until a hook shape for them exists, the player's
  own Accuracy and the target's Dodging decide those hits as in the base
  game. The other Dodging subtraction, 0x27b7c6f, reads a frame slot (not
  a hit test).
- `verify_native_profile.py` passes with the stats family on (239 anchors);
  0.7.3 and 0.7.4 unchanged.

### The three new Accuracy sites are AI decisions (1.7.14-dev6, 2026-12-02)

Read from the code. Every function that leads to 0xf7b509, 0x102a48c and
0x1260c39 by direct calls (52 functions) was checked for pointers and
rip-relative references: only four are reached any other way, and all four
are AI entry points:

- the AI controller's slot +0x78 (0x46ffac8 -> 0x10d7f60, its decision step);
- the SDK AI bridge (AiVtableV1 0x49a2340): `run_away_input` (+0x58,
  0x3a51320), `run_away_without_skill_input` (+0x60, 0x3a518f0) and
  `recall_input` (+0x68, 0x3a50f10).

So these margins are how the AI weighs a fight (whom to chase, when to
run, when to go home), not whether a hit lands. The mod never calls those
SDK functions. Stats may change how the AI behaves (AGENTS.md, honest
mechanics), so they stay unhooked by design, and the player's own hits go
only through the 40 hooked sites. Not seen in game. The author agreed to leave them unhooked (2026-12-02).

### The shop and item text (shop family, 1.7.14-dev6, 2026-12-02)

All read from the code; nothing here is seen in game yet.

- **Gold and the player:** the SDK gold getter is still SimVtable slot +232
  (0x499c078 -> 0x3a08930). It calls 0x3a70b60, which asks for the player
  through slot +0x158 (the slot the shop calls; guarded as
  `GOLD_GETTER_PLAYER_CALL`), then tail-jumps to 0x3a70fb0, which reads
  gold at +0x8e8 (0.7.4: +0x888). The mod reads no gold offset itself.
- **Player fields:** the owned items (+0x330/+0x338) and the plan
  (+0x370/+0x378/+0x380) did not move (`BUILD_PTR`/`BUILD_LEN` at
  0x103b23b/0x103b242).
- **The buyer:**

  | Entry | 0.8.0 | Notes |
  | --- | --- | --- |
  | new-item gate | 0x1bd4333 | `cmp rax, 3`, a load, `ja` (4 slots, `SHOP_SLOT_JA` 11 as before) |
  | selector gate | 0x103b4da | `cmp rbx, 3; jbe` |
  | payments | 0x1bd3d66, 0x1bd43ef | `sub [rdi + 0x8e8], rax` |
  | upgrade jump | 0x10d68e0 | the E9 thunk in controller slot +0x88 (0x46ffad8) -> 0x10acb50 |
  | new-item jump | 0x10d7f45 | see below |
  | goal search, next step | 0x103ab60, 0x103b210 | same prologues |
  | decisions | 0x10acb50 (upgrade), 0x103a520 (new item) | |

  Controller slot +0x80 (0x46ffad0) now holds a wrapper, 0x10d7eb0, not an
  E9 thunk. It updates a per-thread record (what 0.7.4's decision did at
  its start) and then jumps to 0x103a520 with the same arguments, except
  `rcx`, which becomes the controller's +0x3be0. The mod hooks that closing
  jump, so the wrapper's record still happens. 0x103a520 is 0.7.4's
  0x10c19c0 without that record: player in `r8`, the three stack
  arguments, the answer in RAX:RDX. The upgrade decision is 0.7.4's with
  registers renamed and +0x3a20 -> +0x3be0. `SHOP_SLOTS` and `BUYER_SLOTS`
  now name the function each slot holds (the thunk, or the wrapper); the
  shared install check reads them that way.
  0x103a520 is also called directly from six places, all inside the AI
  decision step (controller slot +0x78, 0x10d7f60): the AI planning ahead
  to buy. 0.7.4's planning called the next-step search (0x107c730) itself
  instead of the hooked decision, so it never went through the hook
  either: no change for Manual shopping.
- **The item reader** (`items.rs`): the AI bridge is the SDK's AiVtableV1
  (0x49a2340, methods 0x3a50ed0 and 0x3a51be0; the settings owner at
  +0x878, was +0x818). The registered vector, the next-tier getter and its
  cache are the same instructions. 0.7.4's stat-getter guard (a panel
  reading the output's +0x78/+0x90) has no counterpart in 0.8.0. Replaced
  by two guards in one item's own stat getter, 0x1a86d00 (0.7.4's
  0x1edd0d0, 64 of 64 instructions equal), which writes the output's
  +0x88/+0x90 and +0xfc/+0x104.
- **The new items:** `item_setting` still holds the same 30 items (6
  lines, tiers 1 to 5). 0.8.0 adds 12 in its code, with text in the item
  sheet: six tier-5 effect items (brand of condemnation, shattering
  glaive, frostbound helm, lifeward mantle, plague codex, guardian's oath)
  and six Support items (pilgrim's charm, acolyte's sigil, war banner,
  sanctuary lantern, novice's candle, high priest's chalice; four of them
  have no `option` text). The mod reads items live from the AI registry,
  and the shop grid, item progress and recipes follow the registry's tiers
  and next tiers, so they should appear by themselves (guess until seen).
- **Item text** (`docs/investigation-item-text.md`): the panel is
  0x2f054c0; it calls the sheet getter 0x3c00a0 (0.7.4's 0x3b4540
  instruction for instruction), the builder 0x212f580 (same two
  arguments), the text method at 0x2f07c78 and the drop 0x17f0f0. 25 method
  tables hold the item marker at +0x60; 19 are items and are reviewed (see
  the investigation). The other six are small (0x68 to 0x90 bytes, no
  price, tier, stats or text): the effect parts of the new data-driven
  items (`game-core/src/setting/item/data_driven.rs`: shield break,
  frost, last stand shield, guardian's oath, ally aura). They are left
  out.

## 4. Code changes so far (1.7.14-dev1, uncommitted)

- **Unit fields as per-version constants** (`UNIT_*` in each `layout.rs`):
  `combat.rs`, `movement.rs`, `mod.rs`, `research.rs`, `skill_numbers.rs`
  read names instead of numbers. 0.7.3 and 0.7.4 keep the old values; all
  834 tests pass unchanged.
- **Camera and in-game UI fields as constants** (`VIEW_*`, `INGAME_*`):
  `view.rs`. Same check.
- `sdk/` is the 0.8.0 SDK (`tools/prepare_sdk.py`); the DLL still declares
  ABI level 1.
- **The 0.8.0 Beta 1 folder** `native_adapter/v080b1/` (from the draft; an
  address not carried is `usize::MAX - n`), wired in `native_adapter/mod.rs`
  (`ACTIVE` 3). `ENABLED` is the session family; the profile
  `tools/native_profiles/0.8.0b1.json` lists the session's anchors, all 33
  guards and the camera loads. **Verified** (`verify_native_profile.py`:
  8 anchors, 33 guards) and 881 tests (the shared hook tests now run for
  0.8.0 too).
- **Cancel recall is a function again** on 0.8.0 (`CANCEL_RECALL_EVENT`
  0x1af2720, no inline builder); the event entry is still 0x90 bytes (the
  stop event 0x1af1750 multiplies by 9 << 4).
- **The in-game UI's type id** is `[0x329faa068c725e9d, 0x0f3db35857132eb0]`
  (the check at 0xbd5f6d, `VIEW_LAYOUT_UI_DOWNCAST` 0xbd5f37).
- **Camera loads:** margins 90 and 360 at 0x2f313b1 and 0x2f313bb (now into
  `xmm4`, data 0x4685830, 0x46d3130; many other readers of those floats, so
  the instructions are repointed, not the data); the clamp `pand xmm2`
  0x2f313f6 (8 bytes; 0.7.x `xmm8`, 9) and the renderer's size and top
  0x2f36674, 0x2f3667c. The battlefield constants 0x48fd180 and 0x48fd270
  have no other reader (checked by scanning every rip-relative operand).
- **Verifier changes** (`tools/verify_native_profile.py`): the clamp may be 8
  or 9 bytes; the follow-snap test may be 0.8.0's shape (`cmp R, 1; je X;
  test R, R; jne X`); the startup bytes are checked for enabled families
  only, as the hooks check them; a layout.rs constant belongs to the family
  of its prefix (and `items.rs` to the shop) for the draft-value check; the
  signal tables are checked when the signals family is on. 0.7.3 and 0.7.4
  still verify unchanged.
- **Build A** (session, camera, minimap, movement, combat, outline): all six
  families are on for 0.8.0 in `ENABLED` and in the profile.
  - The profile gained the minimap section, the movement, combat and shader
    anchors, the three entity guards, Hammerer W's three code guards and
    its three slot pointers.
  - It verifies with 31 anchors and 42 guards. 0.7.3 and 0.7.4 verify
    unchanged, and 881 tests pass.
- **Unit view fields as constants** (`VIEW_UNIT_ID`, `VIEW_UNIT_CENTER` in
  each `layout.rs`): `outline.rs` reads names instead of numbers.
- **The per-champion cast rules, skipped for the controlled athlete**
  (1.7.14-dev9, combat family; asked by the author 2026-12-03 after the
  reading pass above). `CAST_RULE` in `v080b1/layout.rs` names the call
  0x1dc5714 to the rules 0x1d68ce0, their entry bytes, the name field
  (+0x20 pointer, +0x28 length) and the kept rules: `skeleton_ult`,
  `witch_skill1`, `ferryman_ult`. `cast_rule_hook` (`windows/combat.rs`)
  answers "allowed" for the controlled athlete's other effects and calls
  the game's rules for everything else. 0.7.3 and 0.7.4 have `None`. The
  profile gained `CAST_RULE_CALL` and `CAST_RULE_PROLOGUE`. Not yet seen in
  game; whether each effect plays well without its rule is a guess until
  the author tries it.
