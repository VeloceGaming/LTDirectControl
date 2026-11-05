# Game 0.7.1

The Steam update of 2026-11-04 replaced the live game with 0.7.1
(`bd011c42…1d6b`, timestamp `0x6aeac33d`, image size `0x59bd000`). The
author's decision the same day: support 0.7.0 and 0.7.1, drop 0.6.5, in one
pass. First build: 1.7.2-dev1.

Labels: **read from the code** (static analysis of the executable),
**seen in game** (with build and game version), **guess**.

## 1. What the update is

- **Read from the code:** `mod-sdk-stable/` differs from 0.7.0's only in
  `base_version.txt` (0.7.0 → 0.7.1).
- **A large recompile.** Many functions changed register allocation and
  shape: the attack function aligns 42 of 247 instructions with field
  offsets masked, the entity update 2441 of 6160, the AI functions the
  ping orders use 40 to 66 %. The draft (`tools/draft_version.py`) first
  left 154 profile anchors unknown and the function map reached 739
  functions.

## 2. How it was carried

- The function map was reseeded with every exactly placed function and
  with the large functions found by voting (masked 14-instruction windows
  of the old function, counted by the new function they land in, then
  confirmed by alignment): the viewer dispatcher (221 votes), the input
  dispatcher, the entity update, the minimap renderer, the in-game UI.
  3986 functions mapped.
- Every entry inside a function was then checked by aligning the old and
  new function with registers and frame slots masked: where does the old
  instruction land? This confirmed 394 exact and 82 "likely" entries and
  corrected five the draft had wrong:
  - the attack call site (the draft's was Q's call);
  - the W call site (the draft's was the attack call);
  - the steer and direct-step entries (one byte off);
  - one of the two copies of the shared unit draw method.
- **The input dispatcher calls in a new order.** The hooked functions were
  told apart by the fields they read: attack `0x148c1a0` (the same fields
  as 0.7.0's `0x166a330`), Q `0x149c8c0`, W `0x148c540`, R `0x149b9c0`.
  Each call passes entity, target and events in `rcx`, `rdx` and `r8`, as
  on 0.7.0; aim, steer, auto attack and move likewise.
- **Tables** were matched by shape (every slot's integer equal, every code
  slot pointing at code with the same masked bytes): Hammerer W's skill
  methods `0x415d4a0` (22/22 slots, the name method still returns
  "hammerer_skill2"), the item AI bridge `0x43140d0`, the shop stubs
  `0x1031ed0` and `0x1030a20` (slots `0x40c91e8`, `0x40c91f0`).
- **Byte patterns were read again as whole instructions.** 0.7.1 uses other
  registers in places, which changes lengths: two stat sites (8 → 7 bytes),
  the kind-and-position guard (34 → 26), the attack-type guard (6 → 7), the
  attack entry (16 → 19), one buyer gate (16 → 18).
- **Field moves:** `field_shifts.py` over the hooked functions finds no
  move of a field the shared hook code reads. The skill functions read
  `+0x218` where they read `+0x120`; the hook code does not read either.
  The viewer aligns 1176/1176 with every field equal, so the playback
  config is as on 0.7.0. The event entry is still 0x90 bytes. The in-game
  UI's type id is unchanged.

## 3. What changed for the mod (read from the code)

- **Cancel recall is a function again.** 0.7.0 built the event inline in
  the move function; 0.7.1's move ends with a jump to `0x18bc350`, which
  builds it (kind `0x1c`) with the same arguments as the stop event
  (`&events`, actor). `CANCEL_RECALL_EVENT` is that function and
  `CANCEL_RECALL_INLINE` is `None` on 0.7.1. The move function's two status
  checks (the 0x28-byte list with mask `0x3b8`, the Bombardier status) are
  as on 0.7.0.
- **Outline:** 16 unit renderer calls (`0x2abd430`), as on 0.7.0. The
  command drop has three identical copies; the one the shader setter calls
  is `0x1c6c50`, its jump table `0x3fd8114`. A one-off script checked every
  outline constant against the executable (no project tool does).
- **Minimap:** all 54 operands, in the renderer `0x2c6f370` and the input
  handler `0xa6a720`, the same instructions reading the same data. Three
  were found by value between their aligned neighbours.
- **Tooltips:** all 65 champion tables carried (the built-in lookup
  1809/1809); the sheet getters are 0.7.0's instruction for instruction, so
  the Assets read size stays 0x4c0. 17 item tables, found by the three
  marker methods (`+0x58`, `+0x60`, `+0x80`); every text method is a
  reviewed 0.7.0 method with the same code and strings.
- **Stat sites:** all 35, from the draft's census of the new code; the
  verifier checks each one's registers and frame slots.
- **Camera clamp** (added 2026-11-04, 1.7.2-dev4): the camera update
  `0x2c6c7e0` (0.7.0 `0x2f23c00`; only the viewer calls it) keeps the centre
  in `[half view - margin, 960 + margin - half view]` per axis, the margin
  loaded at `0x2c6d583` (90.0 at `0x404eef0`, normal layout) or `0x2c6d58d`
  (360.0 at `0x406ede0`, full width; flag `config + 0x4d`), both divided by
  max(zoom, 1) like the half view; a view wider than that range centres on
  480, 480. In free mode (1) the centre is the target itself, clamped and
  written back to `config + 0x24/+0x28`; the follow mode (2) eases towards
  the champion (snap under 3 units, eased up to 200), skipped while
  `view + 0x2f8` is set. 0.7.0 has the same code at `0x2f249a3`/`0x2f249ad`
  (90.0 at `0x3ffe048`, 360.0 at `0x3fe1880`). Both loads are in the
  profiles' `camera` section and `layout::CAMERA_MARGIN_LOADS`.

- **Four copies of the input dispatcher** (superseded 2026-11-04, 1.7.2-dev2: dev1 hooked `0x144c380`, never run in a match). They are reached only through jump tables, so no caller tells them apart. 0.7.0's hooked copy `0x18579a0` is the only one of its three large siblings reading field `+0xf360`; in 0.7.1 that is `0x144e1d0`, which the best one-to-one pairing (0.76) and the link order also give. Lesson: a voted function with near-identical siblings is chosen by a feature only it has, never by the vote count.

- **Two stat sites named a register that a call overwrites** (superseded 2026-11-04, 1.7.2-dev3: seen in game, a crash in the stat rules hook on dev2). At `0x1491bda` and `0x1491a20` the caster id is loaded through `r9`, saved to `[rbp + 0x178]` / `[rbp + 0x108]`, and then the game calls its player lookup; the sites now read the slot. The stat verifier checks for this now. Lesson: a register the draft re-derives must survive to the site; a call in between rules out `rax`, `rcx`, `rdx` and `r8` to `r11`.

## 4. Off on 0.7.1

- **The signal family (the ping orders)** is off: its table holds values no
  address can have (as 0.6.5's did). The AI functions it reads were
  rewritten too much for a one-pass carry (40 to 66 % aligned, 17 of them
  unmatched). Pings on 0.7.1 send what they sent on 0.6.5: the place, no
  team orders. Carrying it is open work. *Superseded 2026-11-05
  (1.7.2-dev5): carried, section 6.*
- **The research reader:** off, as on 0.7.0.

## 5. To play

Every other family on 0.7.1. **Seen in game by the author on 0.7.1, 1.7.2-dev3, 2026-11-04: all tests passed.** Superseded: "Nothing above is seen in game yet" (dev1: no skills; dev2: a crash with the stat rules on). This DLL on 0.7.0: not reported.

## 6. The signal family (1.7.2-dev5, 2026-11-05)

The ping orders' 146 anchors carried, plus six new ones (`SIGNAL_HUNT_*`,
`SIGNAL_VISION_UNITS`); `SIGNALS` is in 0.7.1's `ENABLED`. All read from the
code; **not yet seen in game.**

- **How:** the AI functions were paired by the source locations their
  panics name (file and line) and confirmed by alignment; each anchor was
  placed in its pair with registers, frame slots and fields masked; the
  tables (gate, handler and plan dispatch, the AI environment vtables) were
  read through the code that uses them. Each field value was read from the
  anchors the verifier ties it to, not from a global vote.
- **The hooked calls** (step, late drop, gate, both receive-handler calls,
  the scene opener) pass the same arguments in the same registers and stack
  slots as on 0.7.0; only frame sizes changed.
- **Fields:** the planner grew 0x360 bytes, so the brain's fields moved
  (`docs/investigation-ping-redesign-0.7.1.md` section 3): objective
  `0xe45 → 0xf2e`, trace `0x830 → 0x8f0`, big plan `0x16a0 → 0x1868`,
  PassiveLine flags `+0x1c8`, believed enemy positions `+0xe0`, the team
  queues `+0x358`, the join counters `+0x1c8`, the shared block stride
  `0xea0 → 0xf18`, `sync_follower` `0xe42 → 0xf2a`, the brain's Serpen and
  Morgard records `0xb73 → 0xc53`, `0xb93 → 0xc73`. Unchanged: the units
  table, unit position, speed and hp, the receiver's mode and clock, the
  world tick, the rally points, the spawn ticks, the AI environment object.
- **Changed code:**
  - The plan buffer is `0x4c8` bytes (0x400 on 0.7.0). The mod's rebuild
    buffer now follows `SIGNAL_PLAN_SIZE` (`windows/ping_step.rs`); it was
    a fixed 0x400.
  - The Serpen handler keeps a hunt plan by asking a plan classifier
    (`0xec8940`, `cmp byte [class], 3`) instead of `cmp dword [plan], 12`.
    The classifier's table gives class 3 for tag 12 only, so the test is
    the same; the verifier checks that.
  - The PassiveLine builder writes `push_basis` (5) and the new
    `recall_why` (0) in one dword store.
  - The publisher pick and the `sync_follower` write moved out of the
    cascade into their own function `0xeb1430`, which takes the team plan
    (it passes it to the objective setter) and then calls the rest of the
    old play function (`0xea62c0`). It is called from the per-player
    planner step at the same two places as 0.7.0's `0xec4090`, so its
    timing against the step hook is unchanged.
  - LineGanker's plan payload lost one field (`exposed_screen_tick`), so
    its lane byte is at payload `+ 0x2b` (0.7.0 `+ 0x33`), checked by the
    field names its formatter prints.
  - The vision update sets the units base before its loop
    (`SIGNAL_VISION_UNITS`).
- **The drop reasons** (the byte at team plan `+ 0xc8` with its tick at
  `+ 0xd0`, which a held Take or Defend reads): the same 30 values at the
  same 34 store sites on both versions.
- **The AI environment vtables:** 0.7.1 has seven, as 0.7.0 does; the table
  lists the same six as 0.7.0's (wrapper, two of kind 0, one of kind 1, two
  of kind 2; 0.7.0 also leaves its second kind-1 table out).
- **The verifier** (`tools/verify_native_profile.py`): where only the
  game's own register or frame-slot choice changed, the signal checks now
  compare instructions with those masked; field offsets, values and the
  registers a hooked call passes stay exact. The setter's side fields (the
  game's own, never written by the mod) are checked by pattern. Six wrong
  values planted in the 0.7.1 table (a field off by one, the 0.7.0 plan size,
  a lane, the records, the vision base, the step site) were each refused.
