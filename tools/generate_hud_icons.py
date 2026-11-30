"""The in-match HUD's pixel icons (1.7.11-dev6): fights, farm, rating, the
cheat mark, the skill tooltip's recharge and reach, the locked skill's lock;
and (1.7.11-dev7) the item progress column's coins and marks; (dev8) the
side panel's pin.
One art pixel = 2 x 2 screen pixels; one file per colour (`draw_sprite`
draws a PNG at its own size and cannot tint it). The tooltip's two icons are
white: their image nodes tint and fade them.

    python tools/generate_hud_icons.py

Writes probe/ui/px_*.png and tools/records/hud-icons.json (their SHA-256).
Designs (local, not in git): design/hud/hud-icons-locked/LOCKED.md and
design/hud/item-progress-locked/LOCKED.md (some shapes from the Gemini
"Neon" proposals). The respawn timer uses the state plate's skull
(tools/generate_hud_batch.py).
"""
import hashlib
import json
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / 'probe/ui'

PAPER = (238, 236, 236, 255)
WHITE = (255, 255, 255, 255)
GOLD = (243, 211, 154, 255)       # farm: what farming earns
TEAL = (148, 216, 207, 255)       # rating
SHADOW = (0, 0, 0, 192)           # the live rating's 2 px shadow
ORANGE = (245, 176, 102, 255)     # the cheat mark: caution, not a buff
INK = (11, 10, 9, 255)
YELLOW = (253, 238, 0, 255)
MUTED = (168, 163, 157, 255)
RED = (239, 100, 113, 255)

FIGHTS = ['##.......##', '###.....###', '.###...###.', '..###.###..', '...#####...',
          '....###....', '...##.##...', '#.##...##.#', '.##.....##.', '.###...###.',
          '#.........#']
FARM = ['...###...', '..#####..', '.#######.', '#########', '###.#.###', '###.#.###',
        '.#######.', '..#####..', '.#######.', '#########']
RATING = ['..#####..', '.#.....#.', '#.....#.#', '#....#..#', '#..##...#', '#########']
CHEAT = ['...#...', '##.#.##', '.#####.', '..###..', '.#####.', '##.#.##', '...#...']
RECHARGE = ['..#####..', '.###.###.', '####.####', '####.####', '####....#', '#########',
            '#########', '.#######.', '..#####..']
REACH = ['..#.....#..', '.##.....##.', '###########', '###########', '.##.....##.',
         '..#.....#..']
# The skill feedback chip's lock (6 x 6) redrawn at 11 x 12: a shackle over
# a hollow body.
LOCK = ['...#####...', '..#######..', '..##...##..', '..##...##..', '..##...##..',
        '###########', '###########', '####...####', '####...####', '####...####',
        '###########', '###########']


# Item progress (1.7.11-dev7). Our gold token (o ink edge, w light rim,
# y gold, s shade) and the empty ring for the gold still needed.
TOKEN = ['...oooo...', '..owwwwo..', '.owyyyyyo.', 'owyyssyyso', 'owyyssyyso',
         'owyyssyyso', 'owyyssyyso', '.oyyyyyso.', '..osssso..', '...oooo...']
TOKEN_PAL = {'o': INK, 'w': (255, 250, 168, 255), 'y': YELLOW, 's': (168, 155, 0, 255)}
RING = ['..##..', '.#..#.', '#....#', '#....#', '.#..#.', '..##..']
# Gemini's: the next order's >>, the waiting order's ||, the bypass tab (a
# yellow tab, an ink >>), the blocked lock (ink outline, paper shackle, red
# body).
NEXT_ORDER = ['#..#.', '.#..#', '#..#.']
WAIT = ['#.#', '#.#', '#.#']
BYPASS = ['ttttttt', 'tattatt', 'ttattat', 'tattatt', 'ttttttt']
BYPASS_PAL = {'t': YELLOW, 'a': INK}
# The blocked lock, Gemini's three layers stacked: ink outline, paper
# shackle, red body.
LOCK_OUTLINE = ['..#####..', '.#######.', '.###.###.', '.###.###.', '#########', '#########',
                '#########', '#########', '#########', '.#######.']
LOCK_SHACKLE = ['.........', '..#####..', '..#...#..', '..#...#..', '.........', '.........',
                '.........', '.........', '.........', '.........']
LOCK_BODY = ['.........', '.........', '.........', '.........', '.........', '.#######.',
             '.###.###.', '.###.###.', '.#######.', '.........']
LOCK_BLOCKED = [''.join('b' if b == '#' else 's' if s == '#' else 'o' if o == '#' else '.'
                        for o, s, b in zip(*rows))
                for rows in zip(LOCK_OUTLINE, LOCK_SHACKLE, LOCK_BODY)]
LOCK_PAL = {'o': INK, 's': PAPER, 'b': RED}
# The side panel's pin (1.7.11-dev8, design/hud/item-progress-v2): a pushpin
# with an ink outline, stuck over the panel's white edge; grey while loose,
# paper white while it holds the panel out.
PIN = ['.ooooo.', '.o###o.', '.o###o.', 'oo###oo', 'o#####o', 'ooo#ooo', '..o#o..', '..o#o..',
       '..ooo..']
PIN_GREY = (143, 138, 131, 255)


def draw(rows, colour):
    """One colour: '#' is filled. A dict maps each letter to its colour."""
    assert len({len(r) for r in rows}) == 1
    w, h = len(rows[0]), len(rows)
    im = Image.new('RGBA', (w * 2, h * 2), (0, 0, 0, 0))
    for y, row in enumerate(rows):
        for x, bit in enumerate(row):
            fill = colour.get(bit) if isinstance(colour, dict) else (colour if bit == '#' else None)
            if fill:
                for dy in range(2):
                    for dx in range(2):
                        im.putpixel((x * 2 + dx, y * 2 + dy), fill)
    return im


ART = {
    'px_fights': draw(FIGHTS, PAPER),
    'px_farm': draw(FARM, GOLD),
    'px_rating': draw(RATING, TEAL),
    'px_rating_shadow': draw(RATING, SHADOW),
    'px_cheat': draw(CHEAT, ORANGE),
    'px_recharge': draw(RECHARGE, WHITE),
    'px_reach': draw(REACH, WHITE),
    'px_lock': draw(LOCK, PAPER),
    'px_coin_token': draw(TOKEN, TOKEN_PAL),
    'px_coin_need': draw(RING, MUTED),
    'px_next_order': draw(NEXT_ORDER, PAPER),
    'px_wait': draw(WAIT, MUTED),
    'px_bypass': draw(BYPASS, BYPASS_PAL),
    'px_progress_lock': draw(LOCK_BLOCKED, LOCK_PAL),
    'px_pin_loose': draw(PIN, {'o': INK, '#': PIN_GREY}),
    'px_pin_set': draw(PIN, {'o': INK, '#': PAPER}),
}

files = {}
for name, im in ART.items():
    path = UI / f'{name}.png'
    im.save(path)
    files[f'ui/{name}.png'] = hashlib.sha256(path.read_bytes()).hexdigest()
(ROOT / 'tools/records/hud-icons.json').write_text(json.dumps({'files': files}, indent=2) + '\n', encoding='utf-8')
print(f'{len(files)} HUD icons written')
