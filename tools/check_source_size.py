"""Refuse a build with a source file or a function that is too long.

The mod is meant as a clean base other modders read and change. Two
limits keep it readable (the author, 2026-12-03, cleanup stage 1):

- a `.rs` file under probe/src: at most 1,000 lines, tests included
  (tests live in their own files next to the code: `name/tests.rs`, or
  `name/tests/<topic>.rs`);
- a function: at most 150 lines, from its `fn` line to its closing brace.

Files and functions that were over a limit when it was set keep their own
ceiling in FILE_CEILINGS / FUNCTION_CEILINGS, at their size then. A
ceiling may only go down: when the code is split, lower it or delete it.
Raising one needs the author's OK (AGENTS.md, "Keep files small").

Each game version's address table (`native_adapter/v<version>/layout.rs`)
is a list of numbers the version tools read as one file: no file limit.

    python tools/check_source_size.py

lists everything over its limit and exits 1 if there is anything.
tools/verify_build.py runs it.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / 'probe' / 'src'

LIMIT = 1000
FUNCTION_LIMIT = 150

# Version tables: no file limit (their functions still count).
TABLES = re.compile(r'native_adapter/v[0-9a-z]+/layout\.rs')

# Over LIMIT on 2026-12-03, after the tests moved out (cleanup stage 1).
# Paths are relative to probe/src. They may only shrink.
FILE_CEILINGS = {
    'abilities.rs': 1532,
    'client.rs': 1455,
    'hud_draw.rs': 1342,
    'movement.rs': 1632,
    'native_timing.rs': 1489,
    'pings/wheel.rs': 1732,
    'player_hud.rs': 2404,
    'settings.rs': 1155,
    'settings_ui.rs': 2532,
    'shop.rs': 1215,
    'shop_ui.rs': 2649,
    'simulation.rs': 1020,
    'skill_preview.rs': 2398,
    'ui_identity.rs': 1425,
}

# Functions over FUNCTION_LIMIT on 2026-12-03, as 'file::name': lines.
# They may only shrink. Filled in from `python tools/check_source_size.py --list`.
FUNCTION_CEILINGS = {
    'abilities.rs::update': 218,
    'abilities.rs::take_input': 327,
    'camera.rs::step': 163,
    'client.rs::post_update_inner': 216,
    'client.rs::post_render_inner': 189,
    'client.rs::apply_windows': 272,
    'movement/tests/attack.rs::live_orders_target_clicked_unit_and_attack_move_through_scoreboard': 180,
    'movement.rs::update_mouse_with_cast': 288,
    'native_adapter/windows/mod.rs::install': 599,
    'native_adapter/windows/outline.rs::outline_hook': 154,
    'native_adapter/windows/preview/tests.rs::inventory_identified_types_decode_from_logged_payloads': 151,
    'native_adapter/windows/preview.rs::payload': 366,
    'native_adapter/windows/stats.rs::adjust': 191,
    'native_adapter/windows/tests/install.rs::windows_hash_rel32_and_forwarding_abi': 179,
    'native_adapter/windows/view.rs::view_hook_body': 257,
    'pings/wheel.rs::input': 159,
    'pings/wheel.rs::fire': 261,
    'pings/wheel.rs::render': 188,
    'player_hud.rs::purchase': 211,
    'player_hud.rs::tooltip': 397,
    'player_hud.rs::apply_with': 251,
    'player_hud.rs::skill_slot': 166,
    'result_audit.rs::update': 158,
    'session_row.rs::build': 212,
    'session_ui.rs::deck': 291,
    'settings_ui/acquisition_panel.rs::render': 281,
    'settings_ui/emote_panel/library.rs::render': 173,
    'settings_ui/emote_panel.rs::template': 178,
    'settings_ui/emote_panel.rs::render': 225,
    'settings_ui.rs::row_template': 172,
    'settings_ui.rs::template': 317,
    'settings_ui.rs::render_frame': 206,
    'settings_ui.rs::render_content': 176,
    'settings_ui.rs::render_row': 381,
    'settings_ui.rs::render_popup': 160,
    'shop_ui/band.rs::template': 280,
    'shop_ui/band.rs::render_bottom': 340,
    'shop_ui/my_builds.rs::render_builds': 234,
    'shop_ui/template.rs::template': 664,
    'shop_ui.rs::apply': 412,
    'shop_ui.rs::render_rail': 178,
    'shop_ui.rs::render_detail': 463,
    'simulation.rs::decide': 356,
    'skill_preview.rs::collect': 223,
    'skill_preview.rs::lane': 224,
    'skill_preview.rs::drawing': 205,
    'team_info.rs::apply': 151,
    'team_status.rs::panel': 188,
    'ui_identity.rs::hud_frames': 191,
}


def line_count(path):
    return len(path.read_text(encoding='utf-8').splitlines())


def structure(text):
    """(offset, char) for every bracket and ';' outside comments, strings
    and character literals."""
    i, n = 0, len(text)
    raw = re.compile(r'b?r(#*)"')
    char = re.compile(r"'(\\(x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)|[^\\'])'")
    while i < n:
        c = text[i]
        if text.startswith('//', i):
            j = text.find('\n', i)
            i = n if j < 0 else j
        elif text.startswith('/*', i):
            depth, i = 1, i + 2
            while depth and i < n:
                if text.startswith('/*', i):
                    depth, i = depth + 1, i + 2
                elif text.startswith('*/', i):
                    depth, i = depth - 1, i + 2
                else:
                    i += 1
        elif (m := raw.match(text, i)) and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == '_')):
            close = '"' + m.group(1)
            i = text.find(close, m.end()) + len(close)
        elif c == '"':
            i += 1
            while text[i] != '"':
                i += 2 if text[i] == '\\' else 1
            i += 1
        elif c == "'":
            m = char.match(text, i)
            i = m.end() if m else i + 1
        else:
            if c in '{}()[];':
                yield i, c
            i += 1


def functions(text):
    """(name, first line, lines) for every function with a body."""
    marks = list(structure(text))
    found = []
    for m in re.finditer(r'\bfn\s+(\w+)', text):
        # Skip matches inside comments or strings: the `fn` must not sit
        # between a structural mark pair that structure() skipped over.
        line_start = text.rfind('\n', 0, m.start()) + 1
        prefix = text[line_start:m.start()]
        if '//' in prefix or prefix.count('"') % 2:
            continue
        depth, body = 0, None
        for off, c in marks:
            if off < m.end():
                continue
            if c in '([':
                depth += 1
            elif c in ')]':
                depth -= 1
            elif depth == 0 and c == ';':
                break
            elif depth == 0 and c == '{':
                body = off
                break
        if body is None:
            continue
        level = 0
        for off, c in marks:
            if off < body:
                continue
            if c == '{':
                level += 1
            elif c == '}':
                level -= 1
                if level == 0:
                    first = text.count('\n', 0, m.start()) + 1
                    last = text.count('\n', 0, off) + 1
                    found.append((m.group(1), first, last - first + 1))
                    break
    return found


def oversized(source=SOURCE, limit=LIMIT, ceilings=FILE_CEILINGS):
    """(path relative to `source`, lines, ceiling) for every .rs file over its ceiling."""
    found = []
    for path in sorted(source.rglob('*.rs')):
        relative = path.relative_to(source).as_posix()
        if TABLES.fullmatch(relative):
            continue
        ceiling = ceilings.get(relative, limit)
        lines = line_count(path)
        if lines > ceiling:
            found.append((relative, lines, ceiling))
    return found


def long_functions(source=SOURCE, limit=FUNCTION_LIMIT, ceilings=FUNCTION_CEILINGS, every=False):
    """('file::name', first line, lines, ceiling) for every function over its
    ceiling (with every=True: over the plain limit, ceiling or not)."""
    found = []
    for path in sorted(source.rglob('*.rs')):
        relative = path.relative_to(source).as_posix()
        for name, first, lines in functions(path.read_text(encoding='utf-8')):
            key = f'{relative}::{name}'
            ceiling = limit if every else ceilings.get(key, limit)
            if lines > ceiling:
                found.append((key, first, lines, ceiling))
    return found


def main():
    if '--list' in sys.argv:
        for key, first, lines, _ in long_functions(every=True):
            print(f"    '{key}': {lines},")
        return 0
    over = oversized()
    for relative, lines, ceiling in over:
        print(f'{relative}: {lines} lines, limit {ceiling}')
    long = long_functions()
    for key, first, lines, ceiling in long:
        print(f'{key} (line {first}): {lines} lines, limit {ceiling}')
    if over or long:
        print('Source size check failed: move new code into its own module, or the part of a long '
              'function you touch into a named helper (docs/modding.md, "Keep files small").')
        return 1
    print(f'Source size check passed: files at most {LIMIT} lines ({len(FILE_CEILINGS)} with their own '
          f'ceiling), functions at most {FUNCTION_LIMIT} lines ({len(FUNCTION_CEILINGS)} with their own).')
    return 0


if __name__ == '__main__':
    sys.exit(main())
