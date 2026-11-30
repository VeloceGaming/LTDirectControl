# Supporting a new game version: runbook

The order of work that carried the mod from game 0.6.3 to 0.7.0, written
as a checklist. [migration-0.7.md](migration-0.7.md) is the detailed
record of that migration (what moved, with the evidence);
[modding.md](modding.md) explains the code layout.

The mod supports several game versions from one DLL. Everything that
differs between versions sits in one folder per version,
`probe/src/native_adapter/v<version>/` (`layout.rs`, `identity.rs`,
`effects.rs`, `items.rs`), with a reviewed profile in
`tools/native_profiles/<version>.json`. The hook code in
`native_adapter/windows/` is shared and is built once per folder. A new
version is a new folder, a new profile and three lines in
`native_adapter/mod.rs`. Older versions keep working.

Nothing is verified in game by a tool or a test. Each family below is
finished only when the game has been played with it.

## 0. Before Steam updates

- Keep a copy of every supported game version. The build verifier needs
  each one (`research/game-builds/<version>/`, not in git), and so does
  every comparison below. Take the copy before the update replaces it:

  ```
  python tools/patch_migration.py snapshot --label 0.7.1 --output research/game-builds/0.7.1
  ```

- A beta branch is the chance to do this work before the release: the
  live game stays supported from the same DLL.

## 1. What the update is

1. Start the current mod on the new game once. It must log
   `NATIVE install ok=false Executable fingerprint differs`, install no
   hooks, and a match must start and end normally. This is the baseline.
2. Compare `mod-sdk-stable/` of both copies. If only `base_version.txt`
   differs, the DLL's interface is unchanged. If more differs, run
   `python tools/prepare_sdk.py` first and fix what it reports; a changed
   ABI may rule out one DLL for both versions.
3. Compare the bundles (new champions, changed layouts or settings): new
   champions mean new skill effects (step 5, Readers) and possibly new
   tooltip tables.

## 2. Draft the new tables

```
python tools/draft_version.py --old 0.7.0 --new 0.7.1
```

It chains the comparison report, the function map, the tooltip migration
and the vtable matching, and writes to `research/game-builds/draft-0.7.1/`:

- `v071/*.rs`: the old folder with each address and byte pattern carried
  over. `UNKNOWN_0x...` (does not compile) marks what it could not carry;
  `// REVIEW` marks what it carried with less than full confidence.
- `0.7.1.json`: the profile, with `"reviewed": false` and each anchor's
  status under `draft`.
- `report.json`: every address, its status and how it was found.

Measured against the reviewed tables, in both directions:

| Run | Addresses carried | Wrong | Byte patterns carried | Wrong |
| --- | --- | --- | --- | --- |
| 0.6.3 to 0.7.0, with the function map built during the migration | 866 of 909 | 0 | 221 of 253 | 0 |
| 0.7.0 to 0.6.3, from nothing (about one minute) | 888 of 946 | 5 | 215 of 254 | 1 |

Everything wrong was marked REVIEW, nothing marked exact was wrong, and
what was not carried is listed as unknown. The wrong ones show the two
traps that code similarity cannot settle:

- An entry with no counterpart. 0.7.0 lists four forms of the
  single-target projectile and 0.6.3 has one, so three look-alikes were
  proposed. The note names the runner-up when two candidates are close.
- A function the mod calls itself, picked among near-identical variants.
  The outline's two shader parameter setters (`OUTLINE_FLOAT_PARAM`,
  `OUTLINE_COLOR_PARAM`) have siblings that differ only in stack layout,
  and the sibling aligned better than the right one. Confirm these two by
  the function that calls them in the unit renderer, never by similarity.

Then, for what is left:

| Left over | Tool |
| --- | --- |
| A function not found | `tools/compare_functions.py` (align two functions), `tools/find_context.py` (find an instruction by its neighbours), then `tools/map_functions.py --seed old=new` and run the draft again |
| A call site | Align the enclosing functions (`compare_functions.py --at`). Never match call sites by their order among callers: the linker reorders functions |
| An effect `apply` | `tools/match_vtables.py`. A rewritten method scores low; check which vtables hold each candidate and how many |
| A table or pointer slot | The functions it points to, once those are mapped |
| Tooltip anchors | `tools/migrate_tooltips.py` lists what it could not carry under `unresolved` |
| Reading code around an address | `tools/show_code.py` |

**When the draft leaves many unknowns** (0.6.4 to 0.6.5: 682 functions
mapped, 129 unknown entries), seed the function map with every pair the
draft already placed exactly (whole functions, old start = new start), plus
the functions found by hand, and run the draft again. It reuses the map:

```
python tools/map_functions.py --old research/game-builds/0.6.4 --new research/game-builds/0.6.5     --report research/game-builds/migration-0.6.4-to-0.6.5.json --seed OLD=NEW ...     --output research/game-builds/function-map-0.6.4-to-0.6.5.json
```

On 0.6.5 this mapped 1216 functions and turned 126 "likely" entries into
"exact". A function the draft calls "found, instruction not aligned" was
usually rewritten: find the new site by what the instruction does (a
field it reads, a constant), or by the same call in the same position in
an aligned caller, never by a look-alike.

Lines marked REVIEW are mostly functions the game recompiled. For each,
check that the instruction at the new address does the same thing and
that the arguments are set up the same way. A note that names a runner-up
or identical copies means the choice has to be made by the caller.

### The stat sites (`stat_sites.rs`)

The athlete stat rules hook single instructions, and each table entry
names the registers and frame slots the hook reads, which a recompile
moves (`rdi` became `r14`, a frame slot `0x2d0` became `0x2d8` between
0.7.0 and 0.6.4). After carrying the addresses, the draft makes a second
pass over `stat_sites.rs` with `tools/verify_stat_sites.py`:

- **Fields from the new code.** Each site's registers, frame slots and
  sources are worked out from the instructions at its new address, the
  way the verifier checks them; a changed field is rewritten with a
  `REVIEW stat fields` line saying what moved. A site whose instructions
  are no longer of its kind gets `REVIEW stat site` with the reason.
- **Census.** The whole new executable is searched for every instruction
  shaped like a stat site: the shape-B consumers (`sub r, [e + 0x6a0]`
  then `test`), the shape-A floors (`sub` then `cmp r, 0x1389`), the
  Accuracy producers (`imul r, r, 0x46` stored to the frame), the Dodging
  producer (`imul r, r, 0x96` or, from 0.6.5, `0xc8`, stored to
  `+0x6a0`), and the two shapes of reaction gate (below). The summary at the top
  of the drafted file and in the console gives, per kind, how many the
  executable has and how many were drafted. A count that differs means
  the patch added or removed a hit test or a producer: that needs a look
  before anything else.
- **Filling from the census.** A site alignment could not carry is taken
  from the census when the counts of that kind agree, in address order,
  with a REVIEW line. Two sites of one kind behave alike, so a swap among
  them does no harm.
- **The reaction gates are never filled in.** Their constant is a common
  hash; the census lists the gate-shaped places. Choose by the Accuracy
  read (`+ 0x1f0`) before the hash. There are two shapes:
  - **Replaced at the end** (to 0.6.4; census `Capture`): the gate ends in
    `shr r, 0x11; add r, rax`. Hook it with `Capture` at the hash and
    `Complete` there, the capture first. To 0.6.4 each version had the 4
    hooked gates plus one that read no Accuracy (`0xf803f6` on 0.7.0).
  - **Rolled in a band** (0.6.5; census `Band`): the gate ends in
    `inc; je; mul` after the hash and compares at once. Hook it with
    `Band` at the hash and `Inputs` earlier, where the gate holds both
    Accuracy and Dodging in registers or the frame: after the last
    instruction that changes Accuracy and before anything overwrites the
    caster's id. No call, and no branch in or out, between the two. The
    census finds the `Band` sites; choose each `Inputs` site by hand and
    let the verifier confirm it. 0.6.5 has 5, all read Accuracy
    ([migration-0.6.5.md](migration-0.6.5.md)).
- **Other Dodging subtractions** that are neither shape are listed (on
  0.6.4, two `1 − frame slot` table indexes). Confirm they are not hit
  tests.

Measured:

| Run | Stat sites placed | Wrong | Left |
| --- | --- | --- | --- |
| 0.7.0 to 0.6.4 | 33 of 33 (28 by alignment, 5 from the census; 7 with fields rewritten) | 0 | none: the verifier passes the drafted table as it is |
| 0.6.3 to 0.7.0 | 29 of 33 (27 by alignment, 2 from the census) | 0 | the 4 gate sites of the big AI function |

The verifier (step 4) then checks every field again, and since 1.2.11
also refuses a site that a branch of its function jumps to. Since
1.5.0-dev23 a branch onto the first instruction of an Accuracy or Dodging
producer is allowed: it runs the hook, which needs nothing the instruction
before did. A branch into the middle of any site is always refused.

The census only knows the shapes it has seen. In 0.6.5 it found no Dodging
producer and no reaction gates, yet both were still there: the Dodging
multiplier changed from `0x96` to `0xc8` and the gates gained a term, so
Accuracy and Dodging are no longer in registers at the old capture point.
A census count of zero is a reason to read the code, not proof that the
code is gone ([migration-0.6.5.md](migration-0.6.5.md)). (Since
1.5.0-dev23 the census knows both 0.6.5 shapes.)

## 3. Field offsets

The hook files use entity, player and view field offsets directly
(`+ 0x...` in `native_adapter/windows/`). They were equal in 0.6.3 and
0.7.0; 0.6.4 moved two viewer fields, which are now per-version
constants ([migration-0.6.4.md](migration-0.6.4.md)). 0.6.5 grew the
player record by 0x20 bytes, which moved the shop's owned-item and
build-plan fields (`PLAYER_ITEMS_*`, `PLAYER_PLAN_*`). Different objects
reuse the same offsets, so a field's move counts only where the
instruction reads the object the hook reads. For each hooked function
that is not instruction-for-instruction equal, run:

```
python tools/field_shifts.py --old research/game-builds/0.7.0 --new research/game-builds/0.7.1 OLD=NEW
```

If an offset moved, it has to become a constant in every version's
`layout.rs` first, since the hook code is shared.

Also check every enum the mod reads or builds itself. 0.6.5 changed the
simulation's event list (a 0x38-byte element with an 8-byte tag became
0x70 bytes with a 1-byte tag). The mod only calls the game's own event
functions, so nothing broke, but a direct reader would have.

A function the hooks redirect can gain a second caller path. 0.6.5's
worker caller sends from a drain loop as well: such sends go in the
version's `WORKER_EXTRA_SITES`, and the profile names each as
`WORKER_EXTRA_BYTES_<n>`.

A function the mod calls can disappear into its callers. 0.7.0 Beta 2
builds the cancel-recall event inline wherever it needs it, so no function
is left to call; its draft "found" the move function, whose entry bytes
happen to be the old function's. Check a drafted function by its callers,
not its first bytes. The mod then builds such an event itself, the way the
game does (`layout::CANCEL_RECALL_INLINE`, `movement::push_inline_cancel`).

A hooked function can gain a caller without anything new in the game.
0.7.0 gave one unit type its own identical copy of a shared draw method,
so the unit renderer has 16 callers where Beta 2 had 15. Find what each
extra caller draws (which method tables hold it) before hooking it, and
hook it when it is the same drawing as before. `OUTLINE_SCALE_SITE` (the
entity renderer's read of the draw scale) is found right after its call of
the unit renderer; `verify_outline_scale` checks it. No other tool checks the outline
constants against the executable; check them by script.

A small method shared through the compiler cannot identify a table. The
item key method (`+0x58`) is a two-instruction function that unrelated
tables hold too; the method at `+0x60` is held by item tables only, which
is how 0.7.0's 17 item tables were found.

Values that identify a type change with the build, not only addresses: the
in-game UI's Rust type id differs in Beta 2 (`layout::INGAME_UI_TYPE_ID`).
Look for constants the shared code compares with, not only offsets.

Check what a moved function now reads that it did not before. Beta 2's
move refuses while the champion has a named status (`MOVE_BLOCK_STATUS`),
and its ranges add a new effect method (0 for every effect found). The
mod repeats some of the game's checks itself, so each new condition there
needs a look.

An object the game hands the mod can grow even when the code that uses it
is unchanged. Beta 2's Assets context grew by about 0x330 bytes (the sheet
getter reads `+0x368` where 0.6.5 read `+0x30`), so the tooltip reader's
readability check became a per-version size
(`layout::TOOLTIP_ASSETS_READ_SIZE`). Measure how far the functions the
mod calls read into each object it passes them, the callees included.

The draft carries addresses, not values stored in data. Beta 2's
champion-info tables kept their places, but two of the sizes they hold grew;
the draft kept the old ones (`TOOLTIP_TABLE_LAYOUTS`). Read every size and
byte pattern again from the new executable. Its sheet getter was also wrong
(right entry bytes, one caller instead of 24): the callers again.

## 4. Add the version

1. Copy the reviewed draft to `probe/src/native_adapter/v071/` and the
   profile to `tools/native_profiles/0.7.1.json` (`"reviewed": true` only
   for what was reviewed; `families` lists the reviewed families).
2. In `native_adapter/mod.rs`: a `mod v071 { ... }` block like the others,
   its number in `hooks!`, its fingerprint in `install`.
3. In `v071/identity.rs`, set `ENABLED` to the session family only.
4. `python tools/verify_native_profile.py --profile tools/native_profiles/0.7.1.json --executable research/game-builds/0.7.1/TeamfightManager2.exe`
   must pass. It also refuses an address written into the shared hook code.

## 5. One family at a time

Enable a family in `ENABLED`, build (below), play, then the next. A family
that is not enabled installs nothing, so the game stays playable while
the rest is open. The order that worked, and what to play for each:

| Family | Play |
| --- | --- |
| Session | Hold at start, start, pause, resume, AI hand-back and reclaim, a full match; game speed normal at 30 and 60 fps |
| Camera, Minimap | Layout, lock and follow, edge pan, zoom, vision; the battlefield fills the screen under the top bar and the band, clicks land there; minimap size, clicks, drag. Before building, check that the battlefield window's two constants have no reader besides the three loads in `BATTLEFIELD_LOADS` (scan every RIP-relative operand) |
| Movement, Combat | Move, attack-move, stop, recall and cancel, attacks, attack cancel, Q/W/R, cast on release |
| Shop | Open, queue, buy, gold, build, slot count; with an item mod installed |
| Outline | Hover and target outlines on both teams |
| Readers | Research builds only (`--features research`): the live skill reader that records shapes for the preview table. Public builds leave this family out, so a release does not need it. With Log detail set to Verbose, one match per group of champions, then `python tools/audit_previews.py`: it lists every skill the reader did not understand |
| Tooltips | Ability numbers on a few champions, including a new one and a mod one |
| Stats | "Athlete stat rules" On, then back to the main menu: the log says `STATRULE installed sites=33` on 0.6.4, 35 from 0.6.5, 40 on 0.7.2 (`unavailable` names the site that differs). With `"practice_mode": 1` in controls.json, cast a projectile skill and a circle skill at the pinned enemies: the readout names shape B and shape A. One normal match with the rules On |

For skill shapes, a field's meaning is settled by what the game shows, not
by its position: ask for a screenshot of the skill's real area before
deciding which word is a width and which a length.

The previews of every build read each skill's numbers by name through the
skill objects' own methods (name at +0x18, get-by-name at +0x20, beside
the cooldown at +0x90). Find Hammerer W's skill method table in the new
executable (the one whose name method returns "hammerer_skill2" and whose
+0x90 reads `[rcx+0x30]`) and carry its three position guards and three
code guards (`SKILL_*_SLOT`, `ENTITY_SKILL_*_CODE` in the profile;
`LAYOUT_POINTERS`, `LAYOUT_BYTES` and the combat family's list in
`identity.rs`), plus `SKILL_PATCH_NAME_SLOT` and `SKILL_PATCH_GET_SLOT` in
`layout.rs`. The verifier checks them; they belong to the combat family.

## 6. Build and release

The usual pipeline (see CHANGELOG.md for the form of an entry):

```
cd probe
cargo fmt
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline --release
cd ..
python tools/build_dll.py
python tools/stage_package.py
python tools/verify_build.py --version X --probe-tests N
python tools/package_mod.py --version X
.\tools\install_verified_build.ps1 -Version X -PreviousVersion Y
```

`tools/build_dll.py` runs `cargo build --release --offline` with the
builder's user folder and the project folder rewritten to neutral names, so
the DLL carries no personal path (1.5.2); `verify_build.py` refuses a DLL
that still holds one. A research build (`python tools/build_dll.py
--research`) goes through the same steps; the tools read the variant from the DLL and name
its record and package `X-research` (install with `-Version X-research`).
It is never for the Workshop.

- `verify_build.py` checks every profile against its own executable: the
  installed game for its version, the kept copies for the others.
- The skill preview table (`probe/src/preview_table.json`) is rebuilt on
  every Save in the preview viewer, and `verify_build.py` fails while it is
  stale (`python tools/build_preview_table.py --check`).
- The hook tests run once per supported version, so the test count grows
  with each version. Test code in `native_adapter/windows/` must not
  define global symbols.
- Before release, play one match on every supported version with the
  same DLL; the log's install line names the version it recognised.
- `mod.mod_info` keeps the oldest supported game in its `base`
  dependency.
- After uploading with TFM2ModUploader: it resets the English Workshop
  description to the `description` field of `mod.mod_info` (paste the
  real one back) and rewrites `last_updated` in the installed
  `mod.mod_info` (restore that file from the release zip, or the
  installer reports a fingerprint mismatch).

## Dropping an old version

Delete its `v<version>/` folder, its profile, its block, its number in
`hooks!` and its fingerprint in `install`, and raise the `base`
dependency in `mod.mod_info`.
