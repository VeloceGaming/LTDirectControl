# Migration to game 0.7.4

Game 0.7.4 replaced 0.7.3 on Steam on 2026-11-25. 1.7.6-dev3 supports 0.7.3
and 0.7.4 with every family on both; 0.7.2 is dropped (its folder `v072/`
and profile removed; 0.7.4 takes slot 1 in `hooks!`, 0.7.3 slot 2).
Everything below is **read from the code** unless marked; nothing here is
seen in game yet.

## What changed

- **SDK:** only `base_version.txt` (0.7.4); ABI level 11 as before.
- **Executable:** 94,511,104 bytes (0.7.3: 94,547,968), SHA256
  `c74955e1…f01e`. Most functions moved; the code is close to 0.7.3's.

## How it was carried

As 0.7.3 (docs/migration-0.7.3.md):

1. `tools/draft_version.py --old 0.7.3 --new 0.7.4`.
2. A function map seeded by 3,838 panic-location pairs (functions whose set
   of Rust panic locations is unique in both images): 7,660 functions. The
   second draft: 275 profile anchors exact, 21 likely, 86 unknown.
3. The rest per address (scratch scripts, not in git). New this time: a
   function start is placed only on its counterpart's start, never on an
   aligned instruction inside it (the 0.7.3 dev6 outline lesson).

## Found by hand

- **Item tooltip tables:** the 17 tables holding the marker method
  (`lea rax, [rcx + 0x18]; ret`, now 0x0163bfc0) at +0x60, in 0.7.3's order
  (11 of 17 confirmed by their text methods, 1.00 aligned). Their +0x80
  method is 0x0163bff0, the key method 0x0163bfb0.
- **Hammerer W's skill table:** 0x0424d390 (its methods reference
  `HammererSkill2Action`); guards at +0x18, +0x20, +0x90.
- **Item AI bridge table:** 0x0437c4b8 (its methods at +8 and +48).
- **AI environment tables:** wrapper 0x041160f8; kind 0 0x042213f0 and
  0x041cd8b8; kind 1 0x04222428; kind 2 0x04222e10 and 0x041cd208, paired
  by their drop methods (each kind's drop is its sibling's + 0x10, as on
  0.7.3) and checked slot by slot. Kind bodies 0x019f87c0, 0x019fad10,
  0x01a05e80; wrapper body 0x01a0dee0.
- **Signal tables:** derived from their dispatch code as the verifier does
  (handler tags 0x0410c038, plan table 0x0410c298, objective names
  0x041116ef).
- **Outline:** the unit renderer's outline target 0x0238f910 (1.00 aligned
  with 0.7.3's) has 16 callers (0.7.3: 15); `OUTLINE_SITES` lists all 16.
  The render-command drop glue and its caller did not move (0x001c6c50);
  its jump table is 0x0403e1d4.
- **Camera margin floats** (90 and 360): read from the two moved loads.
- **Battlefield window** (added in 1.7.7-dev2, after this migration): the
  full-width window (1920, 974) at 0x0429d140 is read only by the camera
  clamp's `pand` at 0x0239fb04 and the renderer's `movsd` at 0x023a4272;
  its top (50, 1920) at 0x0429d220 only by the renderer's `movsd` at
  0x023a427a (a scan of every RIP-relative operand in `.text`). 0.7.3: the
  same three loads at 0x02761a64, 0x027661d2 and 0x027661da, constants
  0x042d7ef0 and 0x042d7fc0, also each read only there. Repeat that scan
  on a new version: a new reader would see the game's values while the
  renderer and the clamp see the mod's.

## Checks

- `verify_native_profile.py` on 0.7.4 and 0.7.3: 248 anchors, 41 layout
  guards, 443 tooltip guards, every family.
- Argument audit of every function the mod hooks or calls: none changed.
- The shop's buyer code (`BUYER_CODE`): all ten entries keep 0.7.3's shape.
- The stop event, the Assets getter and its callees: 0.7.3's instruction for
  instruction (the event entry stays 0x90 bytes, the Assets read +0x4b8).
- One game vtable gained a method: the input dispatch around the move and
  attack builds reads +0x100 where 0.7.3 read +0xf8. The two slots the
  shared hook code reads at a fixed position are unchanged: the entity
  getter still calls +0x208, the gold getter's guarded bytes still call
  +0x158.

## Seen in game

1.7.6-dev3 on 0.7.4 (the author, 2026-11-25): "Seems to be working well".
