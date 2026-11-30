"""The Workshop page's GIFs and stills (1.7.9), drawn by the mod's own code.

    python tools/workshop_media.py --version 1.7.9 [--no-preview]

1. Runs the HUD preview (`node tools/hud_preview.cjs`), which runs the
   window tests with their export switched on, including the export-only
   scenes such as `button_row_workshop_scene` (probe/src/ui_identity.rs),
   and reads the game's pictures. `--no-preview` reuses the last run.
2. Renders the frames each piece needs (`tools/render_frames.cjs`) into
   research/workshop-frames/.
3. Writes local/release/workshop-<version>-media/ (neither is in git):
   1-main-panel.gif, 2-start-panel.gif, 3-my-stats.png, 3-target-stats.png,
   3-stats-side-by-side.png, 4-button-row.gif, 5-spectating-deck.gif,
   6-purchase-progress.gif (1.7.11).

The background is transparent. A GIF pixel is either see-through or solid,
so half-transparent pixels (shadows, text edges) are blended onto Steam's
dark page colour, where the GIFs are shown. Each piece is cropped to what
any of its frames shows, 2 px around. GIF frames are two test frames (1/60 s
each), so the motion runs at real speed. The scenes' frame numbers below
follow the tests' scripts; a script change may need them moved.
"""
import argparse
import os
import subprocess
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
PREVIEW = ROOT / 'research/hud-preview'
FRAMES = ROOT / 'research/workshop-frames'
STEAM = (27, 40, 56)   # Steam's dark page background (#1b2838)


def frame_count(window):
    draws = (PREVIEW / 'export' / window / f'draw_{window}.txt').read_text(encoding='utf-8')
    return sum(1 for line in draws.splitlines() if line.startswith('## '))


def render(window, last):
    subprocess.run(['node', str(ROOT / 'tools/render_frames.cjs'), window, '0', str(last), '1', str(FRAMES)],
                   check=True, cwd=ROOT)


def frame(window, i, box):
    return Image.open(FRAMES / f'{window}-{i:04d}.png').convert('RGBA').crop(box)


def matte(im):
    """RGBA -> (RGB on Steam's colour, mask of the fully see-through pixels)."""
    bg = Image.new('RGBA', im.size, STEAM + (255,))
    bg.alpha_composite(im)
    clear = im.getchannel('A').point(lambda a: 255 if a == 0 else 0)
    return bg.convert('RGB'), clear


def gif(out, name, frames):
    """frames: [(RGBA image, ms)]"""
    pals = []
    for im, _ in frames:
        rgb, clear = matte(im)
        p = rgb.quantize(colors=255, method=Image.Quantize.MEDIANCUT)
        p.paste(255, mask=clear)
        p.putpalette(p.getpalette()[:765] + [0, 0, 0])
        pals.append(p)
    pals[0].save(out / name, save_all=True, append_images=pals[1:],
                 duration=[ms for _, ms in frames], loop=0, transparency=255, disposal=2)
    print(f'{name}: {len(frames)} frames, {(out / name).stat().st_size // 1024} KB')


def tight(images):
    """The box every image's content fits in, 2 px around."""
    box = None
    for im in images:
        b = im.getchannel('A').getbbox()
        if b:
            box = b if box is None else (min(box[0], b[0]), min(box[1], b[1]),
                                         max(box[2], b[2]), max(box[3], b[3]))
    w, h = images[0].size
    return (max(box[0] - 2, 0), max(box[1] - 2, 0), min(box[2] + 2, w), min(box[3] + 2, h))


def seq(window, box, spec):
    """spec: [(first, last, step, ms)]; a hold is (i, i, 1, ms)."""
    out = [(frame(window, i, box), ms)
           for first, last, step, ms in spec for i in range(first, last + 1, step)]
    t = tight([im for im, _ in out])
    return [(im.crop(t), ms) for im, ms in out]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--version', required=True)
    ap.add_argument('--no-preview', action='store_true')
    args = ap.parse_args()
    if not args.no_preview:
        subprocess.run(['node', str(ROOT / 'tools/hud_preview.cjs')], check=True, cwd=ROOT)
    counts = {w: frame_count(w) for w in ['hud', 'session', 'stats', 'row_workshop', 'column']}
    for window, n in counts.items():
        render(window, n - 1)
    out = ROOT / 'local/release' / f'workshop-{args.version}-media'
    os.makedirs(out, exist_ok=True)

    # 1. The main bottom panel as the HUD scene plays. Frames 146-184 (a
    # skill tooltip reaching far above the panel) are left out, so the GIF
    # is only the panel.
    hud = (712, 752, 1260, 1080)
    gif(out, '1-main-panel.gif', seq('hud', hud, [(8, 144, 2, 33), (186, 390, 2, 33), (390, 390, 1, 1200)]))
    # 2. The start panel (character select): idle, a face, Start, Watch (its
    # eye blinks), with holds.
    sel = (440, 960, 1124, 1080)
    gif(out, '2-start-panel.gif', seq('session', sel, [
        (10, 10, 1, 1400), (13, 15, 1, 33), (15, 15, 1, 1200),
        (16, 18, 1, 33), (18, 18, 1, 1200), (19, 22, 1, 60), (22, 22, 1, 1200)]))
    # 4. The button row: the scripted scene (every key clicked).
    n = counts['row_workshop']
    gif(out, '4-button-row.gif', seq('row_workshop', (0, 820, 600, 1080),
                                     [(14, n - 2, 2, 33), (n - 1, n - 1, 1, 1000)]))
    # 5. The spectating deck in the game's row while the AI plays.
    gif(out, '5-spectating-deck.gif', seq('session', (424, 1016, 584, 1080),
                                          [(138, 157, 1, 33), (147, 157, 1, 33), (157, 157, 1, 1500)]))
    # 6. The purchase column (`preview_column`): saving, then the gold covers
    # two steps and the side panel unfolds, then dead with the turret up. The
    # shop button's tooltip (above the island's top, y 937) is left out.
    col = (712, 880, 1320, 1080)
    frames = []
    for first, last, hold, top in [(0, 14, 1400, 0), (15, 29, 2400, 930 - col[1]), (90, 104, 2400, 0)]:
        for i in range(first, last + 1):
            im = frame('column', i, col)
            im.paste((0, 0, 0, 0), (0, 0, im.width, top))
            frames.append((im, hold if i == last else 30))
    t = tight([im for im, _ in frames])
    gif(out, '6-purchase-progress.gif', [(im.crop(t), ms) for im, ms in frames])
    # 3. The stats panels: stills (PNG keeps true transparency), and both
    # side by side, bottoms aligned.
    im = Image.open(FRAMES / 'stats-0020.png').convert('RGBA')
    parts = {}
    for name, region in [('3-target-stats.png', (0, 0, 420, 320)), ('3-my-stats.png', (480, 950, 740, 1080))]:
        part = im.crop(region)
        part = part.crop(tight([part]))
        part.save(out / name)
        parts[name] = part
    mine, target = parts['3-my-stats.png'], parts['3-target-stats.png']
    both = Image.new('RGBA', (mine.width + 12 + target.width, max(mine.height, target.height)), (0, 0, 0, 0))
    both.paste(mine, (0, both.height - mine.height), mine)
    both.paste(target, (mine.width + 12, both.height - target.height), target)
    both.save(out / '3-stats-side-by-side.png')
    print(f'written to {out}')


if __name__ == '__main__':
    main()
