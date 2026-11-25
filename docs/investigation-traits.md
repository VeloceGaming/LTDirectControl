# Investigation: athlete traits and the post-set feedback

Started 2026-11-21 (mod 1.7.5, game 0.7.3) at the author's request: manual
play should reach the base game's trait system. Two parts:

1. **A bug:** on the between-set feedback screen, the clip of a manually
   played athlete shows the athlete standing still, not what was played.
2. **A feature (optional):** the athlete's traits follow how the player
   plays.

Each finding says what kind of claim it is (see `AGENTS.md`).

## What the author knows (from playing)

- Each athlete gets random trait values; past a threshold (about 60, from
  memory) the athlete has the trait, and it shows in its in-match
  decisions.
- The only way to move a value is the feedback screen after a set: it
  shows a clip of a moment that represents a trait ("10:03–10:21, entered
  the enemy jungle from mid"), with "well played" / "don't play like that",
  and per athlete "play more aggressively" / "play more safely"; at most
  three athletes; or skip for "all starters condition +5".
- With the mod, the clip shows the athlete standing still.
- Not known: whether the buttons still change the values today.

## Findings

- **Read from the saved records** (the mod's Verbose `session-records-*`
  files, 1.7.5, game 0.7.3): every athlete record has
  `trait_values: {"0": n, "1": n, "2": n, "3": n}`. Values seen: −5 to 48.
  The same record holds `management` (condition, morale, stress, fan
  count, …) and `hidden` (condition curve, potential, …).
- **Read from the code** (0.7.3 executable strings): the traits are
  `AggressivePlay`, `DefensivePlay`, `FightJoiner`, `LaneIntervention`,
  `JungleInvade` (text keys `trait.aggressive_play`, …,
  `trait.jungle_invade`; `trait.rule`, `trait.off_hint`). **Guess:** the
  record's four numbers are aggressive (+) / defensive (−) as one axis,
  then fight join, lane intervention, jungle invade (one athlete has −5 in
  slot 0, the only negative value seen).
- **Read from the code:** each stored replay athlete (`MatchReplayAthlete`)
  holds `traits` and `trait_tickets`; a `TraitTicket` is
  `{tag, from_tick, until_tick}`. The AI's plan reasons include
  `TraitFightJoin`, `TraitLaneGank`, `TraitJungleInvade` next to
  `OtherGank`, `Line`, `AttackNexus`, …; and a `trait_trade_adjust` score
  term. **Guess:** the tickets are the moments the feedback screen offers,
  recorded when an athlete acts on a trait.
- **Seen in game** (the author's screenshot): the feedback screen offered
  Sunna, the manually played athlete, an "invaded the enemy jungle from
  mid" moment, so tickets are recorded for manual play too (or for the
  AI's intent in that run; see the open questions).
- **Read from the SDK:** the server side can write records
  (`record_set_json`, `athlete_set_json`). **Seen in game** (1.2.3,
  2026-10-14, docs/investigation-played-result.md): an athlete record write
  from the mod was accepted by the server and seen by the client about
  13 s later. So a mod can change trait values, as far as the interface
  goes.
- **Read from the SDK:** simulations have an origin kind: server
  pre-simulation (1), the match on screen (2), spectate (3), **replay (4)**,
  tool (5). **Read from the code (the mod):** the mod steers the controlled
  athlete only in the match on screen (2); every replay simulation gets the
  game's own inputs. So the standing-still clip is not the mod blanking a
  replay; it is how the game replays a match it did not drive itself.
- **Read from the saved records:** no trait value changed across the
  author's last 30 saved snapshots (matches 3849 to 3861, game dates
  2027-07-24 to 08-01); whether feedback was given in between is unknown.

- **Read from the saved records** (session-result file of match 3855
  set 2, 1.7.5): the stored replay (`MatchReplay`, as the SDK returns it)
  holds `seed`, `game_tick`, both teams' strategy and personal tactics,
  bans, and per athlete `traits` and `trait_tickets` (for example
  `JungleInvade` from tick 19320 to 28320), but no input list. **Guess:**
  the clip is the set simulated again from the seed with the AI deciding,
  not a recording; then the controlled athlete should move as AI, so
  something stops it (one suspect: the mod's native hooks, which key on
  the athlete, not on the simulation).

## 1.7.6-dev1 in game (2026-11-21, the author, game 0.7.3)

Match 3861, the author controlled the mid laner (athlete 612) in both sets;
2-0, so one feedback screen (after set 1). No clip for 612; the author
watched the ADC's (1536) and the support's (1610) clips, both "roamed to
mid", 1:01 to 1:11.

- **Seen in game:** the clips are wrong but nobody stands still: the ADC
  walks from the enemy's first tower and never leaves the bottom lane; the
  support teleports, then walks to mid; the enemies are in the wrong places.
- **Read from the log:** while the feedback screen was open (and while the
  clips played) no simulation called the mod's player AI: no `TRAIT SIM
  start` of any kind, and the native hook counters (`NATIVE TRAFFIC`) did
  not move. So the clip's re-run does not go through the mod at all; the
  mod neither stops nor steers anyone in it. The 86 `TRAIT SIM start`
  lines are all kind 0 (Unknown, no match id), before the match.
- **Read from the saved records:** trait values did not change when the
  screen closed, but did by the next set's start: 1536 slot 2 48 → 41,
  1610 slot 2 0 → 6, every other value unchanged. Both clips were
  lane-intervention moments, so **slot 2 is LaneIntervention** (read from
  the records; one match). Which buttons were clicked: asked.
- **Guess:** the clip re-simulates the set with the AI for every athlete
  (the stored replay holds no inputs), so once a human played, the re-run
  is a different game from the one played: the "moment" it shows is the
  tick range from the real set, in a game that went elsewhere. The
  standing-still case would be the same divergence seen differently.

## Reading pass on the feedback code (2026-11-21, game 0.7.3)

All **read from the code** unless marked.

- **The moments come from a re-run, not from the set you saw.** The
  function that builds the feedback data (`game-core/src/data/feedback.rs`,
  0x01659e80) calls the game runner (0x016349a0, `simulation/game/runner.rs`)
  and the scene detector (0x016316c0, `simulation/game/scene_detector.rs`):
  it simulates the set again and finds the moments in that run. The
  feedback screen (`game-view/src/logic/client/set_feedback.rs`) starts a
  thread named `set_feedback` at scene open (0x0244d940) for the replay.
- **The AI plan marks the trait moments.** `game-ai/src/plan/handler/
  scene_feedback.rs` (0x00e88140) holds the audit lines
  `[TRAIT_AUD] invade_reached`, `gank_linger_enter`,
  `gank_linger_established`, `join_came_to_me`: the AI's planner records a
  moment when its plan reaches it. For an athlete the mod controls, the
  AI's brain keeps planning while the mod gives the inputs, so a ticket for
  that athlete is the AI's intention, not what the player did (**guess**
  for the live run; the re-run is all AI anyway).
- **The game's own developers know the runs drift apart:** the executable
  holds `[GamePlayDone] server/live simulation diverged on set …
  Recorded player statistics use the authoritative watched result; replay
  simulation divergence still needs investigation.` So even without the
  mod, a re-run is not guaranteed to match the watched set.
- **The re-run does not call the mod's player AI** (seen in the 1.7.6-dev1
  log: no simulation reached `think` after the set). One gap: a `think`
  without a simulation view returns before logging; unlikely, not ruled
  out.
- **Trait slots** (read from the saved records, 3855 and 3861; consistent
  with every ticket seen): slot 0 aggressive (+) / defensive (−), slot 1
  fight joiner, slot 2 lane intervention (confirmed by the clicks), slot 3
  jungle invade. One click moved a value by 6 to 7 (seen in game; the game
  shows the shift); the change lands when the next set starts.

## Feasibility (2026-11-21)

1. **Make the game's clips show the real set:** feed the controlled
   athlete's recorded commands into the feedback re-run. Needs a new native
   hook in the runner (the SDK is not called there), a recording of every
   command, and every other thing the mod changed in the live set replayed
   too (stat rules, pings' walks, team calls, strategy edits). Any
   mismatch snowballs, and the game drifts even without the mod. Low
   chance of a faithful result, high upkeep. Not recommended.
2. **The mod's own moments from the real set:** the mod already samples
   the live match every tick; it can detect invade / gank / join / trades
   for the controlled athlete from real positions. Shown as the mod's own
   feedback (with a small minimap replay of the real positions, recorded
   during the set), and/or written straight into `trait_values` through the
   official record interface. SDK only, no new native hook. Medium work.
3. **Interim honesty:** after a set the player controlled, mark the game's
   clips as "AI re-run" (or hide Watch). Small; needs one UI hook on the
   feedback screen.

## Decision (2026-11-21, the author)

The clip cannot be fixed: only a full render like the game's would be worth
it, and that means replaying everything the game draws (feasibility level C,
rejected for cost and upkeep). The post-set clip after a manually played set
is a known incompatibility, documented, not fixed. The feedback buttons
still work (seen in game), so trait control is not lost. Only the career
feature is pursued: traits follow the real play of the controlled athlete,
shown and switched on the feedback screen's own panel.


1. How the feedback clip is made: a re-run of the set (replay kind 4) from
   the seed with each player's recorded inputs, or the game's own AI
   re-deciding. The answer decides the fix. If inputs are recorded, the
   mod's inputs for the controlled athlete must reach that record (the
   mod gives them to the game through its own input channel, so the
   question is why they are not replayed). If the AI re-decides, the mod
   would have to feed its recorded commands to the replay itself.
2. Whether the buttons change `trait_values` today (a before/after read of
   one athlete across one feedback screen answers it).
3. Which trait each record slot is, the threshold, and how much one click
   moves a value.
4. Where tickets are recorded: from the athlete's actions (position: "from
   mid into the enemy jungle") or from the AI's plan reason. For manual
   play only the first measures what the player did.

## Next

1.7.6-dev1 (2026-11-21, the author's go-ahead) is that diagnostic,
Verbose only, no behaviour change: `TRAIT SIM start` for every simulation
that is not the match on screen or the pre-simulation, `TRAIT SIM sample`
for the controlled athlete in it every 30 ticks (position, the game's
input, the mod's), `CLIENT SCENE` changes, and athlete records saved at
`feedback-open` and `feedback-close`. Built and installed, not yet played. (A local build: removed again 2026-11-25 and never committed.)
