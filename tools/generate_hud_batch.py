"""The HUD batch's pixel art (1.7.9-dev9): the button row's icons, the state
plates' pause sign and skull, the skill feedback chips' icons. One art pixel
= 2 x 2 screen pixels; one file per colour (`draw_sprite` draws a PNG at its
own size and cannot tint).

    python tools/generate_hud_batch.py

Writes probe/ui/row_*.png, plate_*.png, chip_*.png and
tools/records/hud-batch.json (their SHA-256). Designs (local, not in git):
design/hud/row-locked, plates-locked (some shapes from the Gemini "Neon"
proposals, redrawn here as bitmaps).
"""
import hashlib
import json
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / 'probe/ui'

IDLE = (216, 213, 208)      # an ink key's icon
PAPER = (238, 236, 236)
INK = (11, 10, 9)
PANEL = (28, 26, 24)
YELLOW = (253, 238, 0)
VIS_OFF = (140, 136, 131)
AMBER = (224, 168, 59)
ALLY = (91, 115, 255)
SHACKLE = (255, 106, 42)

# The button row (design/hud/row-locked/icons10.py).
PAUSE = ['111000111'] * 9
RESUME = ['1100000000', '1111000000', '1111110000', '1111111100', '1111111111',
          '1111111100', '1111110000', '1111000000', '1100000000']
CAMERA = ['00111100000', '11111111111', '11111111101', '11100011111', '11000001111',
          '11000001111', '11000001111', '11100011111', '11111111111']
SWAP = ['00000001000', '00000001100', '11111111110', '00000001100', '00000001000',
        '00010000000', '00110000000', '01111111111', '00110000000', '00010000000']
SLIDERS = ['00110000000', '11111111111', '00110000000', '00000000000', '00000001100',
           '11111111111', '00000001100', '00000000000', '00001100000', '11111111111',
           '00001100000']
# Return control to AI (1.7.9-dev10, the author's choice B): a robot head.
ROBOT = ['00000100000', '00000100000', '01111111110', '11000000011', '11011011011',
         '11011011011', '11000000011', '11001110011', '01111111110']
EYE = ['00001110000', '00111111100', '01110001110', '11110101111', '01110001110',
       '00111111100', '00001110000']
# The state plates.
PLATE_PAUSE = ['110011'] * 8
SKULL_OUTLINE = ['0000111110000', '0001111111000', '0011111111100', '0111111111110',
                 '0111111111110', '0111111111110', '0111111111110', '0111111111110',
                 '0011111111100', '0001111111000', '0001111111000', '0000111110000']
SKULL_FILL = ['0000000000000', '0000111110000', '0001111111000', '0011111111100',
              '0011111111100', '0011001001100', '0011001001100', '0011110111100',
              '0001111111000', '0000101010000', '0000111110000', '0000000000000']
# The feedback chips.
LOCK = ['001100', '010010', '111111', '110011', '110011', '111111']
ALLY_ICON = ['001100', '001100', '011110', '111111', '011110', '010010']
SHACKLE_ICON = ['011000', '100100', '101110', '011101', '001001', '000110']
HOURGLASS = ['1111111', '0100010', '0011100', '0001000', '0011100', '0111110', '1111111']


def draw(rows, colour):
    assert len({len(r) for r in rows}) == 1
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
    'row_pause_idle': draw(PAUSE, IDLE),
    'row_pause_paper': draw(PAUSE, PAPER),
    'row_resume_ink': draw(RESUME, INK),
    'row_camera_idle': draw(CAMERA, IDLE),
    'row_camera_paper': draw(CAMERA, PAPER),
    'row_camera_yellow': draw(CAMERA, YELLOW),
    'row_swap_idle': draw(SWAP, IDLE),
    'row_swap_paper': draw(SWAP, PAPER),
    'row_swap_ink': draw(SWAP, INK),
    'row_settings_idle': draw(SLIDERS, IDLE),
    'row_settings_paper': draw(SLIDERS, PAPER),
    'row_robot_paper': draw(ROBOT, PAPER),
    'row_eye_off': draw(EYE, VIS_OFF),
    'row_eye_paper': draw(EYE, PAPER),
    'row_eye_ink': draw(EYE, INK),
    'plate_pause': draw(PLATE_PAUSE, PANEL),
    'plate_skull_outline': draw(SKULL_OUTLINE, PANEL),
    'plate_skull_fill': draw(SKULL_FILL, PAPER),
    'chip_lock': draw(LOCK, PAPER),
    'chip_ally': draw(ALLY_ICON, ALLY),
    'chip_shackle': draw(SHACKLE_ICON, SHACKLE),
    'chip_hourglass': draw(HOURGLASS, AMBER),
}

files = {}
for name, im in ART.items():
    path = UI / f'{name}.png'
    im.save(path)
    files[f'ui/{name}.png'] = hashlib.sha256(path.read_bytes()).hexdigest()
(ROOT / 'tools/records/hud-batch.json').write_text(json.dumps({'files': files}, indent=2) + '\n', encoding='utf-8')
print(f'{len(files)} HUD batch images written')
