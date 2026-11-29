# Investigation: sound effects for gold, purchases and the mod's interface

Written 2026-11-28. Question from the author: the game is short on sound
feedback. Can the mod add its own sounds for gold earned, item purchases
and its own interface, sounds that stay pleasant after hundreds of plays?

Every finding is labelled:

- **Heard**: the author listened (the mod's sounds, or League of Legends
  recorded on the author's PC).
- **Measured**: numbers from those recordings (pitch, loudness over time,
  split into low / middle / high bands with ffmpeg filters and a small
  FFT script).
- **Guess**: plausible reasoning, not tested.
- **Rejected**: tried and judged wrong by ear.

Nothing here is in the mod yet. No mod code was written.

## 1. Short answer

Updated 2026-11-28 (sheets 6-14).

- Three interface sounds are chosen (key click, switch on, switch off).
- **Gold is chosen (heard)**: S3, a short single strike made by a script
  (section 11), played at one of five notes with burst ducking (section
  12). Purchase candidates built from it are on sheet 14 (section 13).
- What worked was simplicity, not layers. League's three-layer coin
  (sections 6-8) explained what a coin sound carries, but every attempt
  to rebuild it failed by ear. Minecraft's experience orb, one smooth
  quiet strike at a wide random pitch, became the model instead.
- Earlier short answer, superseded 2026-11-28: "a good coin sound is
  three layers fused into one event; the next step is a listening tool".
  The tool was built (section 9), but shaping a sound by hand did not get
  there; scripted recipes judged sheet by sheet replaced it.

## 2. Scope

- **Gold**: any gold jump that is not passive income. The passive income
  pattern (amount and timing) still has to be read from a match log
  before the rule can be written.
- **Purchase**: buying an item.
- **Interface**: the mod's own keys and toggles. One sound may be reused
  for several states.
- **Not**: recall finished. The game already plays a recall sound while
  casting; a second, different sound at the end would mix two styles.
  Level up also exists in the game already.

How the mod plays sound (read from the code): the SDK's
`play_sound(path, volume)`. It has no pitch setting, so a random pitch
means shipping 3-4 copies of a sound at different pitches and playing
one at random. It takes a volume, but cannot stop a sound early.
Format: wav, mono, 44.1 kHz, 16-bit (decided by the author 2026-11-28).

Mono or stereo: the SDK documentation says nothing about channels (read
from the code). Of 400 sound files in installed Workshop mods, 272 are
stereo (measured), so stereo most likely works (guess, not seen in game).
Our sounds have no width, so mono is enough.

## 3. Rules (agreed with the author)

1. One simple strike. No melody: a tune gets tiresome when repeated.
2. Pitched above the noise of a fight, and quiet.
3. A clean start and a soft, natural fade. Never cut a tail short.
4. Frequent sounds get a small random pitch, so twenty in a row sound
   like a shower of coins, not a machine gun.
5. Weight follows rarity: gold small, purchase bigger, clicks tiny.
6. One shared "material" across the family (the purchase is built from
   the coin).
7. Pleasant first, then the mod's own calm, warm feel. It only has to
   not clash with Teamfight Manager 2, whose own effects are mostly
   generic; imitating them would make ours generic too.
8. Judge every candidate in a burst (12 hits in about 2 seconds, like a
   minion wave), not only alone.

Two corrections from the discussion: meaning and timing make a good
sound feel rewarding, but cannot rescue a tiring one (the classic
platformer coin: two notes, buzzy, loud, identical, made for one coin at
a time). And "fit the game" was demoted below "pleasant".

## 4. What was tried

| Sheet | What | Result |
| --- | --- | --- |
| 1 | Sounds synthesised by a script | **Rejected**: two of them too loud; quality "not satisfying" |
| 2 | Kenney free (CC0) packs, sorted per role | **Rejected** |
| ElevenLabs 1 (free plan) | Agreed prompts | Free plan refused most takes ("busy"); switch clicks came back near silent (-50 dB); purchase had crowd noise ("shop" in the prompt) and ran 3 s |
| ElevenLabs 2 (paid plan) | Object-only prompts, 1 s, prompt influence 0.7 | **Heard: chosen** key click 1, switch on 1, switch off 1. Gold and purchase rejected |
| ElevenLabs 3 | "Game-style" chimes and jingles | **Rejected** |
| 4 | High bell / coin tap / glass ping, tails kept, burst test; one hand-built bar sound | Bell best of four, still **rejected**: "way too high pitched and too little layering" |
| 5 | Hand-built thud + lowered bell | **Rejected**: "I can catch them separately" (the layers did not fuse) |
| Author's layers | The author's own ElevenLabs thud and coin, layered in the Sound Lab, then with a synthesised body | **Rejected**: the body "always sounds weird" (it doubled the thud's low end). A lower ring sounded brighter (heard), but no balance sounded good |
| 6 | ElevenLabs gold takes in six styles | **Rejected**: high quality but generic, not clicking with the game. The author widened the brief: any sound that fits and stays pleasant, not only coins |
| 7 | Direction sampler, six directions | D3 "has potential"; D2 and D2b noisy |
| 8 | Plucks and tones, five prompts | P1 best, still short of the quality wanted |
| Minecraft orb | Reference, section 11 | Turned the work to simple scripted strikes |
| 9 | Six scripted strike recipes (R1-R6) | The high ring sounded "segmented" (heard) |
| 10 | R1 in five versions, one change each | Cause found: an overtone pair 70 Hz apart beating fast. B, C, E smooth; D a little less; A (as before) obvious (heard) |
| 11 | R1-R6 rebuilt: pair 5 Hz apart, better pitch shifting (soxr) | R1 liked, but wanted a little softer. Random ranges +-2 and +-4 great; -7..+5 "pretty cool" |
| 12 | R1 softened in steps (S0-S5), played at -12 dB | **Heard: chosen** S3 (less click, less shine, lower pitch) |
| 13 | S3 in bursts, four pitch rules | **Heard**: B and C both good; C chosen with only its volume part (section 12) |
| 14 | Purchase built from S3, five versions | Same family as the gold, but generic; purchase needs a much heavier sound (heard) |
| 15 | Heavier purchase: four scripted, three ElevenLabs bases x 3 takes, coin on top | **Heard: chosen** H5-sack-3 ("really good") |

The chosen interface sounds are kept in `local/elevenlabs/picked/` (not
in git).

ElevenLabs notes:

- The paid plan has no "busy" refusals and costs about 3-5 credits per
  take (the free plan charged 50).
- Prompts work best naming one object ("a single gold coin dropped on a
  wooden table"), with "isolated, silent background". Places ("shop")
  pull in background noise.
- Licence: on the free plan, attribution is required and commercial use
  is not allowed; on a paid plan neither applies. Check the plan in use
  when a sound is generated before shipping it.

## 5. Reference recordings

League of Legends sounds were recorded on the author's PC as a study
reference only. They stay in `local/League-sfx-reference/` and are never
shipped or committed.

- First recordings (`gold.m4a`, `purchase.m4a`) went through a video
  editor and were very quiet (gold peaks at -44.6 dB, **measured**).
- Re-recorded straight from the PC's output (loopback), all other game
  audio muted, mono WAV, 48 kHz (`re-record/`): gold peaks around
  -25 dB, the background about 25-30 dB below the coin (**measured**).
  Mono loses nothing: the stereo original's left and right differed by
  about 22 dB less than the sound itself.
- In the long take (`gold-3.wav`, 131.7 s), 125 bright onsets were found
  and each scored against the coin's "fingerprint" (its four ring
  pitches shifted together). The author then listened to the top
  candidates. The test was fooled once (a high-scoring hit that was not
  gold), so the author's ear decided.

## 6. Findings: the gold sound

**Measured** unless marked.

- **One fixed recording.** Two clean hits from separate recordings show
  the same ring pitches and nearly the same low / middle / high shape,
  20 ms by 20 ms.
- **Three layers starting at the same instant:**
  - a thump in the middle band (250-2000 Hz) that falls about 10 dB
    within 60-100 ms;
  - a low body (under 250 Hz) that wobbles for about a second;
  - a ring: about 4050 and 9350 Hz at the strike, about 6440 and 7140 Hz
    ringing later. These are not in tune with each other, which is what
    makes it sound like metal rather than a musical note.
- The three bands peak within about 6 dB of each other; the ring is a
  little on top.
- Fades over about a second.
- **Random pitch.** Hits the author confirmed as pure gold sit at 0, 0,
  0, -0.3, -0.6, +1.1 and +1.5 semitones from the first clean hit. A hit
  with an auto-attack on top read -0.7. A range of roughly +-1.5
  semitones fits (**guess**, from 7 hits).
- **Earlier misreading, superseded 2026-11-27**: the low band was first
  dismissed as background rumble. Band timing showed it starts with the
  hit; the author confirmed nothing else was playing.

## 7. Findings: the purchase sounds

**Measured.**

- **Cheap item**: contains the gold coin (its ring pitches, about 0.3
  semitone lower), plus a warm body around 440 Hz that peaks about 0.1 s
  after the strike, plus extra sparkle around 10-11 kHz. About 1 second.
- **Big item**: the same sound as the first `purchase.m4a` (rings at
  about 7750, 3350 and 2150 Hz). About 3 seconds, with a heavy low body
  that stays strong for about a second; the highs fade first, so it gets
  warmer as it dies. Much louder than gold: in the first two
  recordings, made with the same settings, the purchase peaked about
  15 dB above the gold.
- A quiet swell before the big purchase is the shopkeeper (heard), not
  part of the effect.

## 8. Why these sounds work (guess, from the findings)

- **Each layer carries information.** The thump says "you did it"
  (contact), the low body says "how much" (weight, warmth: without it a
  coin is shrill), the ring says "gold" (identity, above the fight).
- **Fused into one event**: same start, balanced levels. Separate
  sources glued together are heard as two sounds (sheet 5).
- **Survives repetition**: no melody, a random pitch small enough to stay
  one sound, quiet, and a tail that lets quick kills overlap into a
  shimmer.
- **Purchases scale with value**: built from the coin (same family), a
  bigger item gets a longer, louder, heavier sound. A rare event can
  afford ceremony; a frequent one cannot.
- **Physically believable**: one impact, a natural ring-down, the low
  parts lasting longest, like a real heavy object.

What we take is the principles, not League's sound or its pitches.

Superseded in part 2026-11-28: rebuilding these layers did not work for
us (sheet 5, the author's layers, sheet 6). The lessons that held are
"survives repetition" and "purchase built from the coin"; see section 11.

## 9. The listening tool

`tools/sound_lab.html` lets the author shape a sound by ear: the three
layers (synthesised with sliders, or a loaded sample), their timing and
balance, the random pitch range, single and burst playback, a reference
file to compare against at the same loudness, and export of the chosen
sound as the mod's wav format (plus its pitch copies).

Result (heard): it worked, but shaping a good sound by hand was hard and
the starting material was not good enough. Sheets built by script and
judged by ear replaced it. The tool stays for later tuning.

## 10. Open questions

- Telling earned gold from passive gold (section 15).
- Whether to scale the purchase sound with the item's price (the shop
  knows prices). An idea, not a proposal.
- How loud each sound plays in the game: to be set in game, since the
  author's player may level loudness.
- Whether the interface sounds (ElevenLabs, stereo 48 kHz) still sit well
  next to the scripted gold once converted to mono 44.1 kHz.

## 11. The Minecraft lesson and the chosen gold sound

Minecraft's experience-orb pickup (a file the author found, kept in
`local/Minecraft/`, never shipped) was studied as a second reference.

- **Read from the Minecraft wiki**: played at volume 0.1 (its level-up
  plays at 0.75), pitch 0.55-1.25, about -10 to +4 semitones.
- **Measured**: one strike, main pitch about 2535 Hz, a close overtone
  pair at about 6075 / 6154 Hz (about 2.4 times the main pitch), faint
  sparkle at 8.6 and 11 kHz, an instant start, gone in about 0.47 s; the
  higher pair outlasts the main pitch.
- The author's conclusion: it is simple and very short; the quality lies
  in the design, not in elaborate generation.

Why a scripted strike sounded "segmented" (sheets 9-10): two overtones
30-90 Hz apart beat 30-90 times a second, heard as a chopped ring. With
5 Hz between them they beat slowly, heard as a gentle shimmer. Pitch
shifting by simple straight-line resampling added grit to high sounds;
ffmpeg's soxr resampler replaced it from sheet 10.

**S3, the chosen gold sound** (0.5 s, mono):

- main tone 2000 Hz, fading with a 0.10 s time constant;
- an overtone pair at 2.76 times the main pitch, 5 Hz apart, at 0.28 of
  its level, fading with 0.16 s;
- a faint sparkle at 5.4 times, at 0.04, fading faster;
- a 1.5 ms soft noise click at 0.05;
- a 3 ms rounded start and a 30 ms end fade.

The script that makes it is kept with the local sound work. Softness was
asked for explicitly, and the softer versions (less click, less shine,
lower) won.

## 12. Bursts: how repeated gold hits are played

Sheet 13 played the same two bursts (12 spread hits 90-260 ms apart; 6
dense hits 40 ms apart, like an area spell) four ways:

| | Rule | Heard |
| --- | --- | --- |
| A | Random pitch within +-4 semitones | not chosen |
| B | One of five notes (-5, -3, -1, +2, +4 semitones: a pentatonic set, which does not clash when hits overlap), never the same note twice in a row | good |
| C | B, plus ducking: each hit with others in the 150 ms before it is 2.5 dB quieter per such hit, at most 6 dB, and its tail is shortened | good |
| D | C, but the notes climb while hits come fast | not chosen |

**Chosen (author, 2026-11-28): C with only the volume part.** The game
cannot stop a sound early, so the shortened tail would need a second set
of files; the volume part needs none (`play_sound` takes a volume).
Measured: in the dense burst, B peaks about 4 dB above C.

The ideas behind B and C came from an A/B sandbox page the author made
with another AI tool. Its other ideas were not taken: a second "bounce"
note (breaks rule 1) and a 3.8 kHz noise tick (too sharp).

So the mod would ship five pitched copies of S3, one per note.

## 13. Purchase built from the coin (sheet 14)

Five candidates, each the S3 recipe made bigger, about 2.5 dB louder
than one gold hit, each heard alone and right after a gold burst:

1. P1: the coin plus the same coin an octave lower (0.8 s).
2. P2: the coin with a slower fade (1.2 s).
3. P3: the coin plus a soft low note two octaves down (0.9 s).
4. P4: a small pouch, three coins within 0.14 s (0.66 s).
5. P5: P2 plus the lower coin and a faint low note (1.4 s).

Result (heard): same family, but generic; a purchase needs much more
weight.

## 14. The chosen purchase sound (sheet 15)

Sheet 15 tried weight from depth, not loudness (same peak as sheet 14):
the coin recipe played at 400 and 250 Hz with long fades, a poured
handful, a soft landing, and three ElevenLabs bases (a heavy coin sack set
down, a chest lid closing, a big brass coin), three takes each, with the
S3 coin laid on top at the same instant.

**Chosen (author, 2026-11-28): H5-sack-3.** ElevenLabs prompt: "A single
heavy leather sack full of gold coins set down gently on a thick wooden
table, one soft deep thud with a short muffled coin jingle, isolated,
silent background", 1.5 s, prompt influence 0.7, paid plan. The take is
trimmed to its start (tails kept), the S3 coin added at 0.45 of its level,
0.9 s long. Measured: background noise below -120 dB, so clean.

## 15. Telling earned gold from passive gold

**Read from the code** (the SDK, 2026-11-28): the game has no "gold
received" event, but each player has counters the mod can read every
tick: gold, kills, assists and CS (minions and jungle camps the player is
credited with). The SDK notes that epic objectives reward the whole team
and do not count as a kill for anyone. The mod's log never recorded gold
gains (only purchases), so there is no measured pattern yet.

Proposed rule (**guess**, untested): play the gold sound when the
controlled player's gold rises in the same moment as their kills, assists
or CS rise. Passive income raises gold alone, so it stays silent, without
needing to know its amount or timing.

To confirm in game: whether gold rises in the same tick as the counter
(or a few ticks later), and which other sources (objectives, towers) give
gold with no counter change. A short log line in a test build would show
both.

The author's answers (2026-11-28, from playing, not from a log):

- Gold arrives at exactly the same moment as the counter.
- Objectives pay the whole team wherever they stand: the bottom laner is
  paid when the top laner takes a tower, and players far away are paid
  when their team kills Serpent or Morgard. No counter changes for them.
- These rewards can be changed in the game's database settings, so a
  fixed amount or a fixed list of objectives would go wrong in some
  players' setups.

Revised proposal (**guess**, untested): two triggers, neither using fixed
amounts.

1. Personal gold: gold rises in the same tick as kills, assists or CS.
2. Team gold: gold rises with no counter change, and the rise is not the
   passive tick. The passive tick is learned during each match (the amount
   and spacing that keeps repeating), so changed database values are
   followed automatically.

A log line in the first test build shows whether the learned passive tick
holds (for example if it grows during a match).

## 16. Interface sounds next to the others (sheet 16)

The picked clicks converted to the mod's format (mono 44.1 kHz; `key_new`
was stereo 48 kHz, but its left and right differ by about 31 dB less than
the sound, so mono loses nothing, measured). Clicks set to peak -16 dB,
below gold (-12) and purchase (about -9.6), per rule 5. Heard alone and in
a short scene: presses, a toggle, a gold wave, a purchase, one kill.

Heard (author, 2026-11-28): one family for now, to be judged again in
game. `key_new` chosen over `key`. The clicks are a bit quiet; the author
prefers a separate volume setting for them over a fixed louder level.


## 17. Built into 1.7.10-dev1 (2026-11-28)

The chosen sounds and rules above are in the mod as 1.7.10-dev1 (see
`CHANGELOG.md`), with the Sound settings page. Installed, **not yet seen in
game**: loudness against the game's own sounds, the gold rule (read from the
code and unit tests only) and the passive-tick learning are to be judged
in a match.

## 18. Gold sound replaced (1.7.10-dev3, 2026-11-28)

Seen in game on 1.7.10-dev2 (author): the gold triggers work, but S3 "feels
very out of place". The author: a simple tune "almost always sound like
phone ringing". The author then edited an ElevenLabs coin take by hand (EQ,
smoothed tail) toward League's style; attempt 1 replaced S3 (sheet 17,
choice B: full level, untouched). Pitches -1.5 to +0.5 semitones (five
files). Measured: mostly shimmer above 6 kHz plus a low thump and a quiet
middle, unlike S3's single 2 kHz tone; about 7 dB quieter to the ear than
S3 at the same peak. Superseded: section 11's "S3, the chosen gold sound"
(2026-11-28).

## 19. Released in 1.7.10 (2026-11-29)

After dev1 to dev8 the author called the sound work done ("Good", seen in
game on 1.7.10-dev8). Final set: the author's gold coin (pitches -2 to +2
semitones), the coin sack for purchases (at the shop click when bought at
once), `key_new` for keys and the shop opening and closing, the window tick
(UIClick-shop-2) for the shop and settings windows, switch on/off; no hover
sound. Loudness: the game's effects are far denser than our hits (section
in the CHANGELOG, dev5); squeezing broke the hits (sheet 19, heard), so the
hits play as three copies; Mod sounds starts at 100%, each kind at 75%. The
author's own shop open/close mixes worked but "doesn't sit well" (dev7) and
were replaced by the key press. Not done: an enemy champion kill sound (only
"if we really want").
