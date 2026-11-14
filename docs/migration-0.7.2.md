# Game 0.7.2

The Steam update of 2026-11-12 replaced the live game with 0.7.2
(`4b324f31…19fb`, timestamp `0x6af3e459`, image size `0x5a48000`). The
author's decision the same day: support 0.7.1 and 0.7.2, drop 0.7.0, one
family at a time ("A, start with the session family"). First build:
1.7.4-dev1.

Labels: **read from the code** (static analysis of the executable),
**seen in game** (with build and game version), **guess**.

## 1. What the update is

- **Read from the code:** `mod-sdk-stable/` differs from 0.7.1's only in
  `base_version.txt`, so one DLL serves both versions.
- **A large recompile, like 0.7.1.** The draft (`tools/draft_version.py
  --old 0.7.1 --new 0.7.2`) carried about 85 % of the addresses (layout:
  897 exact, 85 likely, 150 unknown) and left 162 profile anchors unknown.
  Reseeding the function map with the 233 exactly placed functions (1125
  functions mapped, from 724) changed none of the unknowns: the missing
  functions were recompiled too much for the map. Every family has
  unknowns (the worker send, the steering and attack hooks, Q's skill
  function, the shop gate and stubs, the outline setters, the effect
  tables, two camera floats, the signal step hook and environment tables,
  two team call sites).

## 2. The session family (1.7.4-dev1)

All read from the code; nothing seen in game yet.

- **Worker.** 0.7.1's caller `0x921fc0` has two near-identical candidates
  in 0.7.2 (`0xce5220` 0.82, `0xce5f50` 0.81). `0xce5220` is the one that
  loads `[rcx+0x28]` into `rsi` and `[rcx+0x30]` into `rdx`, as 0.7.1's
  does (its twin loads `[rcx+0x28]` into `rdx`). Its two sends and the
  frame-queue delay sit at the same offsets in the function as on 0.7.1:
  `WORKER_SITE` `0xce573b`, `WORKER_EXTRA_SITES` `0xce5993`,
  `VIEW_DELAY_SITES` `0xce532d` (bytes unchanged). The worker send has two
  identical copies (`0xb87f90`, `0x225b370`); the caller calls `0xb87f90`.
- **Viewer.** `0xb43950` calls `0xcd5450` (0.7.1 `0xaf2d90` calls
  `0x90bf70`): the same offset in the dispatcher (`+0x60c0`), the viewer
  aligns 1.00.
- **Input.** `0xb6eee3` calls `0xab8150` (0.7.1 `0xb2092f` calls
  `0xa6a720`): 29 votes, 0.79 aligned, no rival; the same arguments in the
  same registers and the call ends its function as on 0.7.1. Two callers on
  both versions. Its frame grew (`sub rsp, 0x198`, was `0x188`).
- **Fields.** `tools/field_shifts.py` over the worker send, the viewer, the
  input handler and the worker's caller: 0 fields moved (73/73, 1176/1176,
  1220/1513, 423/518 aligned).
- **The in-game UI's type id changed:** `INGAME_UI_TYPE_ID` is
  `[0xe30138429e4c0eba, 0xddbc89993604659d]` (0.7.1
  `[0xcde80fac27312f00, 0x0c137aa247a3e0e1]`), read from the type check
  at `0xdcb28b` in `0xdcab70`, which reads `+0x9234` as on 0.7.1.
- **Guards.** Every byte guard is checked whenever any hook installs, so
  each was carried by reading the same number of whole instructions at
  the draft's address and comparing them with relocations masked. 21 are
  carried, three of them differing only in the game's own stack slots
  (`UI_WIDE_BINDING`, `CONTROLS_HIDE`, `UI_DOWNCAST`). Not carried yet,
  left out of 0.7.2's list until their families are carried:
  `ENTITY_AA_RANGE`, `ENTITY_AA_RANGE_BASE`, `ENTITY_ID`,
  `ENTITY_LEVEL_RANGE`, `ENTITY_ATTACK_ACTION`, `ENTITY_ATTACK_BUDGET`,
  `ENTITY_SKILL_ACTION_CDR`, the three skill method guards (combat),
  `VIEW_LAYOUT_KILLS_WIDE` (camera), `ITEM_AI_SETTINGS_ENTRY` (shop).
  **Guess:** the session family reads none of the fields those guard.
- **Tables.** `v072/` holds the draft for the other families, with
  `usize::MAX - n` for every address not carried and REVIEW notes; the
  signal table is placeholders only (`TEAM_CALL` None). `ENABLED` is the
  session family; the profile lists only its anchors.

## 3. Camera, minimap, movement, combat and shop (1.7.4-dev2)

All read from the code; nothing seen in game yet.

- **The input dispatcher** has three near-identical copies in 0.7.2
  (`0x142f620`, `0x1430610`, `0x1431470`). 0.7.1's hooked copy is the only one
  of its siblings counting by side at `+0xf360`; in 0.7.2 that counter is at
  `+0x14a10` and only `0x1431470` has it (the draft's runner-up, not its
  pick). Its calls line up one for one with 0.7.1's: move (tail jump)
  `0x1431604` → `0x1868c60`, attack `0x1431646` → `0x1859660`, W `0x14316db`
  → `0x1859cf0`, Q `0x143177c` → `0x18698a0`, R `0x143181d` → `0x1868330`,
  each with the target in `rdx` and the events in `r8`.
- **Cancel recall is inlined again** (as on 0.7.0): 0.7.2 has no
  cancel-recall function; its seven callers each box `{0x1c, ?, actor}` with
  the game's allocator (`0x367c910`: `GetProcessHeap`, `HeapAlloc`) and append
  a tag-0 entry of 0x90 bytes. `CANCEL_RECALL_INLINE` is
  `{ entry: 0x90, kind: 0x1c }`, built by the mod's own builder as on 0.7.0.
  (`0x181d610`, the draft's runner-up, boxes kind `0xc`: another command.)
- **Steering and the direct step:** the entity update `0x185db10` calls
  steering `0x1867c90` at `0x18643d3` and the direct step `0x185b4f0` just
  before, as 0.7.1's does; both read the same number of arguments (10, 8)
  and no field moved. The auto attack is that function's only call of the
  attack (`0x185ec14`); the aim correction `0x1875dc0` has one caller
  (`0x186233a`). Its two guarded writes were matched by what they do (0.7.2
  chooses by a mode value): `0x1876821`, `0x1876832`.
- **Fields:** no field the hook code reads moved. The entity id is still
  `+0x5b8` (the attack reads `+0x5b8`, `+0x568`, `+0x570` as 0.7.1's); the skill
  functions read `+0x228` where 0.7.1 read `+0x218` (the hook code reads
  neither); the dispatcher's counter moved (`+0xf360` → `+0x14a10`, not read by
  the mod).
- **Guards:** the seven combat field guards found by their instructions with
  registers masked; Hammerer W's skill table `0x420d7b8` (its name method
  returns "hammerer_skill2", `+0x90` reads `[rcx+0x30]`). The six HUD layout
  guards of the announce and kill banners (`0x296cdd4`, `0x296ce24`,
  `0x296ce4d`, `0x296ce85`, `0x25cd920`, `0x25cdbd0`). *Superseded
  2026-11-13:* dev1's "21 carried, 12 left out": a parsing slip also left out
  five of those six (dev1 had no family that needs them).
- **Camera:** the two margin loads at the same offsets in the camera update
  (`0x2806fb3` 90.0 at `0x410a818`, `0x2806fbd` 360.0 at `0x40e1734`).
- **Minimap:** all 54 operands, in the renderer `0x2808da0` (aligned 1.00)
  and the input handler `0xab8150`, each found by exact value (immediates) or
  equal data (RIP loads), the pairs of equal values by their order and
  spacing.
- **Shop:** the controller table matches slot for slot; its buy stubs are
  `0x118a550` (slot `0x4156cb8`, buy new) and `0x1189080` (`0x4156cc0`,
  upgrade). The AI bridge table `0x438e7d0` (same 8 methods by shape; its
  `+0x30` method reads `+0x390` where 0.7.1 read `+0x1b8`, which the mod does
  not read). The purchase gate `cmp rax, 3` at `0x14bec70` now has a load
  between it and its `ja`: the shared reader takes the `ja`'s distance from
  the table (`SHOP_SLOT_JA`: 4 on 0.7.1, 11 on 0.7.2).
- **Shop decisions gained an argument** (found from dev4's crash dump,
  2026-11-14): the upgrade decision `0x1161e30` reads four stack arguments
  (0.7.1 three) and the new-item decision `0x1161fb0` three (0.7.1 two);
  both purchase calls store one more (`[rsp+0x38]`, `[rsp+0x30]`). The
  athlete and the answers did not move. The hooks forward the larger count
  on both versions (1.7.4-dev5). Every other function the mod hooks or
  calls reads the same registers and stack arguments as on 0.7.1 (compared
  by script).

## 4. Outline (1.7.4-dev3)

All read from the code; nothing seen in game yet.

- The unit renderer `0x2c45d60` aligns 2550/2551 with 0.7.1's; its 16
  callers (the linker reordered them; every one passes the same 8
  arguments) are all hooked.
- The two shader parameter setters, by the renderer's 25 setter calls at
  0.7.1's offsets: float `0x2ac82f0`, colour `0x2ac7830` (24 and 38 callers,
  as on 0.7.1; five arguments each, set up the same way at the calls).
- The shader setter `0x1cb030`, the command drop `0x1c6c50` and its caller,
  the nine-patch and draw-line markers kept their places; the drop's jump
  table moved to `0x404f1d4` and sends all 13 tags to the same code.
- Fields: the outline reads the entity view's id `+0x100` and position
  `+0x17c`/`+0x180` and the command's `+0x68`..`+0x7c` (0xd0-byte commands);
  `tools/field_shifts.py` over the renderer finds one move (`+0x1a2b0` →
  `+0x21900`), which the mod does not read.

## 5. Pings and the team call (1.7.4-dev6)

The author chose to finish the remaining families before a release ("B, go
ahead", 2026-11-14).

**Seen in game** (the author, 1.7.4-dev6 on 0.7.2, 2026-11-14: "All looking
good, thanks."): the log shows hook families `0x47f` (signals on), the
team call's eight hooks, the controlled brain found through player `+0x8`
with the lane agreeing (so `SIGNAL_PLAYER_ENTITY` holds on 0.7.2), eight
pings sent, and two pit calls committed (Serpen, and Morgard with the
threat refusal bypassed). The other windows ended on refusals 1 (monster
absent) and 4 (too late), the transient codes already listed as a known
issue on 0.7.1.

- **How:** the draft placed 69 of the 157 `SIGNAL_*` and `CALL_*` anchors.
  The AI functions were paired by the panic locations (source file, line,
  column) each one references, then by the draft's own placements, and by
  their callers where neither worked (the scene write `0xe7dfe0`, the plan
  formatter `0xe813a0`, the fight plan `0x106b890`, its done test
  `0x1167b50`, the Morgard walk `0xfd2850`). Each anchor was placed in its
  pair by aligning instructions with registers, numbers and addresses
  masked, or read by hand where the code changed shape; every value comes
  from the anchors the verifier ties it to.
- **The hooked and called functions take the same arguments** in the same
  registers and stack slots as on 0.7.1 (compared by script: the broadcast,
  the receive handler, the scene opener, the objective setter, the commit,
  the direct hunt, the enemy count, the threat and strength checks).
- **The simulation was reordered.** The AI environment (a trait object) is
  at `+0x380` (0.7.1 at its start), the world tick at `+0x390` (`+0x1b8`),
  the units table at `+0x210` (`+0x238`), the two words the support rule
  tests at `+0x1f0`/`+0x1f8` (`+0x218`/`+0x220`). The shared code read the
  environment at the start; it now reads the new per-version
  `SIGNAL_SIM_ENV` (0 on 0.7.1, `0x380` on 0.7.2), which the verifier ties
  to the receive handler's five kind checks.
- **The brain grew.** The team plan starts at `+0x100` (`+0xe8`); the
  objective `0xfe6`, trace flag `0x908`, big plan `0x1ba0`, PassiveLine
  flags `0x1cbe`..`0x1cc7`, run-away latch `0x1bc0`, vision table `0xd88`..,
  drop reason `0x1c8`, team queues `0x2550`..`0x2598`, join counters
  `0x1540`, scene block `0x1870`. Inside the team plan nothing the mod reads
  moved (the trace flag `+0x808`, the drop reason `+0xc8`, the hunt's
  records `+0xb6b` and answers `+0x4f8`). The inbox entry is the same 40
  bytes, appended the same way.
- **The AI environment:** seven vtables as on 0.7.1, the same kinds paired
  by their drop functions; the kind-0 object is now at `+0x14700` (0.7.1
  `+0xf078`), the spawn ticks and rally points inside it and the world
  unchanged.
- **The team call (Take Morgard, Take Serpen):** the commit `0xea43d0` and
  its two calls (`0xeb7e2c`, `0xeb7964`), the direct hunt `0xea01b0` and its
  three calls, the enemy count `0xe9ba20`, threat `0xea3740`, strength
  `0xe9d840`. 0.7.2 keeps the hunt's team plan in a frame slot it reloads
  before each use (0.7.1 kept it in `rsi`), passes the player to the commit
  from `r13` (0.7.1 from a frame slot), and sets each refusal's code before
  its test (`mov r14b, 9; cmp eax, 2; ja`). The three refusals the mod
  bypasses (9 enemies, 10 threat, 11 strength) mean the same: a count of 0,
  a false threat and a true strength still lead to the commit.
- **The verifier** (`tools/verify_native_profile.py`): where 0.7.2 changed
  only the game's own registers, frame slots or the order of a load, the
  signal and team call checks now accept either shape and still require the
  same fields, values and argument registers; one byte search for a call
  was made an instruction check (0.7.2's displacements contain the byte).
  Fifteen wrong values planted in the 0.7.2 table (among them the world
  tick, the environment's place, the latch, a queue, a flag, the trace
  flag, the team plan, the units, the vision base, the record and answer
  offsets) were each refused.
- **Not read from the code:** the player state's owner at `+0x8`
  (`SIGNAL_PLAYER_ENTITY`) is carried as on 0.7.1, where it was seen in game;
  the fields around it (`+0x820`, `+0x8b0`) did not move. **Guess.**
- *Superseded 2026-11-14:* a first draft of this table had the trace flag at
  brain `+0x848` (0.7.0's offset inside the team plan); the verifier refused
  it and the anchored code reads `+0x808` into the team plan, brain `+0x908`.

## 6. Still off on 0.7.2 (until dev7 and dev8)

- *Superseded 2026-11-14 (1.7.4-dev8, section 8 below):* **Tooltips:** the champion text carried (65 tables, the built-in lookup
  1809/1809, the two consumers differing only in stack slots), but not the
  item text: its sheet getter, list builder, list drop and text call are
  unresolved, and the shared code would call them. Two built-in tables
  align lower on W or R (0.55, 0.65): to check.
- *Superseded 2026-11-14 (1.7.4-dev7, section 7 below):* **Stat rules:** the 35 sites (the draft: 15 exact, 13 likely, 7 unknown).
  Read from the code on 2026-11-14, by deriving each drafted site's fields
  from the 0.7.2 instructions (`verify_stat_sites.site_fields`): 31 match
  their kind. Site 8 (a reaction gate's inputs, 0.7.1 `0xfc0d56`) has no
  address. Site 10, the projectile Accuracy producer (0.7.1 `0x1aa73dd`,
  0.7.2 `0x156f833`), computes the same value (`imul rax, rax, 0x46`) but
  no longer stores it at once: it jumps to a shared tail that stores it
  (`0x157009a`), so the site needs a new shape (the marker into `rax`, not
  a frame slot). Site 12 (an entity Accuracy producer) has no caster id
  read where the verifier looks. Collision consumers 22 and 23 read their
  Accuracy through a pointer, not the entity producers' frame slots, so
  they may not be the sites 0.7.1's 22 and 23 were. Dropping site 10 alone
  would let the athlete's Accuracy decide the player's own skill shots,
  against the mod's honest mechanics; the family stays off until the new
  shape is decided. The rules are off by default (`athlete_stat_rules`).

## 7. Stat rules (1.7.4-dev7)

All read from the code; nothing seen in game yet (the author: "Good with A",
2026-11-14: the new hook shape and the rest before a release).

- **40 sites on 0.7.2** (35 on 0.7.1): the 10 hit tests, 11 floored hit
  tests, the Dodging producer and the 5 band gates as on 0.7.1, and 8
  Accuracy producers. Each site's fields are derived from the 0.7.2 code by
  `tools/verify_stat_sites.py` (the table is written from them), and the
  census of the executable finds exactly these sites.
- **Projectile shots: six producers, one shape new.** 0.7.2 copies the
  Accuracy computation into each projectile kind's branch of the hit
  function `0x156f690` (0.7.1 computed it once, then switched on the kind).
  Each copy keeps the value in `rax`, sets the Option's tag (`mov ecx, 1`)
  and jumps to, or falls into, the store of both. The new
  `Output::Register` puts the marker into `rax` at the site; the game then
  stores it as on 0.7.1. Hooking only some of the six would let the
  athlete's Accuracy decide the player's other skill shots.
- **Entity shots:** both producers of the entity update `0x185db10` store
  the same frame slot `0x190` (0.7.1 two slots). At the site the game has
  reloaded the entity into `rcx` from the frame slot the lookup's register
  came from, and reused `rdi`: the caster is `rcx`. The first derivation took
  `rdi` (the register of the lookup, without checking it was rewritten):
  the verifier now checks the register along the paths from the lookup to
  the site, following jump tables, and refuses `rdi`. The four entity hit
  tests read that slot directly or through a pointer to it.
- **The fifth gate's inputs:** `0xfe9876`, the world tick now at `+0x390`.
- **Not a hit test:** the census's one unclassified Dodging subtraction,
  `0x10e322c`, subtracts a frame slot (`rbp + 0x6a0`) in a loop over an
  array, not an entity's Dodging.
- **The verifier:** five wrong fields planted in the 0.7.2 table (the
  entity caster `rdi`, a projectile output in another register or a frame
  slot, a wrong frame slot, a wrong gate caster) were each refused; 0.7.1's
  table derives exactly as before.

## 8. Tooltips (1.7.4-dev8)

All read from the code; nothing seen in game yet.

- **Champion text:** the draft's 406 anchors (65 tables, the built-in
  lookup 1809/1809) checked against the 0.7.2 bytes; every one holds,
  including those the draft kept from 0.7.1 (the bytes are the same). No
  table changed size. Two built-in tables' W or R description methods align
  lower (0.55, 0.65), a changed skill text most likely; their tables are
  tied by the lookup and their Q. The sheet getter `0x3a9950` and its callee
  are 0.7.1's instruction for instruction, field offsets included (24
  callers on both), so the Assets read size stays `0x4c0`.
- **Item text:** the item panel `0x274c310` (0.7.1 `0x2f27da0`, aligned
  0.96) calls the item sheet getter `0x3a9730` (0.7.1's code, 18 callers on
  both), the list builder `0x1ccb1f0`, the list drop `0x17e870` (same
  address and code) and the text method at `+0x90` (`0x274e5f4`). The list
  builder changed only in how one item kind is filled from the sheet. Every
  one of these functions reads the same arguments as on 0.7.1.
- **The 17 item tables:** the only tables holding the item marker method
  (`lea rax, [rcx + 0x18]; ret`, `0x1ce1c70`) at `+0x60` with the key method
  at `+0x58`, as on 0.7.1; in 0.7.1's order, each the same size as its 0.7.1
  table, with a text method of the same code, the same strings and the same
  string tables, so the earlier check that the game's text lookup cannot
  fail for the mod's requests carries over.

## 9. To play

**Seen in game** (the author, 1.7.4-dev5 on 0.7.2, 2026-11-14: "It works,
no crash this time."): one full match to the end; the log shows Manual
shopping buying a new item and two upgrades, athlete switches with
Ctrl + 1–5, pause, AI control and taking control back, skill presses and
the outline running, with the Riot item mod installed. Not tested on this
DLL: game 0.7.1.

1.7.4-dev6 on 0.7.2: the pings and the team call passed in game (section
5).

1.7.4-dev8 on 0.7.2: the stats tests (40 sites) and the tooltips tests of
docs/version-migration.md. Every family 0.7.1 has is on.

**Seen in game** (the author, 1.7.4-dev8 on 0.7.2, 2026-11-15: "looking
good."): hook families `0x77f`; `STATRULE installed sites=40`; the
controlled athlete's first shot marked, a shape-B hit test skipping the
target's Dodging, the derived Dodging set to neutral and a reaction gate
replaced; a projectile producer of the new register shape (`0x156f9f9`)
traced for "you"; Ice Mage's Q and W text from the game with no unresolved
values; four fight-call pings sent and a Take Morgard committed. Not in the
log: an item text answer (no item with a value slot was asked).

Released as 1.7.4 on 2026-11-15 (the dev8 build with its version number).
