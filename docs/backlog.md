# Backlog

What is left to do, as of 1.2.3 (2026-10-15; 1.0.0 was the first public release). Finished and declined items
are listed at the end for reference.

Sorting rule for feature ideas (user, 2026-10-15): would a standard MOBA give
it to every player? If yes, it can be a main feature. If it is an advantage a
MOBA does not give (information the game hides), it belongs in a clearly
labelled cheat/fun section and is never promoted as the mod's identity.
Ideas should serve the match itself (in-game experience), not additions
around it; the other mod's ping feature is the model of a well-scoped
addition (not to be copied).

## Open

1. **Match freeze (0.77.2 and 1.0.0, once each; both with the Riot item
   mod).** The simulation worker stops mid-match while the screen stays
   responsive. The 1.0.0 report read `last_step=Outside`: not the mod's
   per-player work or pacing wait. 1.0.1 logs the worker's call stack
   (`WORKER STALL stack n/3`), marks the native hooks as steps and counts
   the players begun in the frozen tick; if it recurs, read those lines.
2. **Skill previews.** 0.75.2 decodes Ice Mage R (cone), Bard R (aura) and
   Exorcist R (area at the cast), matched to `champion_info`; Gunner Q/R/W,
   Bard Q, Exorcist W and Executioner W are single-target or self buffs and
   correctly show no area. 0.75.3: Dancer R as a fan of 4-10 blades from
   her kill stack; Cavalry Knight R (a speed buff and road) shows no
   direction guide. Bard W (changed by the 0.74.1 landing rule) is untested in game.
   The user keeps observing every champion's preview over time.
   Known limits, accepted for now: buff-dependent skills (SwitchByBuff)
   show the unbuffed version; dashes that stop at the first unit (Rush) have
   no known end; timed dashes are drawn one body wide.
   Keep the PREVIEW TREE / PREVIEW ROSTER logging until previews are done.
   **Rethink (2026-10-16, user):** the live reader cannot cover Workshop
   champions by design (170 custom DLL effects across 30 items; about 25
   JSON shapes it does not decode), and the user will not describe champions
   to agents. Findings and a proposed design, not yet decided:
   [investigation-preview-sources.md](investigation-preview-sources.md)
   (read champion files first, then watch and learn; unit-targeted skills
   keep a reticle; no "could not read" crosshair).
   **Decided 2026-10-20 (author):** watching play was measured and cannot
   give widths or areas (investigation section 6); read the champion files
   first. Stage 1 (1.5.0-dev2): the file decoder reads the remaining JSON
   shape types. Stage 2 (1.5.0-dev4): read the 8 data base champions from
   the bundle at start instead of the baked copy. Stage 3 (1.5.0-dev5, the
   author's option A): a skill not understood shows only its cast style,
   an arrow toward the aim or a landing ring, instead of a crosshair.
   Also 1.5.0-dev3: dashes follow the skill's main purpose.
   **Agreed order (author, 2026-10-21):** 1 record every champion's decoded
   shapes (development build, background matches too) into a table;
   2 a standalone viewer that draws every skill from the table and the
   champion files, for quick review; 3 fill the unread skills (Harpooner R
   and about 11 more) in a starter list keyed by champion and skill, which
   also serves custom-code Workshop skills; 4 ship the table, the live
   reader only in development builds; 5 research reading the active
   in-game patch (the author expects a small hook). Read from the code:
   skill range, cast style and target type come live from the combat hook
   (`native_adapter/windows/combat.rs`), which stays, so ranges keep their
   patched values without the live reader; only a few radius or width
   values would miss patches. **Superseded 2026-10-21:** patches may change
   a size on 87 of 236 skill kinds, and players can edit sizes in the
   database editor; step 5 became reading each skill's current numbers by
   name from the game's own skill objects (no new hook), and the live
   reader stays for research builds only (below).
   **Step 4 done in stages (1.5.0-dev15 to dev18, the author 2026-10-21):**
   the shipped `preview_table.json` holds each skill's shape with every size
   as a game number by name, the live cast range or a fixed number; the mod
   reads those numbers from the controlled athlete's skill objects, so
   previews follow database edits and balance patches (seen in game: Hammerer
   W after an edit to 150). Public builds leave out the live reader, its
   per-version tables and the research logs (`--features research` keeps
   them). Plan: `local/plans/skill-preview-step4.md` (not in git). Open: the
   Hellion R and Mistguide R size picks; Workshop champions not in the table
   use their file's numbers.
   **Viewer cards from the game's files (2026-10-22, the author's option
   A):** a champion the game can field that no match has recorded gets a
   card from its data file (how each skill is cast, its range and numbers;
   "from the game's files, not seen in play"), so a new champion can be
   assigned on the day it appears without a research build (Beta 2's
   Bombardier, Ferryman, Gladiator, Hypnotist). Champions whose skills run
   custom code answer no sizes: their sizes are typed and stay fixed.
   Not covered: a future champion built into the game's code (no cast kind
   in any file).
   **Ring at attack range + extra (1.5.0-dev31, the author's option A):**
   an assignable type for a skill that adds attack range (Bombardier Q
   deploys for +`move_distance`): the ring follows the live attack range and
   the skill's number by name; while the champion is already in that mode
   (the move-blocking status), it shows the range packing returns to.
   **Noted by the author, 2026-10-21, for later design work:** (a) the dash
   preview (chevrons to the landing point) is hard to see during a fight
   and needs a new design; (b) a line skill's meaning is not shown: Harpy R
   (a dash that damages along its way) and Harpooner W (a projectile strip
   that stops at the first unit hit) are both drawn as the same plain strip.
   **Settled the same day (author, from League):** League draws Hwei QE (a
   lingering area strip) and Hwei EQ (stops at the first unit hit) with
   the same line preview, only the width differs; so Harpy R and Harpooner
   W stay one line type, distinguished only by width. No "stops at the
   first unit" or "moves the caster" options.
   **Earlier note, superseded by the order above:** replace the live reader for the 60
   compiled base champions (about 37 version-specific entries per game
   version, 7 anchors and about 30 effect addresses on 0.6.4) with a table
   generated once from the live reader (shape kinds and sizes) plus the
   bundle's `champion_info` numbers read at start. Gains: no preview entries
   to carry per game version. Loses, until the active in-game balance patch
   can be read: patched numbers (the patch settings allow range ±10 %,
   projectile speed ±10 % and, for a few skills, radius, width or
   projectile radius to change), and a game update that changes a size is
   missed until the table is regenerated. Best done after reading the
   active patch is solved.
3. **Ability tooltip numbers ("…").** Native descriptions are enabled for
   all champions since 0.69.1, with the old resolver as fallback. Of 204
   localized entries, 6 are confirmed in logs and 198 are unobserved. Needs
   broader in-game testing. See
   [investigation-tooltips-native.md](investigation-tooltips-native.md) and
   `tools/audit_tooltips.py`.
   Item effect text: since 1.5.0-dev29 the game's own item text method
   fills the values (no more "…" for the four base items with value
   slots); not seen in game yet. See
   [investigation-item-text.md](investigation-item-text.md).
4. **Emotes and performance validation.** The user accepted the built-in
   wheel and display controls (0.79.0–0.79.1). Static PNG import/library
   assignment is implemented in 0.80.0; native imported texture loading
   after restart still needs user testing. Custom sounds and animated
   imports are deferred. Detailed performance capture/reporting is available;
   lower-spec hardware and extended compatibility runs remain outstanding.
   See [emotes-and-performance.md](emotes-and-performance.md).
5. **Stats panel values from items.** Haste, lifesteal and penetration are
   summed from buffs; check them against the game's own panel with items
   that grant them (`STATS own raw` lines, every 10 s).
6. **UI refactor (later, when the user is motivated).** Option 1 of the
   customisation discussion: let modders restyle the HUD without editing
   Rust templates. The background colour (0.76-0.77.2) is the built-in
   limited customisation meanwhile.
7. **Translations.** All 17 game languages ship (1.0.0); the wording is
   untested by native speakers except Traditional Chinese, and Hawaiian is
   best-effort. Fix reports go into `probe/lang/<code>.json`.
8. **The game's own frame cost (investigation only, later).** The game
   runs at a modest frame rate without the mod, also on a PC that runs
   large 3D games well (user observation, 2026-10-11; not measured). Measure
   where a frame goes with the mod's features off: the viewer and worker
   hooks can time the game's own steps, and background matches compete for
   CPU. Decide afterwards whether anything is worth attempting; a cost in
   how the game draws is not something a mod can realistically change.
   Since 1.0.6 a low frame rate no longer slows the match.
   **2026-10-17, seen in game (the author):** 240 Hz monitor, vertical
   sync off, frame limit 144 (read from `config/game/base.json`), yet 58
   to 80 fps depending on where the camera looks; one core near 100 %,
   the rest idle; fullscreen a few frames better than borderless. Read
   from the code: the game draws through SDL 2.26 on its main thread. So
   the limit is the game's own per-frame drawing work on one thread, not
   a cap. **Decision (the author): measuring and any improvement are a
   separate mod**, not part of LT Takeover; this item is closed here.
   Constraint for that mod: two mods cannot hook the same instruction, so
   it must not take LT Takeover's viewer or worker hook sites.
   **Answered 2026-10-17** by a profiler capture (LT Frame Lab,
   `docs/investigation-frame-profile-2026-10-17.md` there): the game draws
   with Skia over OpenGL on one thread; the time is spread over hundreds
   of functions (hottest 0.7 %), the driver (30 %) and the allocator
   (13 %). Structural, not patchable by a mod. LT Takeover's own cost in a
   match is 0.7 ms per frame (its capture, same day).
   **Seen in game 2026-10-17 (Frame Lab 0.3 sampler, all mods on):** LT
   Takeover is the only mod with a measurable share of the drawing thread
   in a match, 9–12 % counting the game and Windows work done on its
   behalf (about 1.4 ms of a 14 ms frame; 2–3 % in its own code). Every
   other mod's DLL is under 1 %. Two load hitches were charged to LT
   Takeover: 159 ms entering the management screen (78 % of its samples
   in LT Takeover's call chain, allocator-heavy) and 99 ms on the title
   screen (100 %, inside `bcryptprimitives`). Candidate item: find what LT
   Takeover does at those two moments and move it off the drawing thread.
   Done in 1.3.7 (background fingerprint, chunked roster scan; seen in
   game 2026-10-18: title share 100 % → 33 %, management 159 ms at 78 %
   → 55–66 ms at 0–30 %).
   **Seen in game 2026-10-18 (Frame Lab 0.6, all threads, all mods):**
   across the simulation threads LT Takeover's call chains account for
   0.74 of a core in a match (by-mod rule, so the game's work inside its
   hooks is included), more than Smarter Combat AI (0.66) or Drakes
   (0.41); the game itself 2.8 cores of 4.76 sampled. The hot path is
   known from the PERF lines: the steering hook and its owner fast-reject
   run about 170,000 times a second on the simulation threads. Candidate
   item: measure the hooks' own share on those threads (Frame Lab's
   address file for `other` threads maps to the hook relays) and cut the
   per-call cost or the call count. Context: with NVIDIA's threaded driver
   mode, load on other threads costs drawing-thread frames (A/B runs the
   same day), so this is frame rate, not only CPU.
   **Closed 2026-10-18 (seen in game, Frame Lab 0.6.2 own-code figure):**
   of the 0.77 cores by call chain, 0.07 is the mod's own code; the rest
   is the game's steering and path-finding running inside the hooks,
   which the game runs with the mod off too. Nothing to cut on the
   simulation side. The drawing-thread side was compared with the POV
   mod (0.8 % own code with more UI, against our 2.4 %): the gap is the
   UI-tree design (about 100 nodes rebuilt as property text every frame).
   1.3.11 made the unchanged check cheap (seen in game: HUD 379 → about
   200 µs, strip 199 → about 120 µs per frame); skipping the whole
   rebuild was declined as unsafe, and moving the HUD to direct draws
   is a rewrite not worth a 2 % frame gain. The optimisation pass ends
   here by the author's decision.
9. **Enemy threat info on hover**: declined 2026-11-21, see Declined.
10. **Mechanical polish** (ideas, 2026-10-12). Input buffering (the next
    skill is queued during an animation and fires on the first possible
    tick); cast at maximum range when the cursor is beyond a skill's range,
    as a setting; spectate a teammate while dead, with a key to cycle. All
    three lean on the mod's low input delay. 2026-10-15: buffering and
    spectate-while-dead are main features (standard MOBA behaviour); see
    items 16 and 17. **Superseded 2026-11-21 (the author):** input
    buffering is declined with the casting bar; the other two ideas stay.
11. **Practice tool** (idea, 2026-10-12). A sandbox toggle: reset
    cooldowns, set gold and level, refill health, spawn a target dummy.
    The no-cooldown test cheat (Home+End) is the start of it; it would also
    shorten skill-preview testing after a game patch. Cheat/fun section.
    Stage 1 in 1.2.8 (development, 2026-10-16): Advanced > Debug >
    "Practice tool". Enemies hold still, health and cooldowns refill,
    Home+Insert lines the enemies up at the cursor, `practice_lineup` in
    controls.json drafts named champions, and a readout of the last shots
    (needs the stat rules installed). Declined by the author (2026-10-16):
    controlling an opponent to test ten champions a match (much of the mod
    assumes the controlled athlete is on the player's team). Open: a lab
    room without a save; the game has a `GameTest` scene (`SceneKindV1`
    5) that the official interface cannot open, so whether a mod can reach
    it needs native research first. 1.2.10: everyone but the player holds
    still and pulled enemies are pinned. 1.2.12 (2026-10-16, the author):
    out of the settings window, a debug tool like no-cooldown; switched on
    only by `"practice_mode": 1` in controls.json (read at game start), so
    the lineup still applies from the draft. Kept rough on purpose.
12. **Controller support** (idea, 2026-10-12; low priority). The user
    barely uses a controller and would have to tune an input type they do
    not play with.
13. **Ultra rapid fire mode** (idea the user liked, 2026-10-12). A match
    option where everyone has almost no cooldowns; the no-cooldown test
    cheat is most of it. Cheat/fun section.
    1.7.6-dev1 (2026-11-25, not yet seen in game): the cooldown cheat in
    Settings > Advanced > Cheats (0 to 99 %, global and per champion) with
    "Everyone in the match" (URF); the Home+End test cheat is removed.
14. **Career wall**: declined 2026-11-21, see Declined.
15. **Athlete stat rules in manual matches** (the user's first priority;
    design agreed 2026-10-15, not built). **Superseded 2026-10-21:** built
    and released in 1.3.0 as an experimental setting, Off by default
    (Settings › Advanced › General: Collision margin for every shot, the
    Accuracy/Dodging reaction band, your Dodging no longer shrinks your body,
    AI-versus-AI vanilla), seen in game on 0.7.0 and 0.6.4. **Game 0.6.5
    (2026-10-21, read from the code):** the game now scales Accuracy and
    Dodging by a per-athlete slump factor, multiplies Dodging by 200 and
    reworked the reaction gates, so the rules are off on 0.6.5 in
    1.5.0-dev22 and back on in 1.5.0-dev23 (the band uses the game's
    effective values, and a fifth gate is hooked; author's choices; the
    gates are hooked a new way, [migration-0.6.5.md](migration-0.6.5.md);
    not yet seen in game). **Later refinement (the author, 2026-10-21):**
    bring the manual average hit rate closer to 0.6.5's own calculation
    (its gates now also delay reactions to accurate casters and speed them
    up against inaccurate ones). The `STATRULE gate` lines (Verbose) show
    the game's gate next to the band's for each shot. Still open, as
    ideas: whether your Dodging enters the AI aim roll, and the optional
    incoming-shot telegraph (both below). Findings in
    [investigation-stat-rules-0.6.4.md](investigation-stat-rules-0.6.4.md);
    the withdrawn 1.2.1 attempt is on the local branch
    `backup/1.2.1-stat-rules`. Decisions:
    - **Collision is fixed.** No dynamic collision of any kind in a
      manually played match: the stat margin is one constant for every shot
      the player fires, at every kind of target, and the player's own
      Dodging term is zero (**superseded 2026-10-21, the author:** the
      player's body counts as a neutral Dodging 50 instead, 1.5.0-dev24;
      zero made the player easier to hit than any athlete while the stat
      did nothing for them). Starting constant 5 game units, the game's own
      clamp floor; the user wants to see it in game before judging it (draw
      the registering width in the skill preview; a testing overlay of
      collision bodies in the cheat section). AI-versus-AI shots stay
      vanilla.
    - **Enemy reaction to the player's shots** follows the gap
      caster Accuracy − dodger Dodging, mapped into a human band. Starting
      curve: gap −100 → 6..9 ticks, 0 → 10..14, +100 → 16..22 (anything
      near 400 ms was rejected as a guaranteed hit). Floor and ceiling are
      Advanced settings while testing; defaults frozen afterwards. **Superseded 2026-10-21 (the author, after testing on 0.6.4):**
      defaults floor 12, ceiling 35 ticks (1.5.0-dev26), to follow the base
      game's reaction differences more closely. The
      game's deterministic per-projectile choice is kept. **Superseded
      2026-10-29 (the author, 1.7.0-dev3):** the curve takes the base
      game's shape (fast for most gaps, rising steeply near +100),
      stretched between floor and ceiling; floor 2 and ceiling 132 give the
      game's own gate on the line Accuracy + Dodging = 100. The ceiling
      slider goes to 132 ticks; defaults stay 12 and 35 (now -100 12..13,
      0 15..18, +100 24..35).
    - **The player's Dodging** must still matter. The game already uses it
      in the AI aim roll (investigation, section 4); whether to replace that
      roll with the same gap is undecided. A telegraph of incoming enemy
      shots whose lead time scales with Dodging is wanted as an option,
      behind a toggle, since it changes how the game plays; its value is
      limited to slow projectiles (section 5). A mix of both is expected.
    - **Build approach:** intercept the derived values at the producers,
      not the 21 collision consumers (collision prototype finding); scope
      every change to the controlled athlete, check identity before any
      lock, keep an off switch; A/B test with Crossbowman Q as the
      prototype document describes.
    - Open before building: whether the learned dodge policy reads the
      stats directly. (Which collision shape each skill type takes is no
      longer needed, 2026-10-16: 1.2.11 hooks the 11 shape-A floors as
      well, so the margin setting reaches every shot; see the 0.6.4
      investigation, section 7a.)
16. **Casting bar**: declined 2026-11-21, see Declined.
17. **Death recap** (2026-10-15). While dead, the damage sources of the
    last few seconds. A standard MOBA feature, so a main feature; pairs
    with spectating a teammate while dead (item 10).
18. **Match chat look-ahead on 0.6.5** (low priority, the author
    2026-10-21). 0.6.5 shows the match 15 seconds behind the simulation,
    probably so match chat can comment on what is about to happen (guess).
    1.5.0-dev22b removes that delay for the match on screen, because the
    player controls the live simulation, so chat now comes as things
    happen. Wanted: a more graceful answer that keeps the look-ahead where
    it does not hurt control (details in
    [migration-0.6.5.md](migration-0.6.5.md)).
19. **Shop build plan and saved builds** (the author, 2026-11-18; design
    approved in `design/hud/review-build-plan.html`, the author's local
    design folder). Stage 1, the band with drag to reorder, remove with
    Undo and prices by position: 1.7.5-dev2, seen in game 2026-11-18.
    Stage 2a, a My builds tab: up to six builds per champion numbered 1 to
    6 (no names), a last-match card set apart in yellow, Load (replaces the
    queue, Undo), a red × to delete, items dragged from a card into the
    band, Save under Clear: 1.7.5-dev3, seen in game 2026-11-18 except the
    last-match card. The rest in one build, 1.7.5-dev4, not yet seen in
    game: band tooltips, the gold on the reach line, dragging from the grid
    and Recommended, stage 2b (the win–loss record per build, credited to
    the build last loaded that match, read from the result screen's header
    text keys, seen in game 2026-11-18 on the blue side) and stage 3, then
    in 1.7.5-dev5 changed from hint A (corners; the author found them not
    good in game) to hint B, a tag rising above the tile. Stage 3 as first
    planned: the ready hint A on the HUD strip (corners snap
    onto the next-purchase tile once when the gold first covers it; never
    in base; the yellow breathing stays).
20. **Traits follow your play** (idea, the author 2026-11-21; on hold, the
    author is thinking it through). The controlled athlete's real moments
    in a set (jungle invade, lane intervention, fight join, aggressive or
    defensive play, read from its real positions and actions) nudge its
    trait values automatically, at most a few points per set (one feedback
    click is 6 to 7). Shown and switched on the feedback screen's own panel.
    Proposed in two stages: detect and show only, then write the values.
    Open: the rules, the cap, whether unused traits decay. Findings, the
    trait slots and the decision that the post-set clip after a manual set
    cannot be fixed: [investigation-traits.md](investigation-traits.md);
    mock: `design/traits/mock-real-moments.html` (local).
21. **More cheats** (idea, 2026-11-25; saved, not now, the author). More
    rows on Settings > Advanced > Cheats, built like the cooldown cheat
    (one value for all champions, optional per-champion values, "everyone
    in the match", the HUD glyph, the one-tick refresh buff when turned
    off). Read from the code: the official interface's buff (`BuffV1`) has
    move speed, attack speed, range and size (`radius_mult`) values, and
    `undying`, `cc_immune` and `ignore_wall` switches, so no new hook is
    needed. Guess: how each behaves in game (a cooldown value of -100
    froze the cast); each needs a test in a match.
22. **Camera at the nexus explosion** (seen by the author on 1.7.10-dev9,
    2026-11-29). When the nexus explodes while you control your athlete,
    the camera does not fly to it. Guess: the mod keeps the camera until you
    leave the battlefield, so the game's ending shot cannot move it. Not
    known whether earlier versions did the same. To do: find how the match
    end can be recognised (the official interface or the game's code), then
    hand the camera back at that moment.
23. **Preview viewer limits** (noted 2026-12-03, the author: fix later, not
    now). Found while making a cone's opening a game number (1.7.14-dev8).
    Read from the viewer's and the mod's code:
    - every piece faces the aim: no turning (a wall across the aim, a cone
      facing backwards, a line at an angle);
    - the Cast part (where the preview starts, how it aims) comes from the
      game and cannot be changed;
    - a size is one game number times a factor, or two multiplied: no
      adding (radius + 10, base + bonus) and no dividing one by another;
    - counts and angles (lines, blades, spread, opening) take a typed
      number or a game number as it is: no factor;
    - every game number used as a distance is divided by 1000 (right for
      distances; anything else needs a factor of 1000);
    - "length 0 means the cast range" holds for Line and Fan of lines, not
      for Shot and Blades;
    - the projectile flag (stat-rule margin) is offered only on lines,
      shots and fans, not on a circle where a projectile lands;
    - the level slider changes only the cast range in the drawing (guess:
      whether game numbers grow by level);
    - changes reach the game only after a restart.
    Likely worst: turning, the number maths and the length-0 rule.
## Done

- The outline next to the dense-sprite engine (1.7.12, 2026-11-30; seen in game by the author on 0.7.4 with League Heroes: Dragons & Baron): `native_adapter/windows/shared_renderer.rs`. Old design leftovers gone from the package (1.7.12-dev1).

- Item purchase progress, pixel HUD icons and pixel digits (1.7.11, 2026-11-30; seen in game by the author on 0.7.4): the target's route as its tile's border, the side panel with a pin, the turret while recalling, in base or dead. Locked designs in `design/hud/` (`hud-icons-locked`, `item-progress-locked`, `item-progress-v2`, `font-numbers`; local).

- HUD redesign, second part (1.7.9, 2026-11-27; seen in game by the author on 0.7.4): the spectating deck and character select, the button row as raised keys, the Paused and Dead plates, the skill feedback chips, the attack range ring with a colour choice. Locked designs in `design/hud/*-locked/` (local).

- Shop window redesign (1.7.8, 2026-11-26; seen in game by the author on 0.7.4): League-style compact window, icon filter column in four groups with hover names, filters from item effect text (Lethality), Recommended and My builds without the column. Design pages `design/hud/shop-redesign-*.html` and `shop-dev4-mock-*.png` (local).

- Performance overhaul (1.6.0, 2026-10-25; seen in game by the author on 0.6.4, 0.6.5 and 0.7.0 Beta 2): typed UI writes, then the HUD strip, state plate, session strip, stats panels and screen effect drawn directly; about 96 fps against 82 on 1.5.3 on the same match, the mod's own work per frame halved. The former item 19 (the A/B with `perf_hide_mod_ui`, the probe `perf_draw_probe`) is recorded in [investigation-direct-draw-hud.md](investigation-direct-draw-hud.md); both switches ship, default off. Accepted as is: the match-start hitch.

- Game speed buttons in AI control (1.5.1, 2026-10-22): after F12 the game's speed buttons work (seen in game by the author on 0.6.5 and 0.7.0 Beta 2); its pause works and F11 takes control back at 1x (seen in game on 0.6.5, with 1.5.1-dev1); control always runs at 1x. The highlight button stays without effect (the author's decision). Supersedes the 0.78.2 line below: a speed change no longer hands the match to the game. Design note: `design/pacing/spectator-speed-2026-10-22.md` (the author's local design folder, not in git).

- Preview table protection (1.5.1, 2026-10-22; read from the code, the viewer Save and table check seen by the author on 0.7.0 Beta 2): skill-shape recordings merge instead of being replaced, the shipped table keeps every champion unless one is dropped by name, the viewer's Save rebuilds it, and `verify_build.py` fails while it is stale.

- Ground ring rollback (1.3.19, 2026-10-18; read from the code, rollback not yet seen in game): restores the original 1.3.16 debug-based ring drawing and click pulse, removes the dedicated redesign module and its tests. Character-shaped outlines, compatibility settings and unrelated HUD changes are preserved. Play checklist: `local/testing/TESTING-1.3.19.md`.

- **Rejected / superseded, 2026-10-18:** both Ground ring redesigns below are removed in 1.3.19 at the author's request. **Seen in game (1.3.18, author; game version not stated):** champion rings too wide and fading behind champions unsuccessful. The old implementation records below are retained as history; their earlier "not seen in game" statements describe their build stages.

- Ground ring readability and finish (1.3.18, 2026-10-18; read from the code, not seen in game): League-inspired tapered front crescent, readable rear arc, pale inner edge, larger attack clamps and cut-corner tower-base brackets. Supersedes the thin four-arc appearance after the author's 1.3.17 feedback; compatibility and picking are unchanged. Play checklist: `local/testing/TESTING-1.3.18.md`.

- Ground ring redesign (1.3.17, 2026-10-18; read from the code, not seen in game): dedicated segmented team-coloured foot halos, a stronger attack marker with side chevrons, fixed-size brightness feedback on clicks and tower-base brackets. Selection/debug geometry and compatibility policy stay separate. Play checklist: `local/testing/TESTING-1.3.17.md`.

- Larger charge marks and one-time ready flash (1.3.10, 2026-10-18; read from the code, not seen in game): centred 10 × 8 px marks and a 400 ms pale-gold inset slot glow. Multi-use skills flash from zero to available uses, not for extra charges while usable. Red refusal feedback takes priority. Play checklist: `local/testing/TESTING-1.3.10.md`.

- Cooldown edge endpoint (1.3.9, 2026-10-18; read from the code, fix not seen in game): the moving line and its trail stop at the ready cue's 2 px inset, preventing the coded backward step when recovery finishes. The author's 1.3.8 report and remaining in-game check are in CHANGELOG.md and `local/testing/TESTING-1.3.9.md`.

- HUD slot feedback and motion pruning (1.3.8, 2026-10-18; read from the code, not seen in game): dark red unavailable-press feedback confined to the bottom skill slots, multi-use charge marks, match-start effects removed, and the shop's opening sweep removed while its fade stays. Author's play checklist: `local/testing/TESTING-1.3.8.md`.

- Public release 1.0.0: mod ID `lt_direct_control`, name "LT Takeover:
  Open-Source Direct Control", author Layton; the game's SDK no longer in
  the repository (`tools/prepare_sdk.py`); Steam Workshop description by the
  user. The Home+End no-cooldown test option stays in as a small easter egg
  (single player only).
- Languages (0.82.0-0.83.2): every mod text in all 17 game languages, Auto
  detection from the game, all-script font fallbacks, duplicate click
  callbacks after window rebuilds dropped (`ui_click`).
- Whole build plan from the start (0.78.0-0.78.1): the game's buy-new
  decision runs once (answer discarded) so Riot fills slots 5-6; the shop
  opens by itself afterwards.
- AI control (0.78.2): the game's layout toggle works; speed or View Match
  Result hands the match to the game; left matches skip the mod's per-tick
  work.

- Stats panels (0.77.0-0.77.3, accepted): own stats left of the Q slot
  (C toggles), League-style left-click selection with a target frame
  (face or tower / jungle / minion glyph, health and shield, 12 stats).
- Background colour (0.76.4-0.77.2): one setting moves every surface,
  frame and hover grey by the same offset (`ui_theme`); text inks fixed.
  Stat icons (game sheet plus the mod's sprite sheet) also in shop filters.
- Skill preview redesign (0.75.0-0.75.3, accepted) from the user's design
  (kept outside git); the 0.75 Drawing test setting was
  removed after acceptance (0.77.3 housekeeping).

- Selection pass (0.72.0-0.72.3, accepted): bodies measured from the art,
  placed with the game's draw data; the agreed League-style ranking.
- Skill previews (0.71-0.74.3): 13 native effect types decoded; landing
  and post-dash placement rules.
- Testing aid (0.74.1-0.74.3): Home+End, no cooldowns (+900 haste).
- F11 also pauses (0.67.0).
- Shop "Vanilla order" option, default on (0.67.0).

## Declined

- **Enemy threat info on hover, career wall, casting bar and input buffering** (backlog items 9, 14, 16 and part of 10), declined by the author on 2026-11-21 when choosing what follows the shop build plan. The death recap (item 17) stays open, not now. The items as they stood:

  9. **Enemy threat info on hover** (idea, 2026-10-12). Hovering an enemy
     shows which of its skills are on cooldown. Its attack range ring was
     part of the idea, but the other direct-control mod already has that, so
     the cooldowns are the part that would be new. Cheat/fun section by the
     2026-10-15 rule.

  14. **Career wall** (idea the user liked, 2026-10-12). A page of the
      player's manual-control records: kills, pentakills, most-played
      champion, win streaks. Fits the direction the user named the same day:
      playing as one athlete, like a sports game's career mode. Lower
      priority since 2026-10-15: the match itself comes first.

  16. **Casting bar** (accepted 2026-10-15, with item 10's buffering).
      A bar under the champion showing the current action's progress with
      the hit tick marked and a pip for the buffered skill; display only.
      Guess: skill actions carry the same duration and hit-tick fields the
      attack hook already reads, to confirm on 0.6.4. What the user finds
      lacking in today's one-slot, one-second buffer is still to be named.

- A refactor of the five source files over 3,000 lines (`movement.rs`,
  `abilities.rs`, `player_hud.rs`, `shop_ui.rs`, `skill_preview.rs`) and
  their 200 to 320 line functions, found by the brief code review of
  2026-10-23 (format, lint with warnings denied and 624 tests pass; hooks
  guarded; the problem is reading size, not safety). The author,
  2026-10-23: drop the refactor, on the condition that the files stop
  growing. The rule is in docs/modding.md ("Keep files small");
  `tools/check_source_size.py` enforces it from `tools/verify_build.py`.
  A split stays possible later as a stage of pure moves with its own test
  sheet, after the 1.5.x preview work lands.
  **Superseded 2026-12-03:** the author asked for the cleanup after the
  0.8.0 migration. New limits: 1,000 lines a file, 150 a function, with
  shrink-only ceilings for what was over (docs/modding.md, "Keep files
  small"). Stage 1 (1.7.15-dev1) moved the big files' tests out; stages 2
  and 3 split the working code and the long functions.

- Working out the health part of a skill value ("100 + 50% AP + 10% max
  health" as one number, like the attack and ability power parts since
  1.4.3). The author, 2026-10-21 (option A): keep the game's wording. The
  text does not say whose health it means and the data does not either:
  usually the caster's (Ogre W, Android W), but Voodoo Shaman R hurts
  enemies by a share of their own maximum health. A wrong number is worse
  than an honest percentage.

- The design's 550 ms dash reveal (user, 2026-10-09: "means little and can
  backfire").

- Esc on the shop also opens the game's Esc menu (user, 2026-10-09: too
  much work for a small thing). The SDK cannot consume keys and the game
  opens the menu through a path not yet found.
