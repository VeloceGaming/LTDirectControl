"""Make the ping system's PNG assets (1.7.2-dev7) from the author's design.

    python tools/generate_ping_assets.py

Reads design/pings/glyphs-pixel.svg and glyphs-pixel-extra.svg (the
author's pixel glyphs; the extra sheet adds personal, team, assist me and
poke), never writes them, and writes
probe/ui/pings/*.png at exactly the size the mod shows them (UI pixels,
1920 x 1080), colours baked in. Writes tools/records/ping-assets.json
(every file's SHA-256, its size, each glyph's colour, the sources'
digests, the wheel's geometry) and the same file digests into
tools/records/ui-graphics.json.

- **Glyphs.** Each glyph is 11 x 11 art pixels of one colour inside a
  13 x 13 grid with the dark #1c1a18 outline, drawn 6 screen pixels per art
  pixel on the sheet. The cells are read back from the sheet's rectangles
  (matched to their names by the labels under them, not by position) and
  written at four screen pixels per art pixel (52 px: the wheel's slots),
  two (26 px: the pin, the answer stack) and one (13 px: the minimap pin),
  nearest-neighbour, so every pixel is exactly an art pixel's colour. The
  extra sheet's personal and team markers are not read (1.7.2-dev7; until
  then written at 39 px for the halves, superseded 2026-11-05). The
  "all in" glyph is the extra sheet's green banner, labelled `all in
  (banner)` (1.7.2-dev6; until then the label was never matched and the
  contest swords stood in, superseded 2026-11-05). The sheet's
  "greyed" glyph is not used (nothing greys since dev15).
- **The wheel** (1.7.2-dev7, League's layout, design/pings/mock-wheel-
  league.png, whose script mock-wheel-league.py is the geometry and colour
  reference): eight 45 degree slots around the hub, one 3 px gap
  everywhere (each straight edge parallel to its boundary ray, 1.5 px
  inside; the ring starts at the hub + 3 = 29 px). The four sub slots
  (down-right, down-left, up-left, up-right: the team's calls) are closed
  sectors to 164 px, fill #2b2926 at 0.55, a 2 px edge #4b4a49 all round,
  the shadow black 0.25 at (2, 3). The four main slots (right, down,
  left, up: the personal pings) are open at the border: fill #1f1d1b at
  0.88 and the 2 px edge on the straight sides and the inner arc only,
  solid to 164 px and fading to transparent at 190 px. Hot: fill #3a3622
  at 0.9, edge #fdee00, the same shapes. Each slot is its own 400 x 400
  picture (`slot_<direction>` and `slot_<direction>_hot`) centred on the
  wheel; the hub (26 px, the emote wheel's material, unchanged since
  dev17) a 220 x 220 one. The generator refuses to run when a 52 px glyph
  at its hot size (1.12 x) at radius 116 would not fit its slot with the
  gap (the mock's `fits` check; pings/wheel_draw.rs tests the same).
  Rasterised with sharp (tools/rasterise_svg.cjs). Superseded 2026-11-05
  (1.7.2-dev7): dev17's ring 34..100 px in two halves (`half_left`,
  `half_right` and their hot pictures) and the fan's 72 px slot square
  (`slot`, `slot_hot`), removed; before that dev14 to dev16's four sectors
  62..148 px and the centre disc 57 px.
- **The pin.** A placeholder until the author draws one in this style: a
  dark box with a 1 art pixel #1c1a18 outline and a point under it, at two
  screen pixels per art pixel (34 x 40) and one (17 x 20, the minimap);
  the glyph is its own image node over it.

Superseded 2026-11-04 (1.7.1-dev15): dev14's 45 pictures from the
celestial sheets (glyphs-celestial-a.svg, mark-celestial.svg), rasterised
with sharp: the rim arc's notches, the glyphs and pins with their colour
baked in, the card's state glyphs. Removed.
"""
import hashlib
import json
import math
import re
import struct
import subprocess
import tempfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DESIGN = ROOT / 'design' / 'pings'
OUT = ROOT / 'probe' / 'ui' / 'pings'
RECORD = ROOT / 'tools' / 'records' / 'ping-assets.json'
UI_RECORD = ROOT / 'tools' / 'records' / 'ui-graphics.json'
SOURCES = ['glyphs-pixel.svg', 'glyphs-pixel-extra.svg']


def svg(width, height, view, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="{view}">{body}</svg>')


# ---- Pixel art (written directly: nearest neighbour, no rasteriser) ----

OUTLINE = (0x1c, 0x1a, 0x18, 0xff)
GRID = 13  # cells per side, the outline included
CELL = 6  # screen pixels per art pixel on the design sheet
# The sheet's labels by glyph name (the label under each glyph).
LABELS = {'go': 'go', 'defend': 'defend', 'enemy missing': 'missing',
          'take objective': 'take', 'contest': 'contest', 'leave (retreat)': 'leave',
          'push': 'push', "I'm coming": 'coming', 'coming / accepted': 'accepted',
          'busy': 'busy', 'declined': 'declined', 'assist me': 'assist',
          'poke (range)': 'poke', 'all in (banner)': 'allin'}
# Every glyph the mod draws at the three sizes, in the order the record
# lists them. The extra sheet's personal and team markers are not read
# (the two halves they marked went in 1.7.2-dev7).
GLYPHS = ['go', 'defend', 'missing', 'take', 'contest', 'leave', 'push', 'coming',
          'accepted', 'busy', 'declined', 'assist', 'poke', 'allin']
# Pixel sizes: four, two and one screen pixels per art pixel.
SCALES = {52: 4, 26: 2, 13: 1}


def colour(text):
    text = text.lstrip('#')
    return tuple(int(text[i:i + 2], 16) for i in (0, 2, 4)) + (0xff,)


def png(width, height, pixels):
    """An RGBA PNG from rows of (r, g, b, a) tuples."""
    raw = b''.join(b'\0' + b''.join(bytes(p) for p in row) for row in pixels)
    def chunk(kind, data):
        body = kind + data
        return struct.pack('>I', len(data)) + body + struct.pack('>I', zlib.crc32(body) & 0xffffffff)
    head = struct.pack('>IIBBBBB', width, height, 8, 6, 0, 0, 0)
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', head) + chunk(b'IDAT', zlib.compress(raw, 9))
            + chunk(b'IEND', b''))


def scaled(grid, k):
    """A cell grid (rows of colours or None) at `k` screen pixels a cell."""
    clear = (0, 0, 0, 0)
    rows = []
    for row in grid:
        line = [c or clear for c in row for _ in range(k)]
        rows.extend([line] * k)
    return rows


RECT = re.compile(r'M(\d+),(\d+)h(\d+)v(\d+)h-(\d+)z')


def cells(group, origin_rows=0):
    """A 13 x 13 grid of colours from one glyph group's two paths."""
    grid = [[None] * GRID for _ in range(GRID)]
    for d, fill in re.findall(r'<path d="([^"]*)" fill="(#[0-9a-fA-F]{6})"', group):
        for x, y, w, h, back in RECT.findall(d):
            x, y, w, h = int(x), int(y), int(w), int(h)
            assert int(back) == w and x % CELL == 0 and y % CELL == 0 and w % CELL == 0 and h == CELL, d
            for cx in range(x // CELL, (x + w) // CELL):
                row = y // CELL + origin_rows
                assert grid[row][cx] is None, ('overlap', group[:60])
                grid[row][cx] = colour(fill)
    return grid


def glyph_groups(sheet):
    """Each named glyph's group: the groups drawn at 6x (translate, then
    shape-rendering) matched to the label centred under them."""
    groups = re.findall(r'(<g transform="translate\((\d+),(\d+)\)" shape-rendering="crispEdges">.*?</g>)', sheet)
    labels = {(int(float(x)), int(float(y))): t for x, y, t in
              re.findall(r'<text x="([\d.]+)" y="([\d.]+)"[^>]*>([^<]*)</text>', sheet)}
    out = {}
    for group, gx, gy in groups:
        gx, gy = int(gx), int(gy)
        label = labels.get((gx + GRID * CELL // 2, gy + 94))
        if label in LABELS:
            out[LABELS[label]] = group
    return out


def glyph_grids():
    grids = {}
    for source in SOURCES:
        sheet = (DESIGN / source).read_text(encoding='utf-8')
        for name, group in glyph_groups(sheet).items():
            assert name not in grids, ('two sheets name', name)
            grids[name] = cells(group)
    assert set(grids) == set(GLYPHS), sorted(set(GLYPHS) ^ set(grids))
    return grids


def main_colour(grid):
    """The glyph's one colour besides the outline (asserted: exactly one)."""
    found = {c for row in grid for c in row if c}
    assert OUTLINE in found and len(found) == 2, found
    (main,) = found - {OUTLINE}
    return '#%02x%02x%02x' % main[:3]


def pin_grid(scale_cells=17):
    """The placeholder pin: a 17 x 17 box (outline, dark fill) and a 3-row
    point under its centre, 17 x 20 cells; the glyph's 13 cells sit inside
    at (2, 2)."""
    fill = (0x1a, 0x15, 0x10, 0xcc)
    w = scale_cells
    grid = [[None] * w for _ in range(20)]
    for y in range(17):
        for x in range(w):
            edge = x in (0, w - 1) or y in (0, 16)
            grid[y][x] = OUTLINE if edge else fill
    # The point: outlined, the box's bottom edge open above it.
    for x in (7, 8, 9):
        grid[16][x] = fill
    for y, (a, b) in zip((17, 18, 19), ((6, 10), (7, 9), (8, 8))):
        for x in range(a, b + 1):
            grid[y][x] = OUTLINE if x in (a, b) else fill
    return grid


# ---- The wheel (rasterised shapes) ----
# The geometry and colours of design/pings/mock-wheel-league.py (the
# author's approved mock 7), screen pixels 1:1. pings/wheel_draw.rs draws
# with the same values; the record keeps them and a Rust test compares.

HUB = 26  # the hub's radius (the gesture's dead zone)
GAP = 3  # one gap everywhere: between the slots and around the hub
R_IN = HUB + GAP
R_OUT, R_OPEN = 164, 190  # the sub slots' edge; the main slots fade out by R_OPEN
R_GLYPH, GLYPH, HOT_GLYPH = 116, 52, 1.12  # where wheel_draw.rs puts the glyphs
SLOT_BOX = 400  # each slot: a 400 x 400 picture centred on the wheel
HUB_BOX = 220  # the hub: 220 x 220 centred on the wheel
EDGE, HOT_FILL, HOT_EDGE, HOT_ALPHA = '#4b4a49', '#3a3622', '#fdee00', 0.9
MAIN_FILL, MAIN_ALPHA = '#1f1d1b', 0.88
SUB_FILL, SUB_ALPHA = '#2b2926', 0.55
# The slots in the gesture's order (pings/gesture.rs: 45 degrees each,
# clockwise on screen from right), their picture names, main or sub.
SLOTS = [(0, 'right', True), (45, 'down_right', False), (90, 'down', True),
         (135, 'down_left', False), (180, 'left', True), (-135, 'up_left', False),
         (-90, 'up', True), (-45, 'up_right', False)]
# The hub as before 1.7.2-dev7 (the emote slot's material).
FRAME, FILL = '#4b4a49', '#1c1a18'
FILL_ALPHA = 0xee / 255
SHADOW = 'fill="#000000" fill-opacity="0.4"'  # the emote slot shadow, 0x66


def pt(r, degrees):
    t = math.radians(degrees)
    return r * math.cos(t), r * math.sin(t)


def edge_angle(r, b, inward):
    """The angle at radius r of the slot edge that runs parallel to the
    boundary ray at b, GAP / 2 inside the slot (a constant-width gap)."""
    d = math.degrees(math.asin((GAP / 2) / r))
    return b + d if inward > 0 else b - d


def outline(a, r_out):
    """A slot's four corners: outer start, outer end, inner end, inner start."""
    b0, b1 = a - 22.5, a + 22.5
    o0, o1 = edge_angle(r_out, b0, 1), edge_angle(r_out, b1, -1)
    i0, i1 = edge_angle(R_IN, b0, 1), edge_angle(R_IN, b1, -1)
    return pt(r_out, o0), pt(r_out, o1), pt(R_IN, i1), pt(R_IN, i0)


def fits(a):
    """The glyph square at its hot size inside the slot at angle a: 3 px
    clear of the ring's edges, 2 px clear of the gap."""
    cx, cy = pt(R_GLYPH, a)
    h = GLYPH / 2 * HOT_GLYPH
    for dx in (-h, h):
        for dy in (-h, h):
            x, y = cx + dx, cy + dy
            if not R_IN + 3 <= math.hypot(x, y) <= R_OUT - 3:
                return False
            for b, side in ((a - 22.5, 1), (a + 22.5, -1)):
                t = math.radians(b)
                if side * (y * math.cos(t) - x * math.sin(t)) < GAP / 2 + 2:
                    return False
    return True


def sector(a, main, hot):
    """One slot as the mock draws it, around (0, 0): a sub slot closed with
    its shadow and edge all round; a main slot open at the border, its fill
    and its edge (the straight sides and the inner arc) solid to R_OUT and
    fading out by R_OPEN."""
    edge = HOT_EDGE if hot else EDGE
    if not main:
        (x0, y0), (x1, y1), (x2, y2), (x3, y3) = outline(a, R_OUT)
        d = (f'M{x0:.2f},{y0:.2f} A{R_OUT},{R_OUT} 0 0 1 {x1:.2f},{y1:.2f} L{x2:.2f},{y2:.2f} '
             f'A{R_IN},{R_IN} 0 0 0 {x3:.2f},{y3:.2f} Z')
        fill, alpha = (HOT_FILL, HOT_ALPHA) if hot else (SUB_FILL, SUB_ALPHA)
        return (f'<path d="{d}" fill="#000" opacity="0.25" transform="translate(2,3)"/>'
                f'<path d="{d}" fill="{fill}" fill-opacity="{alpha}" stroke="{edge}" stroke-width="2"/>')
    (x0, y0), (x1, y1), (x2, y2), (x3, y3) = outline(a, R_OPEN)
    area = (f'M{x0:.2f},{y0:.2f} A{R_OPEN},{R_OPEN} 0 0 1 {x1:.2f},{y1:.2f} L{x2:.2f},{y2:.2f} '
            f'A{R_IN},{R_IN} 0 0 0 {x3:.2f},{y3:.2f} Z')
    sides = f'M{x1:.2f},{y1:.2f} L{x2:.2f},{y2:.2f} A{R_IN},{R_IN} 0 0 0 {x3:.2f},{y3:.2f} L{x0:.2f},{y0:.2f}'
    fill, alpha = (HOT_FILL, HOT_ALPHA) if hot else (MAIN_FILL, MAIN_ALPHA)
    k = R_OUT / R_OPEN
    grad = (f'<defs><radialGradient id="f" cx="0" cy="0" r="{R_OPEN}" gradientUnits="userSpaceOnUse">'
            f'<stop offset="0" stop-color="{fill}" stop-opacity="{alpha}"/>'
            f'<stop offset="{k:.3f}" stop-color="{fill}" stop-opacity="{alpha}"/>'
            f'<stop offset="1" stop-color="{fill}" stop-opacity="0"/></radialGradient>'
            f'<radialGradient id="e" cx="0" cy="0" r="{R_OPEN}" gradientUnits="userSpaceOnUse">'
            f'<stop offset="0" stop-color="{edge}"/><stop offset="{k:.3f}" stop-color="{edge}"/>'
            f'<stop offset="1" stop-color="{edge}" stop-opacity="0"/></radialGradient></defs>')
    return grad + f'<path d="{area}" fill="url(#f)"/><path d="{sides}" fill="none" stroke="url(#e)" stroke-width="2"/>'


def disc(c, r):
    return f'M{c - r:.2f},{c} A{r:.2f},{r:.2f} 0 1 1 {c + r:.2f},{c} A{r:.2f},{r:.2f} 0 1 1 {c - r:.2f},{c} Z'


def hub():
    """The hub, unchanged since 1.7.1-dev17: shadow, 26 px frame, 24 px fill."""
    c = HUB_BOX / 2
    outer, inner = disc(c, HUB), disc(c, HUB - 2)
    return (f'<path d="{outer}" {SHADOW} transform="translate(-1,3)"/>'
            f'<path d="{outer}" fill="{FRAME}"/>'
            f'<path d="{inner}" fill="{FILL}" fill-opacity="{FILL_ALPHA:.3f}"/>')


def ring_jobs():
    for a, name, _ in SLOTS:
        assert fits(a), ('the glyph does not fit its slot', name)
    jobs = []
    def put(name, body, size):
        jobs.append((name, svg(size, size, f'0 0 {size} {size}', body), size))
    c = SLOT_BOX / 2
    for a, name, main in SLOTS:
        for hot in (False, True):
            body = f'<g transform="translate({c:g},{c:g})">{sector(a, main, hot)}</g>'
            put(f'slot_{name}' + ('_hot' if hot else ''), body, SLOT_BOX)
    put('hub', hub(), HUB_BOX)
    return jobs


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for old in list(OUT.glob('*.svg')) + list(OUT.glob('*.png')):
        old.unlink()
    record = {'version': '1.7.2-dev7', 'sources': {}, 'sizes': {}, 'colours': {},
              'wheel': {'hub': HUB, 'gap': GAP, 'r_in': R_IN, 'r_out': R_OUT, 'r_open': R_OPEN,
                        'r_glyph': R_GLYPH, 'glyph': GLYPH, 'hot_glyph': HOT_GLYPH,
                        'slot_box': SLOT_BOX, 'hub_box': HUB_BOX},
              'files': {}}
    # The pixel art.
    grids = glyph_grids()
    pixel = {}
    for name in GLYPHS:
        record['colours'][name] = main_colour(grids[name])
        for size, k in SCALES.items():
            pixel[f'glyph{size}_{name}'] = (scaled(grids[name], k), size, size)
    pin = pin_grid()
    pixel['pin'] = (scaled(pin, 2), 34, 40)
    pixel['pin_mini'] = (scaled(pin, 1), 17, 20)
    for name, (rows, w, h) in pixel.items():
        assert len(rows) == h and all(len(r) == w for r in rows), name
        (OUT / f'{name}.png').write_bytes(png(w, h, rows))
        record['sizes'][name] = [w, h]
    # The ring.
    jobs = ring_jobs()
    names = [j[0] for j in jobs] + list(pixel)
    assert len(names) == len(set(names)), 'duplicate asset names'
    batch = [{'svg': s, 'out': str(OUT / f'{n}.png'), 'width': size, 'height': size}
             for n, s, size in jobs]
    with tempfile.TemporaryDirectory() as folder:
        listing = Path(folder) / 'jobs.json'
        listing.write_text(json.dumps(batch), encoding='utf-8')
        subprocess.run(['node', str(ROOT / 'tools' / 'rasterise_svg.cjs'), str(listing)], check=True)
    for n, _, size in jobs:
        record['sizes'][n] = [size, size]
    record['sizes'] = dict(sorted(record['sizes'].items()))
    for source in SOURCES:
        record['sources'][source] = hashlib.sha256((DESIGN / source).read_bytes()).hexdigest()
    for path in sorted(OUT.glob('*.png')):
        record['files'][f'ui/pings/{path.name}'] = hashlib.sha256(path.read_bytes()).hexdigest()
    RECORD.write_text(json.dumps(record, indent=2) + '\n', encoding='utf-8', newline='\n')
    ui = json.loads(UI_RECORD.read_text(encoding='utf-8'))
    ui['files'] = {k: v for k, v in ui['files'].items() if not k.startswith('ui/pings/')}
    ui['files'].update(record['files'])
    UI_RECORD.write_text(json.dumps(ui, indent=2) + '\n', encoding='utf-8', newline='\n')
    print(f'{len(record["files"])} ping assets written to {OUT.relative_to(ROOT)}')


if __name__ == '__main__':
    main()
