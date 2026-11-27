"""The spectating deck's pixel art (1.7.9-dev5): small images drawn from the
bitmaps below, one art pixel = 2 x 2 screen pixels, one file per colour
(`draw_sprite` draws a PNG at its own size and cannot tint).

    python tools/generate_spectate_deck.py

Writes probe/ui/deck_*.png and tools/records/spectate-deck.json (their
SHA-256). Design: design/hud/spectate-mock-6-combined*.png and
start-select-mock-8*.png (local).
"""
import hashlib
import json
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / 'probe/ui'

INK = (11, 10, 9)
PAPER = (238, 236, 236)
MUTE = (125, 122, 118)

# A gamepad (the take-control mark), 11 x 7 art pixels.
PAD = ['01111111110',
       '11111111111',
       '11011110011',
       '10001101101',
       '11011111011',
       '11111111111',
       '11100000111']
HOURGLASS = ['1111111',
             '0100010',
             '0011100',
             '0001000',
             '0011100',
             '0111110',
             '1111111']
EYE = ['00011111000',
       '01100000110',
       '11000100011',
       '10001110001',
       '11000100011',
       '01100000110',
       '00011111000']
# The eye's blink on hover (1.7.9-dev6): half shut, shut.
EYE_HALF = ['00000000000',
            '00000000000',
            '00111111100',
            '11001110011',
            '00111111100',
            '00000000000',
            '00000000000']
EYE_SHUT = ['00000000000',
            '00000000000',
            '00000000000',
            '11111111111',
            '00000000000',
            '00000000000',
            '00000000000']


def draw(rows, colour):
    w, h = len(rows[0]), len(rows)
    im = Image.new('RGBA', (w * 2, h * 2), (0, 0, 0, 0))
    for y, row in enumerate(rows):
        for x, bit in enumerate(row):
            if bit == '1':
                for dy in range(2):
                    for dx in range(2):
                        im.putpixel((x * 2 + dx, y * 2 + dy), colour + (255,))
    return im


ART = {
    'deck_pad_ink': draw(PAD, INK),
    'deck_hourglass': draw(HOURGLASS, PAPER),
    # On the blue Watch key (1.7.9-dev6).
    'deck_eye': draw(EYE, PAPER),
    'deck_eye_half': draw(EYE_HALF, PAPER),
    'deck_eye_shut': draw(EYE_SHUT, PAPER),
}

files = {}
for name, im in ART.items():
    path = UI / f'{name}.png'
    im.save(path)
    files[f'ui/{name}.png'] = hashlib.sha256(path.read_bytes()).hexdigest()
(ROOT / 'tools/records/spectate-deck.json').write_text(json.dumps({'files': files}, indent=2) + '\n', encoding='utf-8')
print(f'{len(files)} deck images written')
