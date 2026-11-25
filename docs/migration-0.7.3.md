# Migration to game 0.7.3

Game 0.7.3 replaced 0.7.2 on Steam on 2026-11-18. 1.7.5-dev6 supports 0.7.2
and 0.7.3 with every family on both; 0.7.1 is dropped (its folder
`v071/` and profile removed; 0.7.3 takes its slot in `hooks!`). Everything
below is **read from the code** unless marked; nothing here is seen in game
yet.

## What changed

- **SDK:** ABI level 10 → 11, which only adds `ChampionCategoryV1::Tank`
  (code 5). The mod needs ABI 6; nothing to do.
- **Executable:** 94,547,968 bytes (0.7.2: 94,603,776). Most functions
  moved; most are 0.7.2's instruction for instruction apart from
  relocations.

## How it was carried

1. `tools/draft_version.py --old 0.7.2 --new 0.7.3`: 174 profile anchors
   exact, 79 likely, 130 unknown; the session worker's function "not found".
2. **Function map seeded by panic locations.** Each Rust panic location
   (`file, line, column` in read-only data) is referenced by the code that can
   panic there; a function whose set of locations is unique in both images
   pairs itself. 3,119 pairs, none contradicting the first map (354 agreed).
   `map_functions.py` with those seeds mapped 9,197 functions (first run:
   1,155); the second draft: 200 exact, 53 likely, 128 unknown.
3. **The rest, placed per address** (scratch scripts, not in git):
   - code: the old function's counterpart (map, else votes from rarely
     called callees and from mapped callers), then shape alignment;
   - methods without unwind data: their bytes and the following methods,
     relocations masked, grown until the window is unique;
   - table slots: the slot holding the new counterpart of the old pointer;
   - data: the code that references it, aligned.
   Every placement under 0.6 alignment, partial, or ambiguous was done by
   hand (below).
4. Tables generated from 0.7.2's by walking both token streams, every byte
   run that equals the old image's bytes at one of the file's addresses read
   again from 0.7.3 (same instruction count). The profile the same way.

## Found by hand

- **Session worker.** The frame send's caller is 0x00c055a0 (0.99 aligned
  with 0.7.2's 0x00ce5220). It now calls 0x00c34440 with **four**
  arguments: the sender as two words (rdx, r8) and the frame in r9 (0.7.2:
  sender in rdx, frame in r8). `worker_hook` forwards all four registers on
  both versions and keys the session on rdx. The send's result protocol is
  unchanged (`-1` = sent). Frame delay: `mov rdx, [rax + 0x1308]` at
  0x00c056ad, as before.
- **Camera snap flag** (+0x2f8): read into ebx (was ebp), tested through r13
  (was r14). The hook only writes the field; the verifier now checks the
  shape with registers masked.
- **In-game UI downcast:** the type id is unchanged; 0.7.3 inserts code
  before the `+0x9234` read, so the guarded span runs on to it
  (0x00c5670b..0x00c5678f).
- **Outline:** the unit renderer's outline target 0x02751f90 has 15 callers
  (0.7.2: 16); `OUTLINE_SITES` lists all 15. The render-command drop glue
  exists as 26 byte-identical copies with identical relative jump tables; the
  one at 0x001c6c50 (table 0x040451d4) is kept.
- **Item tooltips:** the 17 item tables are found by the marker method
  (`lea rax, [rcx + 0x18]; ret`, now 0x015c1a30) at +0x60, paired with
  0.7.2's in order (16 text methods 1.00 aligned, one tiny method).
- **Skill method guards:** table 0x041fe738 (slots +0, +8, +0x78).
- **Item AI bridge table:** 0x04383388 (its methods at +8 and +48).
- **AI environment vtables:** paired by their drop and kind methods:
  wrapper 0x0411ce28; kind 0 0x0426ebf8 and 0x041982d8; kind 1 0x0426fc88;
  kind 2 0x04270650 and 0x04197c28.
- **Signal tables** (handler tags, plan table, objective names): derived from
  their dispatch code, as the verifier derives them.
- **Minimap wide origin:** the `movsd xmm7, [rip + d]` loading (1560, 720) in
  0x02763820.

- **Outline shader setters** (fixed in 1.7.5-dev7): the functions the unit
  renderer calls at 0.7.2's call sites, 0x02f86640 (float) and 0x02f85b60
  (colour), five arguments as before. dev6 had them 1 and 3 bytes in (a
  shape alignment off by one instruction), and the hook stepped aside in game;
  `verify_outline_setters` now refuses that.

- **Outline float setter prologue** (fixed in 1.7.5-dev8): 0.7.2's two
  setters began with the same bytes, so the generator gave both the colour
  setter's 0.7.3 bytes; the float setter's are its own (`sub rsp, 0x1b0`).
  `verify_startup_bytes` now checks every pair the hooks check at install.

## Checks

- Argument audit of every function the mod hooks or calls (registers read
  before written, stack arguments): only the worker send (above) and the
  input function differ. The input function no longer reads the float in the
  fourth slot; the event built for it is unchanged (tag at +0, key at +8),
  and the hook only forwards that slot.
- The shop's buyer report (`BUYER_CODE`), which no profile anchor covers: all
  ten entries have 0.7.2's instruction shape.
- The inline cancel-recall builders (move, attack, Q, W, R) and the stop
  event: 0.7.2's instruction for instruction, so the event entry is still
  0x90 bytes. The Assets getter and its callees read the same fields
  (furthest +0x4b8).
- `verify_native_profile.py` on 0.7.3: 248 anchors, 41 layout guards, 443
  tooltip guards, call targets, pointers, Rust constants and the 40 stat
  sites; 0.7.2 still verifies.

## Seen in game

1.7.5-dev6 on 0.7.3 (the author, 2026-11-18): everything worked except the
outline, which stepped aside to the ground rings (fixed in dev7, not yet
seen).
