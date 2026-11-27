"""The game's pictures a HUD preview needs (1.7.8), read from the installed
game's bundle: every image a window's write record names (a source and its
sprite-sheet tag) and every champion portrait it asks for (the idle
animation's first frame).

    python tools/hud_preview_assets.py EXPORT_FOLDER OUTPUT_JSON

EXPORT_FOLDER holds the windows' records (`record.txt`, from `cargo test`
with LT_UI_EXPORT_DIR, see probe/src/ui_identity.rs). OUTPUT_JSON maps
"<source>|<tag>" and "champion:<name>" to PNG data URLs. Team logos from a
save are not in the bundle; the preview draws a placeholder for them.
Local only: the game's art is not redistributed (the output stays in
research/, which is not in git).
"""
from paths import GAME_DIR
from pathlib import Path
import argparse, base64, io, json, re, struct
from PIL import Image

parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
parser.add_argument('export', type=Path)
parser.add_argument('output', type=Path)
args = parser.parse_args()

wanted_images, champions = set(), set()
for record in args.export.glob('*/record.txt'):
    text = record.read_text(encoding='utf-8')
    for m in re.finditer(r'source: "([^"]+)"; rect_tag: "([^"]+)"', text):
        wanted_images.add((m.group(1), m.group(2)))
    for m in re.finditer(r'source: "(asset/base/[^"]+)"', text):
        wanted_images.add((m.group(1), ''))
    for m in re.finditer(r'^C \S+ (\S+) ', text, re.M):
        champions.add(m.group(1))
    # Templates spawned with game pictures.
    for ui in record.parent.glob('*.ui'):
        source = ui.read_text(encoding='utf-8')
        for m in re.finditer(r'source: "(asset/base/[^"]+)"; rect_tag: "([^"]+)"', source):
            wanted_images.add((m.group(1), m.group(2)))
        for m in re.finditer(r'source: "(asset/base/[^"]+)"', source):
            wanted_images.add((m.group(1), ''))

sources = {s for s, _ in wanted_images} | {'asset/base/aseprite_resources/champions/' + c for c in champions}
entries = {}
with (GAME_DIR / 'bundle.game_data').open('rb') as f:
    def integer():
        return struct.unpack('<I', f.read(4))[0]
    for _ in range(integer()):
        ext = f.read(integer()).decode()
        path = f.read(integer()).decode()
        n = integer()
        if path.split('#')[0] in sources and ext in ('png', 'svg', 'sprite_sheet', 'fanim'):
            entries[(ext, path)] = f.read(n)
        else:
            f.seek(n, 1)

def uri(im):
    b = io.BytesIO()
    im.save(b, format='PNG')
    return 'data:image/png;base64,' + base64.b64encode(b.getvalue()).decode()

out, missing = {}, []
for source, tag in sorted(wanted_images):
    key = source + '|' + tag
    if ('png', source) in entries and not tag:
        out[key] = uri(Image.open(io.BytesIO(entries[('png', source)])))
        continue
    if ('svg', source) in entries and not tag:
        # A one-colour vector icon (tinted by its node): the browser draws it.
        out[key] = 'data:image/svg+xml;base64,' + base64.b64encode(entries[('svg', source)]).decode()
        continue
    sheet, data = entries.get(('png', source + '#sheet')), entries.get(('sprite_sheet', source + '#data'))
    if not tag:
        continue  # A sheet named without its tag: the tag comes in a later write.
    if sheet is None or data is None:
        missing.append(key)
        continue
    im = Image.open(io.BytesIO(sheet))
    r = json.loads(data)['images'].get(tag)
    if r is None:
        missing.append(key)
        continue
    x, y, w, h = (r[k] * im.size[i % 2] for i, k in enumerate(['x', 'y', 'w', 'h']))
    out[key] = uri(im.crop(tuple(round(v) for v in (x, y, x + w, y + h))))
for name in sorted(champions):
    path = 'asset/base/aseprite_resources/champions/' + name
    sheet, anim = entries.get(('png', path + '#sheet')), entries.get(('fanim', path + '#anim'))
    if sheet is None or anim is None:
        missing.append('champion:' + name)
        continue
    frame = json.loads(anim)['anims']['idle']['frames'][0]['data']
    x, y, w, h = (round(frame[k]) for k in ['x', 'y', 'w', 'h'])
    out['champion:' + name] = uri(Image.open(io.BytesIO(sheet)).crop((x, y, x + w, y + h)))
args.output.write_text(json.dumps(out), encoding='utf-8')
print(f'{len(out)} pictures; not found: {missing}')
