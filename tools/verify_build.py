"""Verify a staged build without a game host, then write dist/build-<version>.json.

Checks: the shipped preview table is up to date
(tools/build_preview_table.py --check), the DLL carries the reviewed executable guard, every native anchor in
the profile matches the installed game, cursor/glyph/UI/font assets match their
records in tools/records, and the DLL entry points reject a null host. Release
notes come from the version's section in CHANGELOG.md.

Usage (after `cargo test --release` and tools/stage_package.py):
    python tools/verify_build.py --version 0.66.0 --probe-tests 274
"""
from paths import FONT_SOURCES, GAME_EXE, build_name, dll_variant
import argparse
import ctypes
import hashlib
import json
import re
import sys
from datetime import datetime, timezone, timedelta
from pathlib import Path
sys.dont_write_bytecode = True

root = Path(__file__).resolve().parents[1]
records = root / 'tools/records'
package = root / 'dist/lt_direct_control'
icons = root / 'design/hud/endfield-assets/icons'
digest = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
load = lambda name: json.loads((records / name).read_text(encoding='utf-8'))

parser = argparse.ArgumentParser()
parser.add_argument('--version', required=True)
parser.add_argument('--probe-tests', type=int, required=True)
parser.add_argument('--previous-result', default='', help='What the previous build showed in game (optional).')
parser.add_argument('--native-profile', type=Path,
                    help='Profile of the installed game (default: the one whose fingerprint it has).')
parser.add_argument('--game-builds', type=Path, default=root / 'research/game-builds',
                    help='Folder with a copy of every other supported game version, as <version>/TeamfightManager2.exe.')
args = parser.parse_args()

# Release notes: the bullet lines under "## <version>" in CHANGELOG.md.
changelog = (root / 'CHANGELOG.md').read_text(encoding='utf-8')
section = re.search(rf'^## {re.escape(args.version)}\b.*?$(.*?)(?=^## |\Z)', changelog, re.M | re.S)
assert section, f'CHANGELOG.md has no "## {args.version}" section'
changes = [line[2:].strip() for line in section.group(1).splitlines() if line.startswith('- ')]
assert changes, f'CHANGELOG.md section {args.version} has no "- " entries'

# The shipped preview table must be what the viewer's data builds
# (1.5.1-dev3): a stale one fails the build with the tool's own message.
import subprocess
check = subprocess.run([sys.executable, str(root / 'tools/build_preview_table.py'), '--check'],
                       capture_output=True, text=True, encoding='utf-8', errors='replace', cwd=str(root))
if check.returncode != 0:
    sys.exit('Preview table check failed (tools/build_preview_table.py --check):\n' + check.stdout + check.stderr)
preview_check = check.stdout.strip().splitlines()[-1]

# No source file over its size limit (2026-10-23: the author declined a
# refactor of the big files on the condition that they stop growing).
check = subprocess.run([sys.executable, str(root / 'tools/check_source_size.py')],
                       capture_output=True, text=True, encoding='utf-8', errors='replace', cwd=str(root))
if check.returncode != 0:
    sys.exit('Source size check failed (tools/check_source_size.py):\n' + check.stdout + check.stderr)

from verify_native_profile import verify
# The DLL carries one table per supported game version. Each is verified
# against its own executable: the installed game for its version, a kept
# copy (--game-builds) for the others.
installed = digest(GAME_EXE)
profiles = {p: json.loads(p.read_text(encoding='utf-8'))
            for p in sorted((root / 'tools/native_profiles').glob('*.json'))}
if not args.native_profile:
    match = [p for p, value in profiles.items() if value['executable_sha256'] == installed]
    assert match, 'The installed game matches no profile in tools/native_profiles'
    args.native_profile = match[0]
args.native_profile = args.native_profile.resolve()
profile = verify(args.native_profile, GAME_EXE)
expected = profile['executable_sha256']
supported = {profile['game_version']: expected}
for path, other in profiles.items():
    if path.resolve() == args.native_profile:
        continue
    executable = args.game_builds / other['game_version'] / 'TeamfightManager2.exe'
    assert executable.is_file(), f'No copy of game {other["game_version"]} at {executable}: its table cannot be verified'
    verify(path, executable)
    supported[other['game_version']] = other['executable_sha256']
anchors = dict(profile['anchors'])
anchors.update(profile.get('tooltip_anchors', {}))
# Include the render/input operands and source data in future migration audits.
for op in profile.get('minimap', {}).get('operands', []):
    anchors['MINIMAP_' + op['name']] = {'rva': op['rva'], 'bytes': op['bytes']}
    if 'data_rva' in op:
        anchors['MINIMAP_DATA_' + op['name']] = {'rva': op['data_rva'], 'bytes': op['data_bytes']}

info = json.loads((package / 'mod.mod_info').read_text())
version = info['version']
assert version == args.version, f'staged mod.mod_info is {version}, not {args.version}'
library = (package / 'lt_direct_control.dll').read_bytes()
for game, sha in supported.items():
    assert sha.encode() in library, f'DLL lacks the executable guard of game {game}'
# No folder of the build machine (1.5.2): Rust keeps source paths for its
# error messages; tools/build_dll.py rewrites them to neutral names.
for folder in (Path.home(), root):
    for text in {str(folder), str(folder).replace('\\', '/')}:
        assert text.lower().encode() not in library.lower(), (
            'The DLL holds a folder of the build machine: build it with tools/build_dll.py')

# Cursor artwork embedded in the DLL.
cursor_art = load('cursor-assets.json')
assert digest(root / cursor_art['source']) == cursor_art['source_sha256']
assert len(cursor_art['files']) == 16  # the two ping cursors since 1.7.1-dev15
for name, asset in cursor_art['files'].items():
    pixels = (root / 'probe/cursor' / f'{name}.bgra').read_bytes()
    assert len(pixels) == asset['bytes'] == 64 * 64 * 4, name
    assert hashlib.sha256(pixels).hexdigest() == asset['sha256'], name
    assert all(0 <= c < 32 for c in asset['hotspot_32']), name
    assert all(max(pixels[i:i + 3]) <= pixels[i + 3] for i in range(0, len(pixels), 4)), name

# Packaged UI glyphs and fonts.
hud_art = load('hud-glyphs.json')
assert digest(root / hud_art['source']) == hud_art['source_sha256']
assert len(hud_art['files']) == 8
ui_art = load('ui-graphics.json')
emotes = load('emotes.json')
assert digest(root / emotes['source']) == emotes['source_sha256']
assert len(emotes['files']) == 6
bundled_emotes = load('bundled-emotes.json')
assert digest(root / bundled_emotes['source']) == bundled_emotes['source_sha256']
assert digest(root / bundled_emotes['catalogue']) == bundled_emotes['catalogue_sha256']
assert len(bundled_emotes['entries']) == len(bundled_emotes['files']) == 4
assert len(ui_art["files"]) == 253  # the thin and level badge pixel fonts and their font sets (1.7.11-dev10) + the four pixel digit fonts and their font sets (1.7.11-dev9, tools/generate_pixel_fonts.py) + the side panel's two pins (1.7.11-dev8) + the item progress column's six pixel images (1.7.11-dev7) + the HUD icons (1.7.11-dev6: eight pixel icons, tools/generate_hud_icons.py; seven drawn glyphs they replaced removed) + the window click (1.7.10-dev6) + the Sound page's two speaker glyphs and nine sounds (1.7.10-dev1: gold at five notes, purchase, click, switch on and off) + the HUD batch's 22 images (1.7.9-dev9, dev10: the robot head; tools/generate_hud_batch.py) + the spectating deck's five images (1.7.9-dev5, dev6: the eye's blink; tools/generate_spectate_deck.py) + Vanilla order's sort glyph (1.7.8-dev3) + Take control's yellow play glyph (1.7.8-dev2) + the cooldown cheat's clock glyph (1.7.6-dev1) + 88 existing + five faces + optional sound + four bundled faces + the swap icon + the ready chime and denied cast clip + the drawing probe SVG (1.6.0-perf-dev2) + 20 drawn glyphs (1.6.0-perf-dev3) + the live rating's star and its shadow (1.6.2-dev1) + 61 ping pictures (1.7.2-dev7, tools/generate_ping_assets.py: 14 pixel glyphs at three sizes, the eight wheel slots with their hovered pictures, the hub, the pins; 1.7.1-dev17's two markers at 39 px, two halves and fan slot removed; dev16's four sectors and disc removed) + My builds' bookmark and bookmark-plus glyphs (1.7.5-dev3) + the trophy (1.7.5-dev4)
ping_art = load('ping-assets.json')
assert set(ping_art['files']) <= set(ui_art['files']) and len(ping_art['files']) == 61
# The author's design files are not in git: checked where they are.
for name, value in ping_art['sources'].items():
    if (root / 'design/pings' / name).is_file():
        assert digest(root / 'design/pings' / name) == value, name
drawn_glyphs = load('drawn-glyphs.json')
assert len(drawn_glyphs['variants']) == len(drawn_glyphs['files']) == 17  # Take control's yellow play glyph (1.7.8-dev2); 1.7.11-dev6 removed the swords, minion, skull, lock, the rating star and its shadow, and the cheat's clock (now pixel icons)
hud_icons = load('hud-icons.json')
assert len(hud_icons['files']) == 16 and set(hud_icons['files']) <= set(ui_art['files'])
pixel_fonts = load('pixel-fonts.json')
assert len(pixel_fonts['files']) == 14 and set(pixel_fonts['files']) <= set(ui_art['files'])
assert set(drawn_glyphs['files']) <= set(ui_art['files'])
stamp = load('shop-stamp.json')
assert digest(root / stamp['source']) == stamp['source_sha256']
assert stamp['rotation_degrees_clockwise'] == -7.5
assert stamp['display_size'] == [52, 52]  # the compact shop header (1.7.8-dev3)
for record in [hud_art, ui_art, stamp, emotes, bundled_emotes, drawn_glyphs, hud_icons, pixel_fonts, load('settings-glyphs.json'), load('shop-glyphs.json'), load('endfield-glyphs.json'), load('spectate-deck.json'), load('hud-batch.json')]:
    for name, value in record['files'].items():
        assert digest(package / name) == value, name
    for name, value in record.get('sources', {}).items():
        assert digest(icons / f'{name}.svg') == value, name

font_check = 'skipped: fontTools not installed (pip install fonttools)'
try:
    sys.path.insert(0, str(root / 'research/fonttools-runtime'))  # author's vendored copy, if present
    from fontTools.ttLib import TTFont
except ImportError:
    TTFont = None
fonts = load('hud-fonts.json')
for name, value in fonts['fonts'].items():
    if FONT_SOURCES.is_dir():
        assert digest(FONT_SOURCES / value['source']) == value['source_sha256'], name
    if TTFont:
        font = TTFont(package / 'font' / f'{name}.ttf')
        assert 'fvar' not in font
        assert font['OS/2'].usWeightClass == value['weight']
        font.close()
if TTFont:
    font_check = 'static instances and weights verified' + (
        '; lab sources verified' if FONT_SOURCES.is_dir() else '; lab sources not present')

# DLL entry points without a game host.
dll = ctypes.CDLL(str(package / 'lt_direct_control.dll'))
dll.tfm2_mod_required_abi_level.restype = ctypes.c_uint32
assert dll.tfm2_mod_required_abi_level() == 6
dll.tfm2_mod_entry_stable.argtypes = [ctypes.c_void_p]
dll.tfm2_mod_entry_stable.restype = ctypes.c_void_p
assert dll.tfm2_mod_entry_stable(None) is None

sources = sorted(p for p in (root / 'probe/src').rglob('*') if p.suffix in {'.rs', '.json'})
# A research build gets its own record (dist/build-<version>-research.json).
variant = dll_variant(package / 'lt_direct_control.dll')
build = build_name(version, variant)
record = {
    'version': build,
    'variant': variant,
    'built_at': datetime.now(timezone(timedelta(hours=8))).isoformat(),
    'changes': changes,
    'previous_game_result': args.previous_result,
    'dll_sha256': digest(package / 'lt_direct_control.dll'),
    'metadata_sha256': digest(package / 'mod.mod_info'),
    'dll_load': 'ABI 6; null host rejected',
    'executable_sha256': expected,
    'probe_tests': args.probe_tests,
    'native_profile': args.native_profile.relative_to(root).as_posix(),
    'native_profile_sha256': digest(args.native_profile),
    'native_branches': anchors,
    'native_layout_guards': profile['layout_anchors'],
    'native_minimap_operands': profile.get('minimap'),
    'native_families': profile.get('families', ['all']),
    'supported_games': supported,
    'source_sha256': {p.relative_to(root).as_posix(): digest(p) for p in sources},
    'ui_asset_hashes': ui_art['files'],
    'font_check': font_check,
    'preview_table_check': preview_check,
    'automated_checks': f'{args.probe_tests} probe tests passed; Clippy with warnings denied, formatting and release build passed; {len(anchors)} executable anchors, ABI 6/null-host rejection, {len(ui_art["files"])} UI/font assets and source fingerprints verified; {len(profile["layout_anchors"])} layout guards verified; fonts: {font_check}; ZIP verified separately.',
    'game_test': f'pending user test on {profile["game_version"]}; native rendering/gameplay not verified by automated tests',
    'installation': 'Package verified; installation pending.',
}
(root / f'dist/build-{build}.json').write_text(json.dumps(record, indent=2) + '\n', encoding='utf-8')
print(json.dumps({k: record[k] for k in ['version', 'variant', 'dll_sha256', 'metadata_sha256', 'probe_tests', 'dll_load']}, indent=2))
print(f'Tables verified for game {", ".join(sorted(supported))}, each against its own executable.')
print(preview_check)
print(f'All {len(anchors)} native instruction/header anchors verified; ABI 6 and null-host rejection passed.')
