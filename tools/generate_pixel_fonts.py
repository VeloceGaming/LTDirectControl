"""The HUD's pixel digits as fonts (1.7.11-dev9, design
design/hud/font-numbers/LOCKED.md, local): seven sets, each a TrueType font
whose digits are squares on a 2 px grid when drawn at the set's own size
(S and the level badges 12, M 14, B 16, L 22 px, the thin M and B the same
heights: the em is the digits' height), and a font set
that falls back to the mod's numeric font (Manrope) for every other
character, so "20ms" shows pixel digits and Manrope letters.

    python tools/generate_pixel_fonts.py

Writes probe/font/lt_pixel_<set>.ttf, probe/font/pixel_<set>.font_set,
probe/src/pixel_font/advances.rs (each character's advance in dots, for
layout) and tools/records/pixel-fonts.json (their SHA-256). Needs fontTools
(the vendored research/fonttools-runtime, or an installed one).
"""
import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'research/fonttools-runtime'))
from fontTools.fontBuilder import FontBuilder  # noqa: E402
from fontTools.pens.ttGlyphPen import TTGlyphPen  # noqa: E402

FONT = ROOT / 'probe/font'
# Font units per dot: the em is the digits' height in dots x DOT.
DOT = 200

# S: 4 x 6 dots (12 px), 1-dot strokes: small secondary numbers.
S = {
    '0': ['.##.', '#..#', '#..#', '#..#', '#..#', '.##.'],
    '1': ['.#..', '##..', '.#..', '.#..', '.#..', '###.'],
    '2': ['.##.', '#..#', '..#.', '.#..', '#...', '####'],
    '3': ['###.', '...#', '.##.', '...#', '...#', '###.'],
    '4': ['..#.', '.##.', '#.#.', '####', '..#.', '..#.'],
    '5': ['####', '#...', '###.', '...#', '...#', '###.'],
    '6': ['.##.', '#...', '###.', '#..#', '#..#', '.##.'],
    '7': ['####', '...#', '..#.', '..#.', '.#..', '.#..'],
    '8': ['.##.', '#..#', '.##.', '#..#', '#..#', '.##.'],
    '9': ['.##.', '#..#', '#..#', '.###', '...#', '.##.'],
    '/': ['...#', '..#.', '..#.', '.#..', '.#..', '#...'],
    '.': ['.', '.', '.', '.', '.', '#'],
    ':': ['.', '#', '.', '.', '#', '.'],
    '+': ['...', '.#.', '###', '.#.', '...', '...'],
    '-': ['...', '...', '###', '...', '...', '...'],
    '%': ['#..#', '...#', '..#.', '.#..', '#...', '#..#'],
}
# M: 5 x 7 dots (14 px), 2-dot strokes.
M = {
    '0': ['.###.', '##.##', '##.##', '##.##', '##.##', '##.##', '.###.'],
    '1': ['.##', '###', '.##', '.##', '.##', '.##', '.##'],
    '2': ['.###.', '##.##', '...##', '..##.', '.##..', '##...', '#####'],
    '3': ['####.', '...##', '...##', '.###.', '...##', '...##', '####.'],
    '4': ['...##', '..###', '.#.##', '##.##', '#####', '...##', '...##'],
    '5': ['#####', '##...', '####.', '...##', '...##', '##.##', '.###.'],
    '6': ['.###.', '##...', '####.', '##.##', '##.##', '##.##', '.###.'],
    '7': ['#####', '...##', '..##.', '..##.', '.##..', '.##..', '.##..'],
    '8': ['.###.', '##.##', '##.##', '.###.', '##.##', '##.##', '.###.'],
    '9': ['.###.', '##.##', '##.##', '.####', '...##', '...##', '.###.'],
    '/': ['...##', '..##.', '..##.', '.##..', '.##..', '##...', '##...'],
    '.': ['..', '..', '..', '..', '..', '##', '##'],
    ':': ['..', '##', '##', '..', '##', '##', '..'],
    '+': ['......', '..##..', '######', '######', '..##..', '......', '......'],
    '-': ['....', '....', '....', '####', '####', '....', '....'],
    '%': ['##..##', '##.##.', '...##.', '..##..', '.##...', '.##.##', '##..##'],
    '?': ['.###.', '##.##', '...##', '..##.', '.##..', '.....', '.##..'],
}
# B: 5 x 8 dots (16 px), 2-dot strokes.
B = {
    '0': ['.###.', '##.##', '##.##', '##.##', '##.##', '##.##', '##.##', '.###.'],
    '1': ['.##', '###', '.##', '.##', '.##', '.##', '.##', '.##'],
    '2': ['.###.', '##.##', '...##', '..##.', '.##..', '##...', '##...', '#####'],
    '3': ['####.', '...##', '...##', '.###.', '...##', '...##', '##.##', '.###.'],
    '4': ['...##', '..###', '.####', '##.##', '##.##', '#####', '...##', '...##'],
    '5': ['#####', '##...', '##...', '####.', '...##', '...##', '##.##', '.###.'],
    '6': ['.###.', '##...', '##...', '####.', '##.##', '##.##', '##.##', '.###.'],
    '7': ['#####', '...##', '...##', '..##.', '..##.', '.##..', '.##..', '.##..'],
    '8': ['.###.', '##.##', '##.##', '.###.', '##.##', '##.##', '##.##', '.###.'],
    '9': ['.###.', '##.##', '##.##', '##.##', '.####', '...##', '...##', '.###.'],
    '/': ['...##', '...##', '..##.', '..##.', '.##..', '.##..', '##...', '##...'],
    '.': ['..', '..', '..', '..', '..', '..', '##', '##'],
    ':': ['..', '..', '##', '##', '..', '##', '##', '..'],
    '+': ['......', '..##..', '..##..', '######', '######', '..##..', '..##..', '......'],
    '-': ['....', '....', '....', '####', '####', '....', '....', '....'],
    '%': ['##...#', '##..##', '...##.', '..##..', '..##..', '.##...', '##..##', '#...##'],
    '?': ['.###.', '##.##', '...##', '..##.', '.##..', '.##..', '.....', '.##..'],
}
# L: 7 x 11 dots (22 px), 2-dot strokes.
L = {
    '0': ['.#####.', '##...##', '##...##', '##...##', '##...##', '##...##', '##...##', '##...##',
          '##...##', '##...##', '.#####.'],
    '1': ['..##', '.###', '####', '..##', '..##', '..##', '..##', '..##', '..##', '..##', '..##'],
    '2': ['.#####.', '##...##', '.....##', '.....##', '....##.', '...##..', '..##...', '.##....',
          '##.....', '##.....', '#######'],
    '3': ['######.', '.....##', '.....##', '.....##', '..####.', '.....##', '.....##', '.....##',
          '.....##', '##...##', '.#####.'],
    '4': ['....##.', '...###.', '..####.', '.##.##.', '##..##.', '##..##.', '#######', '....##.',
          '....##.', '....##.', '....##.'],
    '5': ['#######', '##.....', '##.....', '##.....', '######.', '.....##', '.....##', '.....##',
          '.....##', '##...##', '.#####.'],
    '6': ['.#####.', '##.....', '##.....', '##.....', '######.', '##...##', '##...##', '##...##',
          '##...##', '##...##', '.#####.'],
    '7': ['#######', '.....##', '.....##', '....##.', '....##.', '...##..', '...##..', '..##...',
          '..##...', '..##...', '..##...'],
    '8': ['.#####.', '##...##', '##...##', '##...##', '.#####.', '##...##', '##...##', '##...##',
          '##...##', '##...##', '.#####.'],
    '9': ['.#####.', '##...##', '##...##', '##...##', '##...##', '.######', '.....##', '.....##',
          '.....##', '.....##', '.#####.'],
    '.': ['..'] * 9 + ['##', '##'],
    '-': ['....'] * 5 + ['####', '####'] + ['....'] * 4,
}
# The thin sets (1.7.11-dev10): the M and B heights with 1-dot strokes, for
# numbers you look up (stats, Tab, the clock) rather than read at a glance.
THIN_M = {
    '0': ['.##.', '#..#', '#..#', '#..#', '#..#', '#..#', '.##.'],
    '1': ['.#', '##', '.#', '.#', '.#', '.#', '.#'],
    '2': ['.##.', '#..#', '...#', '..#.', '.#..', '#...', '####'],
    '3': ['###.', '...#', '...#', '.##.', '...#', '...#', '###.'],
    '4': ['..##', '.#.#', '#..#', '#..#', '####', '...#', '...#'],
    '5': ['####', '#...', '###.', '...#', '...#', '...#', '###.'],
    '6': ['.##.', '#...', '#...', '###.', '#..#', '#..#', '.##.'],
    '7': ['####', '...#', '...#', '..#.', '..#.', '.#..', '.#..'],
    '8': ['.##.', '#..#', '#..#', '.##.', '#..#', '#..#', '.##.'],
    '9': ['.##.', '#..#', '#..#', '.###', '...#', '...#', '.##.'],
    '/': ['...#', '...#', '..#.', '..#.', '.#..', '.#..', '#...'],
    '.': ['.', '.', '.', '.', '.', '.', '#'],
    ':': ['.', '.', '#', '.', '#', '.', '.'],
    '+': ['...', '...', '.#.', '###', '.#.', '...', '...'],
    '-': ['...', '...', '...', '###', '...', '...', '...'],
    '%': ['#..#', '#..#', '..#.', '..#.', '.#..', '#..#', '#..#'],
    '?': ['.##.', '#..#', '...#', '..#.', '.#..', '....', '.#..'],
}
THIN_B = {
    '0': ['.###.', '#...#', '#...#', '#...#', '#...#', '#...#', '#...#', '.###.'],
    '1': ['.#', '##', '.#', '.#', '.#', '.#', '.#', '.#'],
    '2': ['.###.', '#...#', '....#', '...#.', '..#..', '.#...', '#....', '#####'],
    '3': ['####.', '....#', '....#', '.###.', '....#', '....#', '....#', '####.'],
    '4': ['...#.', '..##.', '.#.#.', '#..#.', '#..#.', '#####', '...#.', '...#.'],
    '5': ['#####', '#....', '#....', '####.', '....#', '....#', '....#', '####.'],
    '6': ['.###.', '#....', '#....', '####.', '#...#', '#...#', '#...#', '.###.'],
    '7': ['#####', '....#', '....#', '...#.', '...#.', '..#..', '..#..', '..#..'],
    '8': ['.###.', '#...#', '#...#', '.###.', '#...#', '#...#', '#...#', '.###.'],
    '9': ['.###.', '#...#', '#...#', '#...#', '.####', '....#', '....#', '.###.'],
    '/': ['...#', '...#', '..#.', '..#.', '.#..', '.#..', '#...', '#...'],
    '.': ['.', '.', '.', '.', '.', '.', '.', '#'],
}
# Level badges: S with a 2-dot-wide 1, so a two-digit level fits its square.
BADGE = {**S, '1': ['.#', '##', '.#', '.#', '.#', '.#']}
SETS = {'s': S, 'm': M, 'b': B, 'l': L, 'm_thin': THIN_M, 'b_thin': THIN_B, 'badge': BADGE}
# Each set's name in `pixel_font::Set`.
RUST = {'s': 'S', 'm': 'M', 'b': 'B', 'l': 'L', 'm_thin': 'ThinM', 'b_thin': 'ThinB',
        'badge': 'Badge'}
NAMES = {'0': 'zero', '1': 'one', '2': 'two', '3': 'three', '4': 'four', '5': 'five',
         '6': 'six', '7': 'seven', '8': 'eight', '9': 'nine', '/': 'slash', '.': 'period',
         ':': 'colon', '+': 'plus', '-': 'hyphen', '%': 'percent', '?': 'question'}
# A space is three dots; one dot follows every glyph.
SPACE = 3


def build(key, glyphs):
    rows = len(glyphs['0'])
    upm = rows * DOT
    order = ['.notdef', 'space'] + [NAMES[c] for c in glyphs]
    fb = FontBuilder(upm, isTTF=True)
    fb.setupGlyphOrder(order)
    cmap = {ord(' '): 'space'}
    cmap.update({ord(c): NAMES[c] for c in glyphs})
    fb.setupCharacterMap(cmap)
    outlines, metrics, advances = {}, {}, {}
    for name in ('.notdef', 'space'):
        outlines[name] = TTGlyphPen(None).glyph()
        metrics[name] = (SPACE * DOT, 0)
    advances[' '] = SPACE
    for ch, mask in glyphs.items():
        assert len(mask) == rows and len({len(r) for r in mask}) == 1, (key, ch)
        pen = TTGlyphPen(None)
        left = None
        for j, row in enumerate(mask):
            y1 = (rows - j) * DOT
            y0 = y1 - DOT
            i = 0
            while i < len(row):
                if row[i] != '#':
                    i += 1
                    continue
                start = i
                while i < len(row) and row[i] == '#':
                    i += 1
                x0, x1 = start * DOT, i * DOT
                left = x0 if left is None else min(left, x0)
                # Clockwise (TrueType's outer contours).
                pen.moveTo((x0, y0))
                pen.lineTo((x0, y1))
                pen.lineTo((x1, y1))
                pen.lineTo((x1, y0))
                pen.closePath()
        outlines[NAMES[ch]] = pen.glyph()
        width = len(mask[0]) + 1
        metrics[NAMES[ch]] = (width * DOT, left or 0)
        advances[ch] = width
    fb.setupGlyf(outlines)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=upm, descent=0)
    family = f'LT Pixel {RUST[key]}'
    fb.setupNameTable({'familyName': family, 'styleName': 'Regular',
                       'uniqueFontIdentifier': f'{family} 1.7.11', 'version': 'Version 1.0'})
    fb.setupOS2(sTypoAscender=upm, sTypoDescender=0, sTypoLineGap=0, usWinAscent=upm,
                usWinDescent=0, sxHeight=upm, sCapHeight=upm, fsType=0)
    fb.setupPost()
    path = FONT / f'lt_pixel_{key}.ttf'
    fb.save(str(path))
    return path, rows, advances


numeric = json.loads((FONT / 'numeric.font_set').read_text(encoding='utf-8'))
files, sizes, table = {}, {}, {}
for key, glyphs in SETS.items():
    path, rows, advances = build(key, glyphs)
    files[f'font/{path.name}'] = hashlib.sha256(path.read_bytes()).hexdigest()
    sizes[key] = rows * 2
    table[key] = advances
    # The pixel font first, then the numeric font's own chain.
    chain = {lang: [f'asset/lt_direct_control/font/lt_pixel_{key}'] + fonts
             for lang, fonts in numeric.items()}
    font_set = FONT / f'pixel_{key}.font_set'
    font_set.write_text(json.dumps(chain, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
    files[f'font/{font_set.name}'] = hashlib.sha256(font_set.read_bytes()).hexdigest()

rs = ['//! Generated by `tools/generate_pixel_fonts.py`: each pixel set\'s',
      '//! characters and their advance in dots (2 px each), for layout. Do not',
      '//! edit by hand.', 'use super::Set;', '',
      '/// A character\'s advance in dots in `set`; None for a character the set',
      '/// does not draw (the font falls back to the numeric font).',
      'pub fn advance(set: Set, c: char) -> Option<u8> {', '    match (set, c) {']
for key, advances in table.items():
    for ch, width in advances.items():
        rs.append(f'        (Set::{RUST[key]}, {ch!r}) => Some({width}),')
rs += ['        _ => None,', '    }', '}', '']
(ROOT / 'probe/src/pixel_font').mkdir(exist_ok=True)
(ROOT / 'probe/src/pixel_font/advances.rs').write_text('\n'.join(rs), encoding='utf-8', newline='\n')
(ROOT / 'tools/records/pixel-fonts.json').write_text(
    json.dumps({'sizes': sizes, 'files': files}, indent=2) + '\n', encoding='utf-8')
print(f'{len(SETS)} pixel fonts written: sizes {sizes}')
