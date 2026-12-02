"""Verify a reviewed native profile against the exact executable and Rust sources.

This verifies explicit locations; it never searches, updates, builds or installs.
"""
from paths import GAME_EXE
import argparse
import hashlib
import json
import re
import struct
from pathlib import Path
from patch_migration import Image
import capstone

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_EXE = GAME_EXE
_DISASSEMBLER = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
_REGISTER = re.compile(r'\b(?:r(?:[abcd]x|[sd]i|[sb]p|8|9|1[0-5])[dwb]?|e(?:[abcd]x|[sd]i|[sb]p)|[abcd][lh]|[sd]il|[sb]pl)\b')


def masked(data):
    """The instructions in data as text, every general register written as R:
    for the game's own register and stack-slot choices, which a game update
    may change while the field offsets and values the mod relies on stay."""
    return [_REGISTER.sub('R', f'{i.mnemonic} {i.op_str}'.strip()) for i in _DISASSEMBLER.disasm(data, 0)]


def text(data):
    """The instructions in data as text."""
    return [f'{i.mnemonic} {i.op_str}'.strip() for i in _DISASSEMBLER.disasm(data, 0)]


def in_order(lines, run):
    """run appears in lines as consecutive instructions."""
    return any(lines[k:k + len(run)] == run for k in range(len(lines) - len(run) + 1))


def frame_argument(prologue, n):
    """The stack displacement of argument n (from 1) after a prologue of
    pushes and one sub rsp: 8 per push, the sub, the return address, then
    the four home slots and the stack arguments."""
    pushes, frame = 0, None
    for i in _DISASSEMBLER.disasm(prologue, 0):
        if i.mnemonic == 'push':
            pushes += 1
        elif i.mnemonic == 'sub' and i.op_str.startswith('rsp, '):
            frame = int(i.op_str[5:], 0)
    assert frame is not None, prologue.hex()
    return frame + 8 * pushes + 8 * n


def tables_folder(profile, root=ROOT):
    """The folder holding one game version's tables: 0.7.0 -> native_adapter/v070."""
    return root / 'probe/src/native_adapter' / ('v' + profile['game_version'].replace('.', ''))


def adapter_source(profile, root=ROOT):
    """The hook code shared by every game version, then this version's tables, joined."""
    folder = root / 'probe/src/native_adapter'
    shared = [folder / 'mod.rs', *sorted((folder / 'windows').rglob('*.rs'))]
    tables = sorted(tables_folder(profile, root).glob('*.rs'))
    assert tables, f'No tables for game {profile["game_version"]}'
    return '\n'.join(p.read_text(encoding='utf-8') for p in shared + tables)


def declaration(source, name):
    match = re.search(rf'const {name}\s*:[^=]+?=\s*(.*?);', source, re.S)
    if not match:
        raise ValueError(f'Missing Rust constant {name}')
    return match[1]


def numbers(value):
    return [int(x, 0) for x in re.findall(r'\b(?:0x[0-9a-f]+|[0-9]+)\b', value)]


def byte_pairs(value):
    return {int(rva, 0): bytes(numbers(data)) for rva, data in
            re.findall(r'\(\s*(0x[0-9a-f]+)\s*,\s*&\[(.*?)\]\s*,?\s*\)', value, re.S)}


# The signal probe (research builds, 1.7.1-dev4): each field offset of the
# version's signals.rs, and the anchors whose instructions use it.
SIGNAL_FIELDS = {
    'SIGNAL_WORLD_TICK': ['SIGNAL_TICK_READ', 'SIGNAL_DELAY_READ'],
    'SIGNAL_PLAYER_SIDE': ['SIGNAL_IDENTITY_READ'],
    'SIGNAL_PLAYER_INDEX': ['SIGNAL_INDEX_READ'],
    'SIGNAL_STATE_DELAY': ['SIGNAL_DELAY_READ'],
    'SIGNAL_JOIN_STATS': ['SIGNAL_JOIN_FIRST'],
    # The scene call's answer (1.7.1-dev8).
    'SIGNAL_SCENE_KIND': ['SIGNAL_SCENE_KIND_READ', 'SIGNAL_IN_BATTLE_WRITE'],
    'SIGNAL_SCENE_ARG': ['SIGNAL_IN_BATTLE_WRITE'],
    'SIGNAL_SIM_UNITS': ['SIGNAL_SCENE_KIND_READ'],
    'SIGNAL_UNIT_POS': ['SIGNAL_UNIT_POS_READ'],
    'SIGNAL_UNIT_SPEED': ['SIGNAL_UNIT_HP_READ'],
    'SIGNAL_UNIT_MAX_HP': ['SIGNAL_UNIT_HP_READ'],
    'SIGNAL_UNIT_HP': ['SIGNAL_UNIT_HP_READ'],
    'SIGNAL_SCENE_BLOCK': ['SIGNAL_SCENE_WRITE'],
    'SIGNAL_SCENE_TICK': ['SIGNAL_SCENE_WRITE'],
    'SIGNAL_SCENE_POS': ['SIGNAL_SCENE_WRITE'],
    'SIGNAL_SCENE_DIST': ['SIGNAL_SCENE_WRITE'],
    'SIGNAL_SCENE_FLAG': ['SIGNAL_SCENE_WRITE'],
    # The per-player levers (1.7.1-dev10).
    'SIGNAL_BIG_PLAN': ['SIGNAL_SCENE_KIND_READ', 'SIGNAL_IN_BATTLE_WRITE', 'SIGNAL_HIDE_CASE'],
    'SIGNAL_BIG_PLAN_ARG': ['SIGNAL_IN_BATTLE_WRITE'],
    'SIGNAL_OBJECTIVE': ['SIGNAL_HIDE_OBJECTIVE'],
    'SIGNAL_TEAM_PLAN': ['SIGNAL_HIDE_OBJECTIVE'],
}
# The delivery probe's hooked calls (1.7.1-dev6): each call anchor, its
# site and bytes constants, and the original's opening bytes. The two
# receive-handler calls are arrays, checked in verify_signal_delivery.
SIGNAL_CALLS = {
    'SIGNAL_HEARD_PROLOGUE': ('SIGNAL_HEARD_ORIGINAL', 'SIGNAL_HEARD_PROLOGUE'),
    'SIGNAL_SCENE_CALL': ('SIGNAL_SCENE_SITE', 'SIGNAL_SCENE_BYTES'),
    'SIGNAL_SCENE_PROLOGUE': ('SIGNAL_SCENE_ORIGINAL', 'SIGNAL_SCENE_PROLOGUE'),
    # Called, not hooked (1.7.1-dev10).
    'SIGNAL_OBJECTIVE_PROLOGUE': ('SIGNAL_OBJECTIVE_SETTER', 'SIGNAL_OBJECTIVE_PROLOGUE'),
}
# The lever tests' offsets a version without anchors keeps as placeholders.
SIGNAL_LEVERS = ['SIGNAL_TRACE_ON', 'SIGNAL_VISION_POS', 'SIGNAL_VISION_SEEN',
                 'SIGNAL_VISION_CHECKED', 'SIGNAL_VISION_DISTANCE', 'SIGNAL_OBJECTIVE_REASON',
                 'SIGNAL_OBJECTIVE_REASON_TICK']
# The driven windows' fields (1.7.1-dev17): placeholders without anchors.
SIGNAL_DRIVE = ['SIGNAL_PLAN_HOLD_WAVE', 'SIGNAL_PLAN_WAITING', 'SIGNAL_PLAN_SPLIT_ROLE',
                'SIGNAL_PLAN_REGROUP_NOW', 'SIGNAL_PLAN_PUSH_BASIS', 'SIGNAL_BATTLE_RUNAWAY',
                'SIGNAL_BATTLE_RUNAWAY_TICK', 'SIGNAL_SUPPORT_SIM_WORDS']
# The pits' clock (1.7.1-dev18 and dev22): placeholders without anchors.
# Superseded 2026-11-05 (1.7.3-dev1): the take order's team play reads
# (`SIGNAL_SYNC_FOLLOWER`, the shared sync and records, the hunt plans, the
# plan replace helper, the walk rule) went with the planted pit orders.
SIGNAL_CLOCK = ['SIGNAL_RECEIVER_WORLD', 'SIGNAL_WORLD_OTHER_RALLY', 'SIGNAL_RALLY',
                'SIGNAL_ENV_OBJECT', 'SIGNAL_SPAWN_TICK', 'SIGNAL_SERPEN_ALIVE']
# The big plan's lane by tag (1.7.1-dev12): the formatter's case for the
# tag and the payload formatter it calls, whose lea of the line field the
# check finds.
PLAN_LANES = {
    3: ('SIGNAL_PLAN_CASE_PASSIVE_LINE', 'SIGNAL_LANE_PASSIVE_LINE'),
    4: ('SIGNAL_PLAN_CASE_SINGLE_LINE', 'SIGNAL_LANE_SINGLE_LINE'),
    10: ('SIGNAL_PLAN_CASE_LINE_GANKER', 'SIGNAL_LANE_LINE_GANKER'),
    13: ('SIGNAL_PLAN_CASE_ATTACK_NEXUS', 'SIGNAL_LANE_ATTACK_NEXUS'),
}
# Vectors {capacity, pointer, length}: the capacity where the code compares
# the length with it, the pointer and length where it appends.
SIGNAL_LISTS = {
    'SIGNAL_TEAM_QUEUE_A': ('SIGNAL_QUEUE_A_GROW', 'SIGNAL_QUEUE_A_APPEND'),
    'SIGNAL_TEAM_QUEUE_B': ('SIGNAL_QUEUE_B_GROW', 'SIGNAL_QUEUE_B_APPEND'),
    'SIGNAL_TEAM_LIST_C': ('SIGNAL_LIST_C_GROW', 'SIGNAL_LIST_C_APPEND'),
}


def verify_signal_fields(anchors, folder):
    """A version without SIGNAL_* anchors keeps placeholders only; one with
    them names exactly the offsets its anchored instructions use."""
    signals = (folder/'signals.rs').read_text(encoding='utf-8')
    if 'SIGNAL_STEP_CALL' not in anchors:
        placeholders = ['SIGNAL_SITE', 'SIGNAL_ORIGINAL', *SIGNAL_FIELDS, *SIGNAL_LISTS,
                        'SIGNAL_RECEIVER_MODE', 'SIGNAL_RECEIVER_STATE', 'SIGNAL_HEARD_SITES',
                        *(site for site, _ in SIGNAL_CALLS.values())]
        for name in [*placeholders, *SIGNAL_LEVERS, *SIGNAL_DRIVE, *SIGNAL_CLOCK,
                     'SIGNAL_PLAYER_ENTITY']:
            assert 'usize::MAX' in declaration(signals, name), name
        assert numbers(declaration(signals, 'SIGNAL_RALLY_STRIDE')) == [0]
        for name in ['SIGNAL_PLAN_BATTLE', 'SIGNAL_PLAN_PASSIVE_LINE', 'SIGNAL_SUPPORT_SLOT']:
            assert '::MAX' in declaration(signals, name), name
        assert numbers(declaration(signals, 'SIGNAL_SUPPORT_MODES')) == [0]
        assert set(numbers(declaration(signals, 'SIGNAL_OBJECTIVE_PROLOGUE'))) <= {0, 30}
        assert declaration(signals, 'SIGNAL_ENV_VTABLES').strip() == '&[]'
        assert declaration(signals, 'SIGNAL_PLAN_LANES').strip() == '&[]'
        assert numbers(declaration(signals, 'SIGNAL_MARK')) == [0]
        return
    def code(name):
        return bytes.fromhex(anchors[name]['bytes'])
    for name, users in SIGNAL_FIELDS.items():
        value = struct.pack('<I', numbers(declaration(signals, name))[0])
        for user in users:
            assert value in code(user), (name, user)
    for name, (grow, append) in SIGNAL_LISTS.items():
        capacity = numbers(declaration(signals, name))[0]
        assert struct.pack('<I', capacity) in code(grow), name
        assert struct.pack('<I', capacity + 16) in code(grow), name
        assert struct.pack('<I', capacity + 8) in code(append), name
        assert struct.pack('<I', capacity + 16) in code(append), name
    # Entry sizes the shared probe assumes: queue A and B index * 5 * 8
    # (lea rcx, [r15 + r15*4]), list C index * 3 * 8 (lea rcx, [rbx + rbx*2]).
    assert bytes.fromhex('4b8d0cbf') in code('SIGNAL_QUEUE_A_APPEND')
    assert bytes.fromhex('4b8d0cbf') in code('SIGNAL_QUEUE_B_APPEND')
    assert bytes.fromhex('488d0c5b') in code('SIGNAL_LIST_C_APPEND')
    # The hooked call passes team, context, player and simulation in
    # rcx, rdx, r8, r9 right before it (0.7.1: mov rcx, rbx; mov rdx,
    # [rbp+0x120]; mov r8, rdi; mov r9, r15). The game's own registers are
    # not compared: they change with each update (0.7.2: r12 for r15).
    args = text(code('SIGNAL_STEP_ARGUMENTS'))
    step = int(anchors['SIGNAL_STEP_ARGUMENTS']['rva'], 16) + len(code('SIGNAL_STEP_ARGUMENTS'))
    assert step == int(anchors['SIGNAL_STEP_CALL']['rva'], 16)
    assert re.fullmatch(r'mov rcx, \w+', args[-4]) and re.fullmatch(r'mov rdx, qword ptr \[rbp \+ 0x[0-9a-f]+\]', args[-3]), args
    assert re.fullmatch(r'mov r8, \w+', args[-2]), args
    # The step unpacks the pair: r9 = [pair], the stack argument = [pair + 8]
    # (0.7.1: mov r15, [rsi]; mov rax, [rsi + 8]; ...; mov [rsp + 0x20], rax).
    sim = re.fullmatch(r'mov (\w+), qword ptr \[(\w+)\]', args[0])
    assert sim and args[1] == f'mov rax, qword ptr [{sim.group(2)} + 8]', args
    assert args[-1] == f'mov r9, {sim.group(1)}', args
    assert 'mov qword ptr [rsp + 0x20], rax' in args, args
    verify_signal_delivery(anchors, signals, code)
    verify_signal_environment(anchors, signals, code)
    verify_signal_answer(anchors, signals, code)
    verify_signal_levers(anchors, signals, code)
    verify_plan_lanes(anchors, signals, code)
    verify_ping_orders(anchors, signals, code)
    verify_drive_windows(anchors, signals, code)
    verify_pit_clock(anchors, signals, code)


def verify_pit_clock(anchors, signals, code):
    """The pits' clock (1.7.1-dev18 and dev22): the world at receiver + 0x20
    and its other branch, the rally points, the spawn ticks against the
    world tick and Serpen's alive word, at the instructions the Serpen and
    Morgard builders read them with; the kind-0 environment's object.

    Superseded 2026-11-05 (1.7.3-dev1): `verify_take_play` also checked the
    take order's team play (the publisher pick, `sync_follower`, the shared
    sync and its records), the hunt plans and their test, the plan replace
    helper with ForcePassive and the builder's walk rule; a pit order is the
    team strategy's since then and those reads went."""
    def value(name):
        return numbers(declaration(signals, name))[0]
    def values(name):
        return numbers(declaration(signals, name))
    def disp(offset):
        return struct.pack('<I', offset)
    world, other = value('SIGNAL_RECEIVER_WORLD'), value('SIGNAL_WORLD_OTHER_RALLY')
    for name in ('SIGNAL_WALK_WORLD', 'SIGNAL_WALK_MORGARD_WORLD'):
        lines = masked(code(name))
        assert lines[0] == f'mov R, qword ptr [R + {world:#x}]', (name, lines)
        assert lines[1] == f'mov R, dword ptr [R + {other:#x}]', (name, lines)
    rally = values('SIGNAL_RALLY')
    for name, at in (('SIGNAL_WALK_RALLY', rally[0]), ('SIGNAL_WALK_MORGARD_RALLY', rally[1])):
        assert masked(code(name)) == [f'mov R, qword ptr [R + R + {at:#x}]',
                                      f'mov R, qword ptr [R + R + {at + 8:#x}]'], name
    assert value('SIGNAL_RALLY_STRIDE') == 0x10
    spawn = values('SIGNAL_SPAWN_TICK')
    assert masked(code('SIGNAL_WALK_SPAWN')) == [f'mov R, qword ptr [R + {spawn[0]:#x}]', 'xor R, R',
                                                 f'sub R, qword ptr [R + {value("SIGNAL_WORLD_TICK"):#x}]']
    assert masked(code('SIGNAL_WALK_MORGARD_SPAWN')) == [f'mov R, qword ptr [R + {spawn[1]:#x}]']
    assert code('SIGNAL_WALK_ALIVE') == bytes.fromhex('4883ba') + disp(value('SIGNAL_SERPEN_ALIVE')) + b'\0'
    # The kind-0 environment's kind method returns its object beside kind 0.
    assert code('SIGNAL_ENV_KIND0_OBJECT') == bytes.fromhex('488d91') + disp(value('SIGNAL_ENV_OBJECT'))


def verify_drive_windows(anchors, signals, code):
    """The driven windows (1.7.1-dev17): each PassiveLine flag at the
    displacement the sub plan choice, the builder and the support rule use
    (payload-relative where the code addresses the payload), the run-away
    latch where the fight plan reads, sets and clears it, the plan tags, and
    every gate of the support rule the mod mirrors."""
    def value(name):
        return numbers(declaration(signals, name))[0]
    def disp(offset):
        return struct.pack('<I', offset)
    payload = value('SIGNAL_BIG_PLAN_ARG')
    plan = value('SIGNAL_BIG_PLAN')
    hold, waiting = value('SIGNAL_PLAN_HOLD_WAVE'), value('SIGNAL_PLAN_WAITING')
    regroup, push = value('SIGNAL_PLAN_REGROUP_NOW'), value('SIGNAL_PLAN_PUSH_BASIS')
    split = value('SIGNAL_PLAN_SPLIT_ROLE')
    passive = value('SIGNAL_PLAN_PASSIVE_LINE')
    assert payload == plan + 8
    # The sub plan choice: cmp byte [rdx + flag - payload], 0.
    assert code('SIGNAL_REGROUP_READ') == bytes.fromhex('80ba') + disp(regroup - payload) + b'\0'
    assert code('SIGNAL_HOLD_READ') == bytes.fromhex('80ba') + disp(hold - payload) + b'\0'
    # The builder writes hold_wave and waiting as one word of 1, 1, and
    # push_basis 5.
    assert waiting == hold + 1
    assert code('SIGNAL_HOLD_BUILDER_WRITE') == bytes.fromhex('66c786') + disp(hold - payload) + bytes.fromhex('0101')
    # push_basis 5: one byte store (0.7.0), or a wider store whose byte at
    # push_basis is 5 (0.7.1 writes it with the new recall_why).
    store = text(code('SIGNAL_PUSH_BASIS_WRITE'))
    m = re.fullmatch(r'mov (byte|word|dword) ptr \[rsi \+ (0x[0-9a-f]+)\], (0x[0-9a-f]+|[0-9]+)', store[0])
    assert len(store) == 1 and m, store
    at, wide = int(m.group(2), 16), {'byte': 1, 'word': 2, 'dword': 4}[m.group(1)]
    assert at <= push - payload < at + wide, store
    assert (int(m.group(3), 0) >> 8 * (push - payload - at)) & 0xff == 5, store
    # line: PassiveLine's entry of the plan lanes, compared by the support
    # rule with the objective's lane byte.
    lanes = dict(re.findall(r'\((\d+),\s*(0x[0-9a-f]+)\)', declaration(signals, 'SIGNAL_PLAN_LANES')))
    line = int(lanes[str(passive)], 16)
    # The support rule: slot (a frame slot of the game's), mode byte and
    # mask, the two simulation words, the plan, split_role, the objective
    # against the line, its writes. The brain's fields are read off one
    # register and the simulation words off one, whichever the game picks.
    assert re.fullmatch(rf'cmp dword ptr \[rbp \+ 0x[0-9a-f]+\], {value("SIGNAL_SUPPORT_SLOT")}',
                        text(code('SIGNAL_SUPPORT_SLOT'))[0])
    assert code('SIGNAL_SUPPORT_MODE_READ') == bytes.fromhex('0fb651') + bytes([value('SIGNAL_RECEIVER_MODE')])
    assert code('SIGNAL_SUPPORT_MODE_MASK') == b'\xb8' + struct.pack('<I', value('SIGNAL_SUPPORT_MODES'))
    words = numbers(declaration(signals, 'SIGNAL_SUPPORT_SIM_WORDS'))
    sims = [text(code('SIGNAL_SUPPORT_SIM_A')), text(code('SIGNAL_SUPPORT_SIM_B'))]
    assert [masked(code('SIGNAL_SUPPORT_SIM_A')), masked(code('SIGNAL_SUPPORT_SIM_B'))] == \
        [[f'cmp qword ptr [R + {w:#x}], 0'] for w in words], sims
    assert len({line[0].split('[')[1].split()[0] for line in sims}) == 1, sims
    objective = value('SIGNAL_OBJECTIVE')
    rule = {'SIGNAL_SUPPORT_PLAN': [f'cmp dword ptr [R + {plan:#x}], {passive}'],
            'SIGNAL_SUPPORT_SPLIT': [f'cmp byte ptr [R + {split:#x}], 0'],
            'SIGNAL_SUPPORT_OBJECTIVE': [f'movzx R, byte ptr [R + {objective:#x}]',
                                         f'movzx R, byte ptr [R + {objective + 1:#x}]'],
            'SIGNAL_SUPPORT_LANE': [f'cmp R, byte ptr [R + {line:#x}]'],
            'SIGNAL_SUPPORT_HOLD_WRITE': [f'mov byte ptr [R + {hold:#x}], R'],
            'SIGNAL_SUPPORT_WAIT_WRITE': [f'mov byte ptr [R + {waiting:#x}], R']}
    # 0.7.1 keeps the brain in one register for the whole rule. 0.7.2
    # reloads it from one frame slot before each read (each anchor then
    # starts with that load), and reaches the waiting write by a jump from
    # the hold write's block with the register unchanged.
    bases, slots = set(), set()
    for name, shape in rule.items():
        lines = text(code(name))
        load = re.fullmatch(r'mov (\w+), qword ptr \[rbp \+ (0x[0-9a-f]+)\]', lines[0])
        if load:
            slots.add(load.group(2))
            lines = lines[1:]
        assert [_REGISTER.sub('R', line) for line in lines[:len(shape)]] == shape, (name, text(code(name)))
        base = {re.search(r'\[(\w+) \+', line).group(1) for line in lines[:len(shape)]}
        assert len(base) == 1, (name, base)
        if load:
            assert base == {load.group(1)}, (name, lines)
        elif name != 'SIGNAL_SUPPORT_WAIT_WRITE' or not slots:
            bases |= base
    if slots:
        assert len(slots) == 1 and not bases, (slots, bases)
        hold = int(anchors['SIGNAL_SUPPORT_HOLD_WRITE']['rva'], 16)
        wait = int(anchors['SIGNAL_SUPPORT_WAIT_WRITE']['rva'], 16)
        reg = re.search(r'\[(\w+) \+', text(code('SIGNAL_SUPPORT_WAIT_WRITE'))[0]).group(1)
        flow = list(_DISASSEMBLER.disasm(code('SIGNAL_SUPPORT_HOLD_WRITE'), hold))
        assert flow[0].op_str.startswith(f'{reg}, '), flow[0].op_str
        assert flow[-1].mnemonic == 'jmp' and int(flow[-1].op_str, 16) == wait, flow[-1].op_str
        assert not any(i.op_str.split(',')[0] == reg for i in flow[1:]), 'hold block writes the brain register'
    else:
        assert len(bases) == 1, bases
    # The latch: BattlePlan + 0x20 (tag) and + 0x28 (tick), the plan at
    # brain + SIGNAL_BIG_PLAN; set to (1, now + 5 x the clock word), read
    # against the world tick, cleared once reached.
    tag, tick = value('SIGNAL_BATTLE_RUNAWAY') - plan, value('SIGNAL_BATTLE_RUNAWAY_TICK') - plan
    assert (tag, tick) == (0x20, 0x28)
    # The plan in one register throughout (rdi on 0.7.1, r15 on 0.7.2); the
    # simulation in another (0.7.2 loads it from a frame slot first).
    world = value('SIGNAL_WORLD_TICK')
    latch = text(code('SIGNAL_RUNAWAY_SET'))
    assert latch[:2] == [f'mov rax, qword ptr [rax + {value("SIGNAL_STATE_DELAY"):#x}]', 'lea rax, [rax + rax*4]'], latch
    if len(latch) == 6:
        assert re.fullmatch(r'mov \w+, qword ptr \[rbp \+ 0x[0-9a-f]+\]', latch[2]), latch
        latch = latch[:2] + latch[3:]
    sim = re.fullmatch(rf'add rax, qword ptr \[(\w+) \+ {world:#x}\]', latch[2])
    plan_reg = re.fullmatch(rf'mov qword ptr \[(\w+) \+ {tag:#x}\], 1', latch[3])
    assert len(latch) == 5 and sim and plan_reg, latch
    reg = plan_reg.group(1)
    assert latch[4] == f'mov qword ptr [{reg} + {tick:#x}], rax', latch
    # 0.8.0 keeps the plan in a frame slot: SIGNAL_RUNAWAY_PLAN_SLOT runs from
    # the load of the set's register up to the set, with nothing in between
    # writing that register, and the read loads another register from the
    # same slot first.
    read = text(code('SIGNAL_RUNAWAY_TAG_READ'))
    if 'SIGNAL_RUNAWAY_PLAN_SLOT' in anchors:
        run = text(code('SIGNAL_RUNAWAY_PLAN_SLOT'))
        load = re.fullmatch(rf'mov {reg}, qword ptr \[rbp \+ (0x[0-9a-f]+)\]', run[0])
        assert load, run
        end = int(anchors['SIGNAL_RUNAWAY_PLAN_SLOT']['rva'], 16) + len(code('SIGNAL_RUNAWAY_PLAN_SLOT'))
        assert end == int(anchors['SIGNAL_RUNAWAY_SET']['rva'], 16), hex(end)
        names = {reg, f'{reg}d', f'{reg}w', f'{reg}b'}
        assert not any(line.split(' ', 1)[1].split(',')[0] in names for line in run[1:]
                       if ' ' in line and not line.startswith(('cmp', 'test', 'j'))), run
        other = re.fullmatch(rf'mov (\w+), qword ptr \[rbp \+ {load[1]}\]', read[0])
        assert len(read) == 2 and other, read
        reg, read = other[1], read[1:]
    assert read == [f'cmp byte ptr [{reg} + {tag:#x}], 0'], read
    reads = text(code('SIGNAL_RUNAWAY_TICK_READ'))
    assert re.fullmatch(rf'mov rax, qword ptr \[\w+ \+ {world:#x}\]', reads[0]), reads
    assert reads[1:] == [f'cmp rax, qword ptr [{reg} + {tick:#x}]'], reads
    assert text(code('SIGNAL_RUNAWAY_CLEAR')) == [f'mov qword ptr [{reg} + {tag:#x}], 0']
    # Battle ends only at sub goal End (4): RunAway (3) keeps the plan.
    # (The sub goal at plan + 0xe0 up to 0.7.4, + 0x110 on 0.8.0.)
    assert re.fullmatch(r'cmp dword ptr \[rcx \+ 0x[0-9a-f]+\], 4', text(code('SIGNAL_BATTLE_DONE'))[0])
    assert len(text(code('SIGNAL_BATTLE_DONE'))) == 1
    # The plan tags: Battle raw 0 and 1, PassiveLine 3 (its lane entry).
    assert numbers(declaration(signals, 'SIGNAL_PLAN_BATTLE')) == [0, 1]
    assert passive == 3


def verify_ping_orders(anchors, signals, code):
    """The ping orders (1.7.1-dev13): the drop reason's tick next to its
    byte, the receive handler's Mia and BattleStop cases (the AI
    environment's kind check that ends both in kind 0; where the Mia case
    writes its stamps, between the vision positions and the seen ticks),
    and the objective formatter's two
    Morgard/Serpen fields (byte 1 phase, byte 2 with_battle).

    Superseded 2026-11-04 (1.7.1-dev17): the cases' tags and dev15's
    BattleStop record are no longer checked: the mod sends neither call."""
    def value(name):
        return numbers(declaration(signals, name))[0]
    def disp(offset):
        return struct.pack('<I', offset)
    def rva(name):
        return int(anchors[name]['rva'], 16)
    def rel(data, at):
        return struct.unpack_from('<i', data, at)[0]
    plan = value('SIGNAL_TEAM_PLAN')
    # The tick, a u64 right after the byte: mov [r13 + tick], rax after the
    # 0x20 store; mov [rcx + tick], rax after the 0x21 store.
    tick = value('SIGNAL_OBJECTIVE_REASON_TICK')
    assert tick == value('SIGNAL_OBJECTIVE_REASON') + 8
    # Each tick store goes off the same register as its byte store (r13 and
    # rcx on 0.7.1, rsi on 0.7.2).
    for byte, store in (('SIGNAL_REASON_MODE_GATE', 'SIGNAL_REASON_TICK_MODE_GATE'),
                        ('SIGNAL_REASON_SERPEN', 'SIGNAL_REASON_TICK_SERPEN')):
        base = re.search(r'\[(\w+) \+', text(code(byte))[-1]).group(1)
        assert text(code(store)) == [f'mov qword ptr [{base} + {tick - plan:#x}], rax'], store
        assert rva(store) == rva(byte) + len(code(byte)), store
    for case in ('SIGNAL_MIA_CASE', 'SIGNAL_STOP_CASE'):
        # [pair] (the simulation), its environment, call [vtable + 0x40],
        # test rax, rax; je.
        assert in_order(text(code(case)), ['mov rdi, qword ptr [rdi]', *environment_reads('rdi', signals),
                                           'call qword ptr [rax + 0x40]', 'test rax, rax']), case
    # Mia: mov ebx, [rax + 4] (the enemy index), then after the check the
    # world tick into [rsi + rbx * 8 + 0xc40].
    mia = code('SIGNAL_MIA_CASE')
    assert mia.startswith(bytes.fromhex('8b5804'))
    assert bytes.fromhex('488b87') + disp(value('SIGNAL_WORLD_TICK')) in mia
    # The stamps lie between the positions and the seen ticks, never
    # written by the fog ping (SIGNAL_MIA_STAMPS went with the research key
    # F9 in 1.7.1-dev21).
    stamps = value('SIGNAL_VISION_POS') + 5 * 16
    assert mia.endswith(bytes.fromhex('488984de') + disp(stamps))
    assert stamps + 5 * 8 == value('SIGNAL_VISION_SEEN')
    # The formatter: rdi = &byte 1, [rsp + 0x48] = &byte 2; "phase" (5)
    # printed from rdi, "with_battle" (11) from [rsp + 0x48].
    # (The objective in rax up to 0.7.4, in rcx on 0.8.0.)
    fields = text(code('SIGNAL_OBJECTIVE_FIELDS'))
    held = re.fullmatch(r'lea rdi, \[(rax|rcx) \+ 1\]', fields[0])
    assert held and fields[1:] == [f'add {held[1]}, 2', f'mov qword ptr [rsp + 0x48], {held[1]}'], fields
    names = code('SIGNAL_OBJECTIVE_FIELD_NAMES')
    strings = code('SIGNAL_OBJECTIVE_NAME_STRINGS')
    assert strings == b'phasewith_battle'
    leas = [i for i in range(len(names) - 7) if names[i:i + 3] == bytes.fromhex('488d15')]
    assert len(leas) == 2, leas
    targets = [rva('SIGNAL_OBJECTIVE_FIELD_NAMES') + i + 7 + rel(names, i + 3) for i in leas]
    assert targets == [rva('SIGNAL_OBJECTIVE_NAME_STRINGS'), rva('SIGNAL_OBJECTIVE_NAME_STRINGS') + 5], targets
    assert bytes.fromhex('41b8050000004889f14989f9') in names
    assert names.endswith(bytes.fromhex('4c8d4c244841b80b000000'))


def verify_signal_answer(anchors, signals, code):
    """The scene call's answer (1.7.1-dev8): the second word of each pair the
    probe reads, the Ok reply onto list C and the join counter after it, the
    unsigned hp division, and the mark."""
    def value(name):
        return numbers(declaration(signals, name))[0]
    def disp(offset):
        return struct.pack('<I', offset)
    # x, then y 8 bytes on, in the opener and in the scene block.
    assert disp(value('SIGNAL_UNIT_POS') + 8) in code('SIGNAL_UNIT_POS_READ')
    assert disp(value('SIGNAL_SCENE_POS') + 8) in code('SIGNAL_SCENE_WRITE')
    # The scene block, each field by its own store: the first set to 1
    # (mov qword [rsi + block], 1), the tick from r14, x and y from rcx and
    # rax, the distance from rdi, the byte from bl.
    scene = code('SIGNAL_SCENE_WRITE')
    for store in [bytes.fromhex('48c786') + disp(value('SIGNAL_SCENE_BLOCK')) + disp(1),
                  bytes.fromhex('4c89b6') + disp(value('SIGNAL_SCENE_TICK')),
                  bytes.fromhex('48898e') + disp(value('SIGNAL_SCENE_POS')),
                  bytes.fromhex('488986') + disp(value('SIGNAL_SCENE_POS') + 8),
                  bytes.fromhex('4889be') + disp(value('SIGNAL_SCENE_DIST')),
                  bytes.fromhex('889e') + disp(value('SIGNAL_SCENE_FLAG'))]:
        assert store in scene, store.hex()
    # The units table: [rdx + rcx*8 + units], rdx the side's row (lea r8,
    # [r10 + r10*4]: side * 5).
    assert bytes.fromhex('4c8bb4ca') + disp(value('SIGNAL_SIM_UNITS')) in code('SIGNAL_SCENE_KIND_READ')
    assert 'lea R, [R + R*4]' in masked(code('SIGNAL_SCENE_KIND_READ'))
    # hp * 100 (imul rax, [r14 + hp], 0x64) over max hp, unsigned (div rcx).
    assert bytes.fromhex('496b86') + disp(value('SIGNAL_UNIT_HP')) + bytes([0x64]) in code('SIGNAL_UNIT_HP_READ')
    assert code('SIGNAL_UNIT_HP_READ').count(bytes.fromhex('48f7f1')) == 2
    # The Ok reply: list C's length, capacity and pointer; tag 9 at +0
    # (mov byte [rax + rcx*8], 9), a qword 0 at +8, the length stored back,
    # then join (the eighth counter) += 1.
    push = code('SIGNAL_REPLY_OK_PUSH')
    c = value('SIGNAL_TEAM_LIST_C')
    for offset in (c, c + 8, c + 16):
        assert disp(offset) in push, offset
    assert bytes.fromhex('488d0c5b') in push
    assert bytes.fromhex('c604c809') in push
    assert bytes.fromhex('48c744c80800000000') in push
    assert push.endswith(bytes.fromhex('48ff86') + disp(value('SIGNAL_JOIN_STATS') + 7 * 8))
    # The BattleHelp case reads the target (mov r14, [rax + 8]) and goes
    # straight on to the kind check: no read of the word at +4.
    assert code('SIGNAL_HELP_TARGET_READ') == bytes.fromhex('4c8b7008')
    end = int(anchors['SIGNAL_HELP_TARGET_READ']['rva'], 16) + 4
    assert end == int(anchors['SIGNAL_HELP_KIND_CHECK']['rva'], 16)
    mark = int(declaration(signals, 'SIGNAL_MARK').strip().replace('_', ''), 0)
    assert 0 < mark < 1 << 32 and mark != 0xffffffff, mark


def verify_signal_levers(anchors, signals, code):
    """The per-player lever tests (1.7.1-dev10): the objective setter (its
    trace test, the side fields it clears by tag, the 3 bytes it writes),
    the inbox HideLine's path to Gank(lane) through it, and the vision
    table's fields with the squared distance, against the anchored code."""
    def value(name):
        return numbers(declaration(signals, name))[0]
    def disp(offset):
        return struct.pack('<I', offset)
    def rva(name):
        return int(anchors[name]['rva'], 16)
    plan = value('SIGNAL_TEAM_PLAN')
    def in_plan(name):
        return disp(value(name) - plan)
    # The setter tests the trace flag on its team plan argument (cmp byte
    # [rcx + trace], 0) and jumps to the stores when it is 0.
    trace = code('SIGNAL_OBJECTIVE_TRACE_TEST')
    assert trace[:7] == bytes.fromhex('80b9') + in_plan('SIGNAL_TRACE_ON') + bytes(1)
    assert trace[7:9] == bytes.fromhex('0f84')
    jump = rva('SIGNAL_OBJECTIVE_TRACE_TEST') + len(trace) + struct.unpack('<i', trace[9:13])[0]
    assert jump == rva('SIGNAL_OBJECTIVE_STORES')
    # The stores by the new tag (cmp dl, 2 Defense; cmp eax, 0xff none;
    # cmp dl, 8 PressTower; cmp dl, 5 Repair): def_depart (0.7.0 +0x778,
    # twice), press_follower (+0xd58, twice), repair_line (+0xd5b = 0xff),
    # repair_owner (+0x798); byte 2, then the word; then ret, no call. The
    # side fields are the game's own (the mod never touches them), so only
    # their pattern is checked: they move with each update (0.7.1).
    stores = code('SIGNAL_OBJECTIVE_STORES')
    for test in ['80fa02', '3dff000000', '80fa08', '80fa05']:
        assert bytes.fromhex(test) in stores, test
    side = [line for line in masked(stores) if line.startswith('mov ') and line.endswith((', 0', ', 0xff'))]
    qwords = [line for line in side if line.startswith('mov qword ptr [R + 0x') and line.endswith(', 0')]
    byte_zero = [line for line in side if line.startswith('mov byte ptr [R + 0x') and line.endswith(', 0')]
    byte_none = [line for line in side if line.startswith('mov byte ptr [R + 0x') and line.endswith(', 0xff')]
    assert sorted(qwords.count(line) for line in set(qwords)) == [1, 2], qwords
    assert len(set(byte_zero)) == 1 and len(byte_zero) == 2, byte_zero
    assert len(byte_none) == 1, byte_none
    assert bytes.fromhex('8886') + disp(value('SIGNAL_OBJECTIVE') - plan + 2) in stores
    assert bytes.fromhex('668986') + in_plan('SIGNAL_OBJECTIVE') in stores
    assert bytes.fromhex('4881c4080100005b5f5e415e415f5dc3') in stores
    # No call before the ret (by instruction: 0.7.2's displacements hold an
    # 0xe8 byte).
    head = text(stores[:stores.index(bytes.fromhex('5b5f5e415e415f5dc3'))])
    assert not any(line.startswith('call') for line in head), head
    # The handler's dispatch: tag - 1 (dec ecx; cmp ecx, 10) through the
    # table (lea r10, [rip + d]); HideLine and HideLineToo share the case.
    dispatch = code('SIGNAL_HANDLER_DISPATCH')
    assert dispatch.startswith(bytes.fromhex('0fb608ffc983f90a'))
    at = dispatch.index(bytes.fromhex('4c8d15'))
    table = rva('SIGNAL_HANDLER_DISPATCH') + at + 7 + struct.unpack('<i', dispatch[at+3:at+7])[0]
    assert table == rva('SIGNAL_HANDLER_TAGS')
    tags = code('SIGNAL_HANDLER_TAGS')
    # HideLine's tag, 6 (the research key F5 sent it until 1.7.1-dev21; the
    # case still guards the objective and plan offsets the pings use).
    hide = 6
    for tag in (hide, hide + 1):
        assert table + struct.unpack_from('<i', tags, (tag - 1) * 4)[0] == rva('SIGNAL_HIDE_CASE'), tag
    # The case reads the lane (movzx ebx, byte [rax + 1]), then tests the
    # big plan for PassiveLine (cmp dword [rsi + plan], 3).
    assert code('SIGNAL_HIDE_CASE') == (bytes.fromhex('0fb6580183be') + disp(value('SIGNAL_BIG_PLAN'))
                                         + bytes([3]))
    # Its end: no objective (cmp byte [rsi + objective], 0xff), slots 0, 2,
    # 3, 4 (bt 0x1d on the player index), the slot's lane from 0x202010000
    # equal to the call's (cmp bl, al), then the setter with Gank(lane):
    # lea rcx, [rsi + team plan]; edx = lane << 8 | 6.
    gank = code('SIGNAL_HIDE_OBJECTIVE')
    assert gank.startswith(bytes.fromhex('80be') + disp(value('SIGNAL_OBJECTIVE')) + bytes([0xff]))
    assert bytes.fromhex('418b89') + disp(value('SIGNAL_PLAYER_INDEX')) in gank
    assert bytes.fromhex('b81d0000000fa3c8') in gank
    assert bytes.fromhex('48b80000010202000000') in gank
    assert bytes.fromhex('38c3') in gank
    assert bytes.fromhex('488d8e') + disp(plan) in gank
    at = gank.index(bytes.fromhex('0fb6d3c1e20883ca06')) + 9 + 7
    assert gank[at] == 0xe8
    target = rva('SIGNAL_HIDE_OBJECTIVE') + at + 5 + struct.unpack('<i', gank[at+1:at+5])[0]
    assert target == value('SIGNAL_OBJECTIVE_SETTER')
    # The vision table: the position base kept in a frame slot ([rbp +
    # 0x2d0] on 0.7.0) from the team plan in another ([rbp + 0x2f0]).
    # 0.7.1: mov rax, [rbp + plan]; lea r15, [rax + pos]; mov [rbp + base],
    # r15. 0.7.2 keeps the base in rdi and stores an unrelated register
    # between the lea and its store.
    base = text(code('SIGNAL_VISION_BASE'))
    assert len(base) in (3, 4), base
    plan_slot = re.fullmatch(r'mov rax, qword ptr \[rbp \+ (0x[0-9a-f]+)\]', base[0]).group(1)
    lea = re.fullmatch(rf'lea (\w+), \[rax \+ {value("SIGNAL_VISION_POS") - plan:#x}\]', base[1])
    assert lea, base
    base_slot = re.fullmatch(rf'mov qword ptr \[rbp \+ (0x[0-9a-f]+)\], {lea.group(1)}', base[-1]).group(1)
    assert all(lea.group(1) not in line.split(',')[0] for line in base[2:-1]), base
    vision = code('SIGNAL_VISION_STORES')
    lines = masked(vision)
    # By the enemy's player index, his unit from the units table (its base
    # is set before the loop on 0.7.1: SIGNAL_VISION_UNITS).
    assert lines[0] == f'mov R, dword ptr [R + {value("SIGNAL_PLAYER_INDEX"):#x}]', lines[0]
    units = lines + (masked(code('SIGNAL_VISION_UNITS')) if 'SIGNAL_VISION_UNITS' in anchors else [])
    assert f'lea R, [R + {value("SIGNAL_SIM_UNITS"):#x}]' in units
    # Seen and checked = the world tick, into the team plan from its slot.
    assert f'mov R, qword ptr [R + {value("SIGNAL_WORLD_TICK"):#x}]' in lines
    # The team plan from its slot (into r15 on 0.7.1, rdi on 0.7.2), then
    # seen and checked written off that register.
    plan_reg = next(re.fullmatch(rf'mov (\w+), qword ptr \[rbp \+ {plan_slot}\]', line).group(1)
                    for line in text(vision) if re.fullmatch(rf'mov \w+, qword ptr \[rbp \+ {plan_slot}\]', line))
    for name in ('SIGNAL_VISION_SEEN', 'SIGNAL_VISION_CHECKED'):
        assert re.search(rf'mov qword ptr \[{plan_reg} \+ \w+\*8 \+ {value(name) - plan:#x}\], \w+',
                         '\n'.join(text(vision))), name
    # The distance is squared: imul, imul, add, stored; no root.
    assert f'mov R, qword ptr [R + {value("SIGNAL_UNIT_POS"):#x}]' in lines
    assert f'mov R, qword ptr [R + {value("SIGNAL_UNIT_POS") + 8:#x}]' in lines
    assert in_order(lines, ['imul R, R', 'imul R, R', 'add R, R',
                            f'mov qword ptr [R + R*8 + {value("SIGNAL_VISION_DISTANCE") - plan:#x}], R'])
    assert not any(line.startswith('sqrt') for line in lines)
    # The position: index * 16 into the base, x then y.
    assert any(re.fullmatch(rf'mov \w+, qword ptr \[rbp \+ {base_slot}\]', line) for line in text(vision))
    assert in_order(lines, ['shl R, 4', 'mov qword ptr [R + R], R', 'mov qword ptr [R + R + 8], R'])
    # Five entries each: positions (16 bytes), the Mia stamps, then seen,
    # checked and the distance (8 bytes); the big plan is the dev8 kind.
    assert value('SIGNAL_VISION_POS') + 5 * 16 + 5 * 8 == value('SIGNAL_VISION_SEEN')
    assert value('SIGNAL_VISION_SEEN') + 40 == value('SIGNAL_VISION_CHECKED')
    assert value('SIGNAL_VISION_CHECKED') + 40 == value('SIGNAL_VISION_DISTANCE')
    assert value('SIGNAL_BIG_PLAN') == value('SIGNAL_SCENE_KIND')
    assert value('SIGNAL_BIG_PLAN_ARG') == value('SIGNAL_SCENE_ARG')


def verify_plan_lanes(anchors, signals, code):
    """The standing request's reads (1.7.1-dev12): the objective handlers'
    drop reason byte (two of its stores), and the big plan's lane by tag:
    the formatter's jump table by tag - 2, each case passing the payload at
    plan + 8 to its payload formatter, and that formatter's line field."""
    def value(name):
        return numbers(declaration(signals, name))[0]
    def rva(name):
        return int(anchors[name]['rva'], 16)
    def rel(data, at):
        return struct.unpack_from('<i', data, at)[0]
    reason = struct.pack('<I', value('SIGNAL_OBJECTIVE_REASON') - value('SIGNAL_TEAM_PLAN'))
    # mov byte [r13 + reason], 0x20; mov rcx, [rsp + 0x48]; mov byte [rcx +
    # reason], 0x21 (0.7.1). 0.7.2 keeps the team plan in rsi for both and
    # loads nothing before the second.
    at = struct.unpack('<I', reason)[0]
    assert masked(code('SIGNAL_REASON_MODE_GATE')) == [f'mov byte ptr [R + {at:#x}], 0x20']
    serpen = text(code('SIGNAL_REASON_SERPEN'))
    if len(serpen) == 2:
        assert re.fullmatch(r'mov rcx, qword ptr \[rsp \+ 0x[0-9a-f]+\]', serpen[0]), serpen
    assert len(serpen) in (1, 2), serpen
    assert masked(code('SIGNAL_REASON_SERPEN'))[-1] == f'mov byte ptr [R + {at:#x}], 0x21', serpen
    # mov rax, [rcx]; sub rax, 2; ...; lea rax, [rip + table]; jmp.
    dispatch = code('SIGNAL_PLAN_DISPATCH')
    assert dispatch.startswith(bytes.fromhex('488b014883e802'))
    assert dispatch.endswith(bytes.fromhex('ffe2'))
    at = dispatch.index(bytes.fromhex('488d05'))
    table = rva('SIGNAL_PLAN_DISPATCH') + at + 7 + rel(dispatch, at + 3)
    assert table == rva('SIGNAL_PLAN_TABLE')
    tags = code('SIGNAL_PLAN_TABLE')
    payload = value('SIGNAL_BIG_PLAN') + 8
    assert payload == value('SIGNAL_BIG_PLAN_ARG')
    lanes = {int(tag): int(offset, 16) for tag, offset in
             re.findall(r'\(\s*([0-9]+)\s*,\s*(0x[0-9a-f]+)\s*\)', declaration(signals, 'SIGNAL_PLAN_LANES'))}
    assert set(lanes) == set(PLAN_LANES), lanes
    for tag, offset in lanes.items():
        case, inner = PLAN_LANES[tag]
        assert table + rel(tags, (tag - 2) * 4) == rva(case), tag
        body = code(case)
        # add rcx, 8 (the payload); ...; call the payload's formatter.
        assert body.startswith(bytes.fromhex('4883c108')), tag
        assert body[-5] == 0xe8, tag
        assert rva(case) + len(body) + rel(body, len(body) - 4) == rva(inner), tag
        # mov reg, [rcx] (the payload), then lea any, [reg + field].
        field = offset - payload
        assert 0 <= field < 0x400, tag  # PassiveLine's payload grew past 0x200 in 0.8.0
        lines = text(code(inner))
        load = next(line for line in lines if re.fullmatch(r'mov \w+, qword ptr \[rcx\]', line))
        reg = load.split()[1].rstrip(',')
        leas = [re.fullmatch(rf'lea \w+, \[{reg} \+ (0x[0-9a-f]+|[0-9]+)\]', line) for line in lines]
        assert field in [int(m.group(1), 0) for m in leas if m], tag


def environment_reads(simulation, signals):
    """The two loads of the AI environment's trait object off the simulation
    register: data into rcx, vtable into rax (0.7.1 at the simulation's
    start, 0.7.2 at + 0x380)."""
    env = numbers(declaration(signals, 'SIGNAL_SIM_ENV'))[0]
    data = f'[{simulation}]' if env == 0 else f'[{simulation} + {env:#x}]'
    vtable = env + 8 if env + 8 < 10 else f'{env + 8:#x}'  # as the disassembler prints it
    return [f'mov rcx, qword ptr {data}', f'mov rax, qword ptr [{simulation} + {vtable}]']


def verify_signal_environment(anchors, signals, code):
    """The AI environment (1.7.1-dev7): each listed vtable is a Rust vtable
    (drop pointer, size, align 8) whose slot 0x40 is the kind method of its
    kind, and the receive handler asks that method before each scene."""
    bodies = {255: 'SIGNAL_ENV_WRAPPER_BODY', 0: 'SIGNAL_ENV_KIND0_BODY',
              1: 'SIGNAL_ENV_KIND1_BODY', 2: 'SIGNAL_ENV_KIND2_BODY'}
    table = re.findall(r'\(\s*(0x[0-9a-f]+)\s*,\s*(u8::MAX|[0-9]+)\s*\)',
                       declaration(signals, 'SIGNAL_ENV_VTABLES'))
    assert len(table) == 6, table
    for rva, kind in table:
        kind = 255 if kind == 'u8::MAX' else int(kind)
        tag = f'SIGNAL_ENV_{int(rva, 16):X}'
        assert int(anchors[f'{tag}_DROP']['rva'], 16) == int(rva, 16), rva
        assert int(anchors[f'{tag}_LAYOUT']['rva'], 16) == int(rva, 16) + 8, rva
        assert code(f'{tag}_LAYOUT')[8:] == struct.pack('<Q', 8), rva
        assert int(anchors[f'{tag}_KIND']['rva'], 16) == int(rva, 16) + 0x40, rva
        target = int(anchors[f'{tag}_KIND']['pointer_target'], 16)
        assert target == int(anchors[bodies[kind]]['rva'], 16), (rva, kind)
    # Each kind method: lea rdx, [rcx + d]; then eax = kind; ret. The
    # wrapper forwards to slot 0x40 of the inner object's vtable.
    assert code('SIGNAL_ENV_KIND0_BODY').endswith(bytes.fromhex('31c0c3'))
    for kind in (1, 2):
        assert code(f'SIGNAL_ENV_KIND{kind}_BODY').endswith(b'\xb8' + struct.pack('<I', kind) + b'\xc3')
    # (0.8.0 encodes the jump without the REX prefix: the same instructions.)
    assert text(code('SIGNAL_ENV_WRAPPER_BODY')) == ['mov rax, qword ptr [rcx]', 'mov rdx, qword ptr [rcx + 8]',
                                                    'mov rcx, rax', 'jmp qword ptr [rdx + 0x40]']
    # The handler's cases: call [vtable + 0x40], mov cl, reason, test rax,
    # rax; no scene when it is 0 (Battle and BattleDive jump to the scene
    # call only when not 0, BattleHelp jumps past it when 0).
    for name, reason, branch in [('SIGNAL_BATTLE_KIND_CHECK', 1, '0f85'),
                                 ('SIGNAL_DIVE_KIND_CHECK', 3, '75'),
                                 ('SIGNAL_HELP_KIND_CHECK', 2, '0f84')]:
        body = code(name)
        assert bytes.fromhex('ff5040') in body, name
        # The environment off the simulation ([pair]): SIGNAL_SIM_ENV.
        assert in_order(text(body), ['mov rax, qword ptr [rdi]', *environment_reads('rax', signals)]), name
        at = body.index(bytes([0xb1, reason]) + bytes.fromhex('4885c0'))
        assert body[at + 5:].startswith(bytes.fromhex(branch)), name
        end = int(anchors[name]['rva'], 16) + len(body)
        jump = struct.unpack_from('<i' if len(branch) == 4 else '<b', body, at + 5 + len(branch) // 2)[0]
        scene = int(anchors['SIGNAL_SCENE_CALL']['rva'], 16)
        if reason == 2:
            assert end == scene - 0x1a, name
        else:
            assert end + jump == scene - 0x1a, name


def verify_signal_delivery(anchors, signals, code):
    """The delivery probe (1.7.1-dev6): hooked calls, the receiver fields
    and the gate's rules per sender slot, against the anchored code."""
    def rva(name):
        return int(anchors[name]['rva'], 16)
    for name, (site, value) in SIGNAL_CALLS.items():
        assert numbers(declaration(signals, site)) == [rva(name)], name
        assert bytes(numbers(declaration(signals, value))).hex() == anchors[name]['bytes'], name
    sites = numbers(declaration(signals, 'SIGNAL_HEARD_SITES'))
    calls = numbers(declaration(signals, 'SIGNAL_HEARD_BYTES'))
    assert sites == [rva('SIGNAL_HEARD_CALL_1'), rva('SIGNAL_HEARD_CALL_2')]
    assert bytes(calls).hex() == code('SIGNAL_HEARD_CALL_1').hex() + code('SIGNAL_HEARD_CALL_2').hex()
    for call in ['SIGNAL_HEARD_CALL_1', 'SIGNAL_HEARD_CALL_2']:
        assert int(anchors[call]['target'], 16) == rva('SIGNAL_HEARD_PROLOGUE'), call
    assert int(anchors['SIGNAL_SCENE_CALL']['target'], 16) == rva('SIGNAL_SCENE_PROLOGUE')
    # The handler takes the signal from its seventh argument (mov rax,
    # [rsp + d], d from the handler's own prologue).
    seventh = frame_argument(code('SIGNAL_HEARD_PROLOGUE'), 7)
    assert code('SIGNAL_HANDLER_SIGNAL') == bytes.fromhex('488b8424') + struct.pack('<I', seventh)
    # BattleHelp: the target at signal + 8, reason 2 (mov cl, 2).
    assert code('SIGNAL_HELP_CASE').startswith(bytes.fromhex('4c8b7008'))
    assert code('SIGNAL_HELP_CASE').endswith(bytes.fromhex('b102'))
    # The receiver: its mode byte (mov r12, [pair + 8]; movzx ecx, byte
    # [r12 + mode]) and the state holding the delay (mov rax, [r12 + state]).
    mode = numbers(declaration(signals, 'SIGNAL_RECEIVER_MODE'))[0]
    state = numbers(declaration(signals, 'SIGNAL_RECEIVER_STATE'))[0]
    assert code('SIGNAL_MODE_READ') == bytes.fromhex('4c8b6008410fb64c24') + bytes([mode])
    assert code('SIGNAL_DELAY_READ').startswith(bytes.fromhex('498b4424') + bytes([state]))
    # Eight join counters: the last at +0x38.
    join = numbers(declaration(signals, 'SIGNAL_JOIN_STATS'))[0]
    assert code('SIGNAL_JOIN_LAST') == bytes.fromhex('48ff86') + struct.pack('<I', join + 0x38)


# The team call (1.7.3-dev6; docs/investigation-morgard-call.md): each field
# of the version's TEAM_CALL table and the CALL_* constant it names.
TEAM_CALL_FIELDS = [
    'commit_sites', 'commit_bytes', 'commit', 'commit_prologue', 'hunt_site', 'hunt_bytes', 'hunt', 'hunt_prologue',
    'detour_site', 'detour_bytes', 'serpen_hunt_site', 'serpen_hunt_bytes', 'enemies_site', 'enemies_bytes',
    'enemies', 'enemies_prologue', 'threat_site', 'threat_bytes', 'threat', 'threat_prologue', 'strength_site',
    'strength_bytes', 'strength', 'strength_prologue', 'rule_site', 'rule_bytes', 'rule', 'rule_prologue',
    'record_none', 'record_stride', 'answer', 'answer_stride',
                    'record_phase', 'arrive', 'deadline', 'stop', 'pred_dpt', 'hold_site', 'hold_bytes',
    'hold', 'hold_prologue']


def verify_team_call(anchors, folder):
    """The team call (1.7.3-dev6): a version without CALL_* anchors has no
    table (`TEAM_CALL` None, no CALL_* constant), so nothing is hooked there.
    One with them: the eight hooked calls with their targets, prologues,
    argument counts and result tests; the team plan passed from the commit
    into the direct hunt; and the two team plan offsets read through it."""
    signals = (folder/'signals.rs').read_text(encoding='utf-8')
    table = declaration(signals, 'TEAM_CALL').strip()
    if 'CALL_COMMIT_CALL_A' not in anchors:
        assert table == 'None', table
        assert 'const CALL_' not in signals
        return
    # The table names each field's own constant.
    pairs = re.findall(r'(\w+): &?(CALL_\w+)', table)
    assert [f for f, _ in pairs] == TEAM_CALL_FIELDS, pairs
    for field, const in pairs:
        assert const == 'CALL_' + field.upper(), (field, const)
    def value(name):
        return numbers(declaration(signals, name))[0]
    def code(name):
        return bytes.fromhex(anchors[name]['bytes'])
    def rva(name):
        return int(anchors[name]['rva'], 16)
    def shape(name):
        return masked(code(name))
    # The calls: sites, bytes, targets, prologues.
    calls = [('CALL_COMMIT_CALL_A', 0, 'COMMIT'), ('CALL_COMMIT_CALL_B', 1, 'COMMIT'),
             ('CALL_HUNT_CALL', None, 'HUNT'), ('CALL_ENEMIES_CALL', None, 'ENEMIES'),
             ('CALL_STRENGTH_CALL', None, 'STRENGTH'), ('CALL_THREAT_CALL', None, 'THREAT'),
             ('CALL_RULE_CALL', None, 'RULE')]
    for name, i, what in calls:
        sites = numbers(declaration(signals, f'CALL_{what}_SITES' if i is not None else f'CALL_{what}_SITE'))
        data = numbers(declaration(signals, f'CALL_{what}_BYTES'))
        if i is not None:
            sites, data = [sites[i]], data[5 * i:5 * i + 5]
        assert sites == [rva(name)], name
        assert bytes(data) == code(name), name
        assert int(anchors[name]['target'], 16) == value(f'CALL_{what}') == rva(f'CALL_{what}_PROLOGUE'), name
        assert bytes(numbers(declaration(signals, f'CALL_{what}_PROLOGUE'))) == code(f'CALL_{what}_PROLOGUE'), name
    # The two other calls of the direct hunt (for Serpen) share its target.
    for what in ('DETOUR', 'SERPEN_HUNT'):
        assert value(f'CALL_{what}_SITE') == rva(f'CALL_{what}_CALL'), what
        assert bytes(numbers(declaration(signals, f'CALL_{what}_BYTES'))) == code(f'CALL_{what}_CALL'), what
        assert int(anchors[f'CALL_{what}_CALL']['target'], 16) == value('CALL_HUNT'), what
    # Arguments: the commit takes seven (team plan, ?, the player state in
    # r8, ?, three on the stack; it reads the seventh), the hunt twelve (it
    # reads the twelfth). Both frames: lea rbp, [rsp + 0x80].
    for what, last in (('COMMIT', 7), ('HUNT', 12)):
        assert text(code(f'CALL_{what}_FRAME')) == ['lea rbp, [rsp + 0x80]'], what
        assert rva(f'CALL_{what}_FRAME') == rva(f'CALL_{what}_PROLOGUE') + len(code(f'CALL_{what}_PROLOGUE'))
        d = frame_argument(code(f'CALL_{what}_PROLOGUE'), last) - 0x80
        assert text(code(f'CALL_{what}_LAST_ARG')) == [f'mov rcx, qword ptr [rbp + {d:#x}]'], what
    side, index = value('SIGNAL_PLAYER_SIDE'), value('SIGNAL_PLAYER_INDEX')
    # The commit's calls pass the team plan in rcx (rsi), something in rdx,
    # the player state in r8 and r9, three on the stack. 0.7.1 loads r8 from a
    # frame slot among the arguments and body 2 reads the side and index
    # from that slot after the call. 0.7.2 copies r8 from a register before
    # the arguments (CALL_COMMIT_PLAYER_SET_*, with r8 untouched up to the
    # call) and copies it again after call b (CALL_COMMIT_RESULT_B_GAP), then
    # reads the side and index off r8.
    for x in ('A', 'B'):
        args = text(code(f'CALL_COMMIT_ARGS_{x}'))
        assert rva(f'CALL_COMMIT_ARGS_{x}') + len(code(f'CALL_COMMIT_ARGS_{x}')) == rva(f'CALL_COMMIT_CALL_{x}'), x
        # (Body 2 keeps the team plan in rsi up to 0.7.4, in r15 on 0.8.0.)
        assert args[0] in ('mov rcx, rsi', 'mov rcx, r15') and args[1].startswith('mov rdx, ') \
            and args[-1].startswith('mov r9, '), args
        loads = [line for line in args if line.startswith('mov r8, ')]
        reads = text(code('CALL_COMMIT_PLAYER'))
        if loads:
            assert len(args) == 4 and loads == [args[2]], args
            player = re.fullmatch(r'mov r8, qword ptr \[rbp \+ (0x[0-9a-f]+)\]', args[2]).group(1)
            # Body 2 reads the side and index off that same slot.
            assert reads[0] == f'mov rax, qword ptr [rbp + {player}]', reads
        else:
            before = list(_DISASSEMBLER.disasm(code(f'CALL_COMMIT_PLAYER_SET_{x}'), rva(f'CALL_COMMIT_PLAYER_SET_{x}')))
            source = re.fullmatch(r'r8, (\w+)', before[0].op_str).group(1)
            assert before[0].mnemonic == 'mov', before[0]
            # Nothing between the copy and the arguments writes r8.
            gap = rva(f'CALL_COMMIT_ARGS_{x}') - rva(f'CALL_COMMIT_PLAYER_SET_{x}')
            assert 0 < gap <= 0x40 and len(code(f'CALL_COMMIT_PLAYER_SET_{x}')) == 3, x
            if x == 'B':
                assert text(code('CALL_COMMIT_RESULT_B_GAP')) == [f'mov r8, {source}']
                assert rva('CALL_COMMIT_RESULT_B_GAP') == rva('CALL_COMMIT_CALL_B') + 5
                assert all(re.search(r'\[r8 \+', line) for line in reads if '0x820' in line or '0x8b0' in line), reads
        # The result: test al, al right after (b: after one copy of r8).
        gap = rva(f'CALL_COMMIT_RESULT_{x}') - rva(f'CALL_COMMIT_CALL_{x}') - 5
        assert gap in (0, 3, 7) and shape(f'CALL_COMMIT_RESULT_{x}')[0] == 'test R, R', x
        assert text(code(f'CALL_COMMIT_RESULT_{x}'))[0] == 'test al, al', x
    assert f'mov R, qword ptr [R + {side:#x}]' in shape('CALL_COMMIT_PLAYER')
    assert f'mov R, dword ptr [R + {index:#x}]' in shape('CALL_COMMIT_PLAYER')
    # The team plan: the commit keeps its first argument in rsi and passes
    # rsi to each direct hunt as the first. The hunt keeps it in rsi (0.7.1)
    # or in a frame slot it reloads before each use (0.7.2); its record and
    # answer reads go off it.
    entry = text(code('CALL_COMMIT_ENTRY'))
    assert 'mov rsi, rcx' in entry and any(re.fullmatch(r'mov \w+, r8', line) for line in entry), entry
    assert 0 < rva('CALL_COMMIT_ENTRY') - rva('CALL_COMMIT_FRAME') <= 0x40
    hunt_entry = text(code('CALL_HUNT_ENTRY'))
    slot = next((m.group(1) for line in hunt_entry
                 for m in [re.fullmatch(r'mov qword ptr \[rbp \+ (0x[0-9a-f]+)\], rcx', line)] if m), None)
    assert 'mov rsi, rcx' in hunt_entry or slot, hunt_entry
    assert 0 < rva('CALL_HUNT_ENTRY') - rva('CALL_HUNT_FRAME') <= 0x30
    plan = f'qword ptr [rbp + {slot}]' if slot else 'rsi'

    def off_plan(name, pattern):
        """The anchor's line matching pattern (its base register written
        BASE) addresses the hunt's team plan: rsi, or a register the anchor
        loaded from the plan's slot before it and kept."""
        lines = text(code(name))
        for k, line in enumerate(lines):
            m = re.fullmatch(pattern.replace('BASE', r'(\w+)'), line)
            if not m:
                continue
            base = m.group(1)
            if not slot:
                return base == 'rsi'
            loads = [j for j in range(k) if lines[j] == f'mov {base}, {plan}']
            return bool(loads) and not any(lines[j].startswith(f'mov {base},') for j in range(loads[-1] + 1, k))
        return False

    # The direct Morgard hunt after the loop: edx 1, flag 0; true commits.
    assert rva('CALL_HUNT_ARGS') + len(code('CALL_HUNT_ARGS')) == rva('CALL_HUNT_CALL')
    # (0.7.2 copies r9 into rdi between them and the call; no argument changes.)
    args = text(code('CALL_HUNT_ARGS'))
    assert args[:3] == ['mov edx, 1', 'mov rcx, rsi', 'xor r8d, r8d'], args
    assert all(re.fullmatch(r'mov (rbx|rdi|rsi|rbp|r1[2-5]), \w+', line) for line in args[3:]), args
    assert rva('CALL_HUNT_RESULT') == rva('CALL_HUNT_CALL') + 5
    assert text(code('CALL_HUNT_RESULT'))[:3] == ['mov ecx, eax', 'mov al, 1', 'test cl, cl']
    # The detour: the Morgard pass's call for Serpen (edx 0, flag 1); false
    # goes on.
    assert rva('CALL_DETOUR_ARGS') + len(code('CALL_DETOUR_ARGS')) == rva('CALL_DETOUR_CALL')
    assert text(code('CALL_DETOUR_ARGS')) == ['mov r8d, 1', 'mov rcx, rsi', 'xor edx, edx']
    assert rva('CALL_DETOUR_RESULT') == rva('CALL_DETOUR_CALL') + 5
    assert text(code('CALL_DETOUR_RESULT')) == ['nop', 'test al, al']
    # The direct Serpen hunt after the Morgard one: edx 0, flag 0.
    assert rva('CALL_SERPEN_HUNT_ARGS') + len(code('CALL_SERPEN_HUNT_ARGS')) == rva('CALL_SERPEN_HUNT_CALL')
    assert text(code('CALL_SERPEN_HUNT_ARGS')) == ['mov rcx, rsi', 'xor edx, edx', 'xor r8d, r8d']
    assert 0 < rva('CALL_SERPEN_HUNT_CALL') - rva('CALL_HUNT_CALL') <= 0x50
    # Inside the direct hunt (between its prologue and the commit's).
    hunt = value('CALL_HUNT')
    for name in ('CALL_ENEMIES_CALL', 'CALL_STRENGTH_CALL', 'CALL_THREAT_CALL', 'CALL_ANSWER_CODE',
                 'CALL_ANSWER_TICK', 'CALL_ANSWER_SUCCESS', 'CALL_RECORD_NONE', 'CALL_HUNT_ENTRY',
                 'CALL_ENEMIES_REFUSE', 'CALL_STRENGTH_REFUSE', 'CALL_THREAT_REFUSE', 'CALL_RULE_CALL',
                 'CALL_RULE_REFUSE'):
        assert hunt <= rva(name) < value('CALL_COMMIT'), name

    def refusal(name, number):
        """The refusal's code into a byte register: `mov cl, n` before a jump
        to the record (0.7.1), `mov r14b, n` before the test (0.7.2); or
        stored straight into the hunt's answer record (0.8.0: `mov byte ptr
        [rsi + k + 0x500], n`), returned as 'record'."""
        line = text(code(name))
        assert len(line) == 1, (name, line)
        if off_plan(name, rf'mov byte ptr \[BASE \+ \w+ \+ {value("CALL_ANSWER") + 8:#x}\], {number}'):
            return 'record'
        assert re.fullmatch(rf'mov (cl|r14b), {number}', line[0]), (name, line)
        return line[0].split()[1].rstrip(',')

    # The enemy count: four register arguments, the team plan first; refusal
    # 9 when over 2.
    args = text(code('CALL_ENEMIES_ARGS'))
    assert rva('CALL_ENEMIES_ARGS') + len(code('CALL_ENEMIES_ARGS')) == rva('CALL_ENEMIES_CALL')
    assert args[0] == f'mov rcx, {plan}', args
    assert [line.split(',')[0] for line in args[1:]] in (['mov edx', 'mov r8', 'mov r9'], ['movzx edx', 'mov r8', 'mov r9']), args
    assert text(code('CALL_ENEMIES_PROLOGUE'))[-1] == 'sub rsp, 0x38'
    result = text(code('CALL_ENEMIES_RESULT'))
    assert rva('CALL_ENEMIES_RESULT') == rva('CALL_ENEMIES_CALL') + 5
    register = refusal('CALL_ENEMIES_REFUSE', 9)
    if register in ('cl', 'record'):
        assert result[:2] == ['nop', 'cmp eax, 2'] and result[2].startswith('jbe '), result
        assert 0 < rva('CALL_ENEMIES_REFUSE') - (rva('CALL_ENEMIES_RESULT') + len(code('CALL_ENEMIES_RESULT'))) <= 0x30
    else:
        assert result[:3] == ['nop', f'mov {register}, 9', 'cmp eax, 2'] and result[3].startswith('ja '), result
        assert rva('CALL_ENEMIES_REFUSE') == rva('CALL_ENEMIES_RESULT') + 1
    # The strength check: six arguments; refusal 11 when false. Up to 0.7.4
    # the hunt calls it directly and the hold (below) calls the same
    # function. 0.8.0 calls a one-argument closure (`lea rcx, [rbp + d]`,
    # its environment) that calls the check (CALL_STRENGTH_INNER) or, for
    # one case, a variant; the hold calls the check itself (CALL_HOLD).
    args = text(code('CALL_STRENGTH_ARGS'))
    assert rva('CALL_STRENGTH_ARGS') + len(code('CALL_STRENGTH_ARGS')) == rva('CALL_STRENGTH_CALL')
    if 'CALL_STRENGTH_INNER' in anchors:
        assert len(args) == 1 and re.fullmatch(r'lea rcx, \[rbp \+ 0x[0-9a-f]+\]', args[0]), args
        assert text(code('CALL_STRENGTH_PROLOGUE')) == ['sub rsp, 0x48', 'mov r10, qword ptr [rcx]',
                                                        'cmp dword ptr [r10], 1'], text(code('CALL_STRENGTH_PROLOGUE'))
        inner = rva('CALL_STRENGTH_INNER') - value('CALL_STRENGTH')
        assert 0 < inner <= 0x100, hex(inner)
        assert int(anchors['CALL_STRENGTH_INNER']['target'], 16) == value('CALL_HOLD')
        check = 'CALL_HOLD'
    else:
        stores = sorted(int(m.group(1), 16) for line in args
                        for m in [re.fullmatch(r'mov qword ptr \[rsp \+ (0x[0-9a-f]+)\], \w+', line)] if m)
        assert stores == [0x20, 0x28] and f'mov rcx, {plan}' in args, args
        assert value('CALL_HOLD') == value('CALL_STRENGTH')
        assert numbers(declaration(signals, 'CALL_HOLD_PROLOGUE')) == \
            numbers(declaration(signals, 'CALL_STRENGTH_PROLOGUE'))
        check = 'CALL_STRENGTH'
    # The six-argument check's frame and its sixth argument.
    assert value(check) == rva(f'{check}_PROLOGUE'), check
    assert bytes(numbers(declaration(signals, f'{check}_PROLOGUE'))) == code(f'{check}_PROLOGUE'), check
    assert text(code(f'{check}_FRAME')) == ['lea rbp, [rsp + 0x80]']
    assert rva(f'{check}_FRAME') == rva(f'{check}_PROLOGUE') + len(code(f'{check}_PROLOGUE'))
    d = frame_argument(code(f'{check}_PROLOGUE'), 6) - 0x80
    last = text(code(f'{check}_LAST_ARG'))
    assert len(last) == 1 and re.fullmatch(rf'mov (rsi|rdi), qword ptr \[rbp \+ {d:#x}\]', last[0]), last
    result = text(code('CALL_STRENGTH_RESULT'))
    assert rva('CALL_STRENGTH_RESULT') == rva('CALL_STRENGTH_CALL') + 5
    assert result[0] == 'nop' and result[2] == 'test al, al' and result[3].startswith('je '), result
    register = refusal('CALL_STRENGTH_REFUSE', '0xb')
    if register in ('cl', 'record'):
        refuse_block = rva('CALL_STRENGTH_RESULT') + int(result[3].split()[-1], 16)
        assert 0 < rva('CALL_STRENGTH_REFUSE') - refuse_block <= 0x20, hex(refuse_block)
    else:
        assert result[1] == f'mov {register}, 0xb' and rva('CALL_STRENGTH_REFUSE') == rva('CALL_STRENGTH_RESULT') + 1
    # The hold: body 1's call of the six-argument check (the monster from
    # rsi, the player state in r9: from r13 up to 0.7.4, r14 on 0.8.0); true
    # goes on. 0.7.x loads one stack argument into rax first.
    assert value('CALL_HOLD_SITE') == rva('CALL_HOLD_CALL')
    assert bytes(numbers(declaration(signals, 'CALL_HOLD_BYTES'))) == code('CALL_HOLD_CALL')
    assert int(anchors['CALL_HOLD_CALL']['target'], 16) == value('CALL_HOLD')
    args = text(code('CALL_HOLD_ARGS'))
    assert rva('CALL_HOLD_ARGS') + len(code('CALL_HOLD_ARGS')) == rva('CALL_HOLD_CALL')
    if len(args) == 7:
        assert re.fullmatch(r'mov rax, qword ptr \[rbp \+ 0x[0-9a-f]+\]', args[0]), args
        args = args[1:]
    assert len(args) == 6, args
    assert re.fullmatch(r'mov qword ptr \[rsp \+ 0x28\], \w+', args[0]), args
    assert re.fullmatch(r'mov qword ptr \[rsp \+ 0x20\], \w+', args[1]), args
    assert args[2:4] == ['mov rcx, rbx', 'mov rdx, rsi'] and args[4].startswith('mov r8, '), args
    assert args[5] in ('mov r9, r13', 'mov r9, r14'), args
    assert rva('CALL_HOLD_RESULT') == rva('CALL_HOLD_CALL') + 5
    result = text(code('CALL_HOLD_RESULT'))
    assert result[0] == 'test al, al' and result[1].startswith('jne '), result
    # The threat check: five arguments (one stack store; it reads the fifth
    # after eight pushes and its sub; it reads no rcx, which 0.7.2 does not
    # set); true goes on to refusal 10, false (je) to the strength check's
    # block.
    args = text(code('CALL_THREAT_ARGS'))
    assert rva('CALL_THREAT_ARGS') + len(code('CALL_THREAT_ARGS')) == rva('CALL_THREAT_CALL')
    stores = [line for line in args if line.startswith('mov qword ptr [rsp + ')]
    assert len(stores) == 1 and stores[0].startswith('mov qword ptr [rsp + 0x20], '), args
    assert {line.split(',')[0] for line in args} >= {'mov rdx', 'mov r8', 'mov r9'}, args
    last = frame_argument(code('CALL_THREAT_PROLOGUE'), 5)
    assert text(code('CALL_THREAT_LAST_ARG')) == [f'mov rbx, qword ptr [rsp + {last:#x}]']
    assert 0 < rva('CALL_THREAT_LAST_ARG') - rva('CALL_THREAT_PROLOGUE') <= 0x20
    result = text(code('CALL_THREAT_RESULT'))
    assert rva('CALL_THREAT_RESULT') == rva('CALL_THREAT_CALL') + 5
    if 'xor al, 1' in result:
        # 0.8.0: al = not threat, or the strong flag; jne to the strength
        # block (which first builds the closure's environment).
        assert len(result) == 5 and result[:2] == ['nop', 'xor al, 1'], result
        assert re.fullmatch(r'mov (\w+), dword ptr \[rbp \+ 0x[0-9a-f]+\]', result[2]), result
        assert re.fullmatch(r'or al, \w+', result[3]) and result[4].startswith('jne '), result
        jump, reach = result[4], 0x80
    else:
        test = result.index('test al, al')
        assert result[0] == 'nop' and test in (1, 2) and result[test + 1].startswith('je '), result
        jump, reach = result[test + 1], 0x10
    strength_block = rva('CALL_THREAT_RESULT') + int(jump.split()[-1], 16)
    assert 0 < rva('CALL_STRENGTH_ARGS') - strength_block <= reach, hex(strength_block)
    register = refusal('CALL_THREAT_REFUSE', '0xa')
    if register == 'cl':
        assert hunt < rva('CALL_THREAT_REFUSE') < rva('CALL_THREAT_CALL')
    else:
        # After the call: true, not the strong flag, then refusal 10.
        assert rva('CALL_THREAT_CALL') < rva('CALL_THREAT_REFUSE') < strength_block
    # The Serpen-or-push rule (1.7.5): four register arguments, the team
    # plan last; false (je) goes to the refusal-3 store, which sits within
    # 0x40 bytes of the jump's target.
    args = text(code('CALL_RULE_ARGS'))
    assert rva('CALL_RULE_ARGS') + len(code('CALL_RULE_ARGS')) == rva('CALL_RULE_CALL')
    assert [line.split(',')[0] for line in args] == ['mov rcx', 'mov rdx', 'mov r8', 'mov r9'], args
    assert args[3] == f'mov r9, {plan}', args
    assert text(code('CALL_RULE_PROLOGUE'))[-1] == 'sub rsp, 0x68'
    result = list(_DISASSEMBLER.disasm(code('CALL_RULE_RESULT'), rva('CALL_RULE_RESULT')))
    assert rva('CALL_RULE_RESULT') == rva('CALL_RULE_CALL') + 5
    test = [f'{i.mnemonic} {i.op_str}' for i in result].index('test al, al')
    assert test <= 1 and result[test + 1].mnemonic == 'je', result
    assert all(not i.op_str.startswith(('al', 'eax', 'rax')) for i in result[:test]), result
    refuse_block = int(result[test + 1].op_str, 16)
    assert 0 <= rva('CALL_RULE_REFUSE') - refuse_block <= 0x40, hex(refuse_block)
    assert re.fullmatch(rf'mov word ptr \[\w+(?: \+ \w+)? \+ {value("CALL_ANSWER") + 8:#x}\], 3',
                        text(code('CALL_RULE_REFUSE'))[0]), text(code('CALL_RULE_REFUSE'))
    # Team plan offsets: the record's None byte by k * 0x20, the answer
    # record by k * 0x10 (tick; the code at + 8: 4 at its first refusal, 12
    # at a commit).
    rec = value('CALL_RECORD_NONE')
    assert value('CALL_RECORD_STRIDE') == 0x20
    lines = text(code('CALL_RECORD_NONE'))
    assert in_order(lines, ['shl eax, 5']) and off_plan('CALL_RECORD_NONE', rf'cmp byte ptr \[BASE \+ rax \+ {rec:#x}\], 2'), lines
    assert lines.index('shl eax, 5') == len(lines) - 2, lines
    answer = value('CALL_ANSWER')
    assert value('CALL_ANSWER_STRIDE') == 0x10
    lines = text(code('CALL_ANSWER_TICK'))
    assert lines[0] == 'shl rcx, 4' and off_plan('CALL_ANSWER_TICK', rf'mov qword ptr \[BASE \+ rcx \+ {answer:#x}\], rax'), lines
    assert off_plan('CALL_ANSWER_CODE', rf'mov word ptr \[BASE \+ \w+ \+ {answer + 8:#x}\], 4'), text(code('CALL_ANSWER_CODE'))
    assert off_plan('CALL_ANSWER_SUCCESS', rf'mov byte ptr \[BASE \+ rcx \+ {answer + 8:#x}\], 0xc'), text(code('CALL_ANSWER_SUCCESS'))


# Which family reads a table file's constants. Everything not named here
# (identity.rs, items.rs, the rest of layout.rs) is read by families that are
# always reviewed together with the version. effects.rs belongs to the reader
# family, which only research builds install and no profile reviews.
_FAMILY_OF_FILE = {'signals.rs': 'signals', 'stat_sites.rs': 'stats', 'effects.rs': None, 'items.rs': 'shop'}
# A layout.rs constant belongs to the family of its prefix (0.8.0 Beta 1 is
# reviewed one family at a time; 0.7.x enables every family, so this only
# lets a family that is off keep draft values).
_FAMILY_OF_PREFIX = {'TOOLTIP_': 'tooltips', 'OUTLINE_': 'outline', 'ATTACK_': 'combat', 'AUTO_ATTACK_': 'combat',
                     'AIM_': 'combat', 'SKILL_': 'combat', 'ENTITY_GETTER': 'combat', 'STEER_': 'movement',
                     'DIRECT_': 'movement', 'MOVE_': 'movement', 'GOLD_': 'shop', 'BUYER_': 'shop', 'SHOP_': 'shop'}


def enabled_families(identity):
    """The family names a version's `ENABLED` lists, lower case."""
    return {name.lower() for name in re.findall(r'family::([A-Z]+)', declaration(identity, 'ENABLED'))}


def verify_no_placeholders(profile, folder):
    """No family the version enables still reads a draft value.

    The draft marks an address it could not carry `usize::MAX - n` and a value
    it only guessed with a REVIEW note. Both are fine in a family that stays
    off, and a crash in one that is on: 1.7.4-dev3 read a placeholder in the
    shop's buyer report, which no anchor covered.
    """
    families = set(profile.get('families', []))
    for path in sorted(folder.glob('*.rs')):
        if path.name in _FAMILY_OF_FILE and _FAMILY_OF_FILE[path.name] not in families:
            continue
        current = None
        for number, line in enumerate(path.read_text(encoding='utf-8').splitlines(), 1):
            m = re.match(r'\s*pub(?:\([a-z]+\))? (?:const|static) ([A-Z_0-9]+)', line)
            if m:
                current = m[1]
            prefix = next((p for p in _FAMILY_OF_PREFIX if current and current.startswith(p)), None)
            if prefix and _FAMILY_OF_PREFIX[prefix] not in families or line.lstrip().startswith('//!'):
                continue
            draft = 'usize::MAX' in line.split('//')[0] or 'REVIEW' in line
            assert not draft, f'{path.name}:{number} ({current}) holds a draft value in an enabled family'


def verify_sources(profile, root=ROOT):
    adapter = adapter_source(profile, root)
    folder = tables_folder(profile, root)
    identity = (folder/'identity.rs').read_text(encoding='utf-8')
    items = (folder/'items.rs').read_text(encoding='utf-8')
    preview = (folder/'effects.rs').read_text(encoding='utf-8')
    # The hook code may not name an address itself: a copy built for another
    # game version would use it unchecked.
    for path in sorted((root/'probe/src/native_adapter/windows').glob('*.rs')):
        if path.name == 'tests.rs':
            continue
        code = '\n'.join(line.split('//')[0] for line in path.read_text(encoding='utf-8').splitlines())
        found = re.findall(r'\b0x[0-9a-f]{6,7}\b', code)
        assert not found, f'{path.name} names addresses outside the tables: {found}'
    assert json.loads(declaration(identity, 'GAME')) == profile['game_version']
    # The families the Rust tables switch on are exactly those the profile
    # reviewed (a profile without a list reviews every family).
    if 'families' in profile:
        assert enabled_families(identity) == set(profile['families']), \
            f'ENABLED {sorted(enabled_families(identity))} differs from the profile {profile["families"]}'
    verify_no_placeholders(profile, folder)
    if 'minimap' in profile:
        assert f'include_str!("../../../../tools/native_profiles/{profile["game_version"]}.json")' in identity
        # The read-only constants and the writable map-scale block (1.7.9-dev2).
        assert re.search(r'crate::minimap::native::plan\(\s*MINIMAP_PROFILE,\s*base,\s*'
                         r'constants_address,\s*scales_address,?\s*\)', adapter)
        assert 'minimap_plan.verify()' in adapter
        assert 'crate::minimap::content_rect(wide, left, custom)' in adapter
    if 'camera' in profile:
        # The version's table names the same two loads as the profile.
        expected = []
        for op in profile['camera']['margin_loads']:
            expected += [int(op['rva'], 16), *bytes.fromhex(op['bytes']),
                         int(op['data_rva'], 16), *bytes.fromhex(op['data_bytes'])]
        assert numbers(declaration(adapter, 'CAMERA_MARGIN_LOADS')) == expected, 'CAMERA_MARGIN_LOADS'
        assert 'crate::camera_margin::repoint(site, *bytes, block + 4 * i)' in adapter
        assert 'crate::camera_margin::values(false)' in adapter
        # The battlefield window's three loads (1.7.7-dev2), with the offset
        # of the mod's value each reads.
        expected = []
        for op in profile['camera']['battlefield_loads']:
            expected += [int(op['rva'], 16), *bytes.fromhex(op['bytes']),
                         int(op['data_rva'], 16), *bytes.fromhex(op['data_bytes']),
                         op['block_offset']]
        assert numbers(declaration(adapter, 'BATTLEFIELD_LOADS')) == expected, 'BATTLEFIELD_LOADS'
        assert 'crate::camera_margin::repoint_load(site, bytes, block + offset)' in adapter
        assert 'write_battlefield(block, false)' in adapter
        # The snap flag the camera family sets while following (1.7.2-dev8):
        # the update copies it at its start (movzx ebp, byte [rsi + d]), in
        # follow mode skips the easing when it is set (mov edx, [r14]; cmp
        # edx, 1; sete r8b; or bpl, r8b; jne) and writes it back at its end
        # (mov [rsi + d], cl).
        guards = profile['layout_anchors']
        snap = struct.pack('<I', numbers(declaration(adapter, 'VIEW_FOLLOW_SNAP'))[0])
        # The registers are the game's choice (ebp, r14 on 0.7.2; ebx, r13 on
        # 0.7.3): the shape and the field are checked.
        at = f'{struct.unpack("<I", snap)[0]:#x}'
        assert masked(bytes.fromhex(guards['VIEW_LAYOUT_FOLLOW_SNAP_READ']['bytes'])) == [f'movzx R, byte ptr [R + {at}]']
        assert guards['VIEW_LAYOUT_FOLLOW_SNAP_WRITE']['bytes'] == (bytes.fromhex('888e') + snap).hex()
        test = masked(bytes.fromhex(guards['VIEW_LAYOUT_FOLLOW_SNAP_TEST']['bytes']))
        # 0.8.0 Beta 1 keeps the mode in a register and branches twice to the
        # same place: free mode (1) or the snap flag skips the easing.
        old_shape = test[:4] == ['mov R, dword ptr [R]', 'cmp R, 1', 'sete R', 'or R, R'] and test[4].startswith('jne')
        new_shape = (test[0] == 'cmp R, 1' and test[1].startswith('je ') and test[2] == 'test R, R'
                     and test[3].startswith('jne ') and test[1].split()[1] == test[3].split()[1])
        assert old_shape or new_shape, test
    anchors = profile['anchors']
    assert json.loads(declaration(identity, 'EXPECTED_SHA')) == profile['executable_sha256']
    assert numbers(declaration(identity, 'PE_TIMESTAMP')) == [int(profile['timestamp'], 16)]
    assert numbers(declaration(identity, 'IMAGE_SIZE')) == [int(profile['size_of_image'], 16)]
    assert 'GUARDS.verify(base, families)' in adapter
    byte_names = {
        'WORKER_BYTES':('WORKER_SITE','WORKER_BYTES'), 'VIEW_BYTES':('VIEW_SITE','VIEW_BYTES'),
        'MOVE_BYTES':('MOVE_SITE','MOVE_BYTES'), 'INPUT_BYTES':('INPUT_SITE','INPUT_BYTES'),
        'ATTACK_BYTES':('ATTACK_SITE','ATTACK_BYTES'),
        'STEER_CALL':('STEER_SITE','STEER_BYTES'), 'AUTO_ATTACK_CALL':('AUTO_ATTACK_SITE','AUTO_ATTACK_BYTES'),
        'AIM_CORRECTION_CALL':('AIM_SITE','AIM_BYTES'),
        'WORKER_PROLOGUE':('WORKER_ORIGINAL','WORKER_PROLOGUE'),
        'VIEW_PROLOGUE':('VIEW_ORIGINAL','VIEW_PROLOGUE'), 'MOVE_PROLOGUE':('MOVE_ORIGINAL','MOVE_PROLOGUE'),
        'INPUT_PROLOGUE':('INPUT_ORIGINAL','INPUT_PROLOGUE'), 'STOP_PROLOGUE':('STOP_EVENT','STOP_PROLOGUE'),
        'ATTACK_PROLOGUE':('ATTACK_ORIGINAL','ATTACK_PROLOGUE'),
        'SHADER_PROLOGUE':('SHADER_ORIGINAL','SHADER_PROLOGUE'),
        'STEER_PROLOGUE':('STEER_ORIGINAL','STEER_PROLOGUE'),
        'DIRECT_STEP_PROLOGUE':('DIRECT_STEP','DIRECT_PROLOGUE'),
        'AIM_CORRECTION_PROLOGUE':('AIM_ORIGINAL','AIM_PROLOGUE'),
        'CANCEL_RECALL_PROLOGUE':('CANCEL_RECALL_EVENT','CANCEL_RECALL_PROLOGUE'),
        'GOLD_GETTER_BYTES':('GOLD_GETTER','GOLD_GETTER_BYTES'),
        'BUILD_LEN_BYTES':('BUILD_LEN_SITE','BUILD_LEN_BYTES'), 'BUILD_PTR_BYTES':('BUILD_PTR_SITE','BUILD_PTR_BYTES'),
        'SIGNAL_STEP_CALL':('SIGNAL_SITE','SIGNAL_BYTES'),
        'SIGNAL_BROADCAST_PROLOGUE':('SIGNAL_ORIGINAL','SIGNAL_PROLOGUE'),
    }
    # A profile may review only some hook families (its "families" list);
    # constants of the others are not compared.
    for name, (site, value) in byte_names.items():
        if name not in anchors:
            continue
        assert numbers(declaration(adapter, site)) == [int(anchors[name]['rva'], 16)], name
        assert bytes(numbers(declaration(adapter, value))).hex() == anchors[name]['bytes'], name
    # The per-champion cast rules (0.8.0 Beta 1): the call the mod replaces
    # and the rules' entry, as CAST_RULE names them; None where the profile
    # has no such anchors.
    cast_rule = declaration(adapter, 'CAST_RULE')
    if 'CAST_RULE_CALL' in anchors:
        call, entry = anchors['CAST_RULE_CALL'], anchors['CAST_RULE_PROLOGUE']
        assert int(call['target'], 16) == int(entry['rva'], 16), 'CAST_RULE'
        fields = cast_rule.split('kept')[0]
        assert numbers(fields) == [int(call['rva'], 16), *bytes.fromhex(call['bytes']),
                                   int(entry['rva'], 16), *bytes.fromhex(entry['bytes']), 0x20, 0x28], 'CAST_RULE'
    else:
        assert cast_rule.strip() == 'None', 'CAST_RULE'
    # The signal tables are checked when the version enables the family; the
    # hooks install them only then (windows/mod.rs `on(family::SIGNALS)`).
    if 'signals' in profile.get('families', ['signals']):
        verify_signal_fields(anchors, folder)
        verify_team_call(anchors, folder)
    # Further worker sends (0.6.5: a drain loop): the table's list and the
    # profile's WORKER_EXTRA_BYTES_<n> anchors name the same calls.
    extra = numbers(declaration(adapter, 'WORKER_EXTRA_SITES'))
    expected = []
    for name in sorted(n for n in anchors if n.startswith('WORKER_EXTRA_BYTES_')):
        a = anchors[name]
        assert int(a['target'], 16) == int(anchors['WORKER_PROLOGUE']['rva'], 16), name
        expected += [int(a['rva'], 16), *bytes.fromhex(a['bytes'])]
    assert extra == expected, 'WORKER_EXTRA_SITES'
    # In-place rewrites (0.6.5: the screen delay): each (rva, the game's 7
    # bytes, the mod's 7 bytes) matches a VIEW_DELAY_BYTES_<n> anchor.
    delay = numbers(declaration(adapter, 'VIEW_DELAY_SITES'))
    assert len(delay) % 15 == 0, 'VIEW_DELAY_SITES'
    rows = [delay[i:i + 15] for i in range(0, len(delay), 15)]
    names = sorted(n for n in anchors if n.startswith('VIEW_DELAY_BYTES_'))
    assert [r[:8] for r in rows] == [[int(anchors[n]['rva'], 16), *bytes.fromhex(anchors[n]['bytes'])] for n in names], 'VIEW_DELAY_SITES'
    for idx, slot in enumerate('QWR'):
        if f'SKILL_{slot}_CALL' not in anchors:
            continue
        a = anchors[f'SKILL_{slot}_CALL']
        assert numbers(declaration(adapter, 'SKILL_SITES'))[idx] == int(a['rva'], 16)
        assert numbers(declaration(adapter, 'SKILL_ORIGINALS'))[idx] == int(a['target'], 16)
        assert bytes(numbers(declaration(adapter, 'SKILL_BYTES'))[idx*5:(idx+1)*5]).hex() == a['bytes']
        assert bytes(numbers(declaration(adapter, 'SKILL_PROLOGUE'))).hex() == anchors[f'SKILL_{slot}_PROLOGUE']['bytes']
    pairs = {}
    for source, name in [(adapter,'AIM_WRITES'),(adapter,'SKILL_QUEUE_ANCHORS'),(items,'ITEM_ANCHORS'),(identity,'LAYOUT_BYTES')]:
        pairs.update(byte_pairs(declaration(source, name)))
    for name, a in (anchors | profile['layout_anchors']).items():
        if name.startswith(('ITEM_', 'ENTITY_', 'VISION_', 'VIEW_LAYOUT_')) or name in ('AIM_POINT_WRITE','AIM_DIRECTION_WRITE','GOLD_GETTER_PLAYER_CALL') or name.endswith('QUEUE_LAYOUT'):
            assert pairs[int(a['rva'],16)].hex() == a['bytes'], name
    pointers = numbers(declaration(identity, 'LAYOUT_POINTERS'))
    for a in profile['layout_anchors'].values():
        if 'pointer_target' in a:
            at = pointers.index(int(a['rva'],16))
            assert pointers[at+1] == int(a['pointer_target'],16)
    if 'tooltip_anchors' in profile:
        tooltip_bytes = byte_pairs(declaration(adapter, 'TOOLTIP_BYTES'))
        tooltip_pointers = numbers(declaration(adapter, 'TOOLTIP_POINTERS'))
        for name, a in profile['tooltip_anchors'].items():
            rva = int(a['rva'], 16)
            if 'bytes' in a:
                assert tooltip_bytes[rva].hex() == a['bytes'], name
            else:
                at = tooltip_pointers.index(rva)
                assert tooltip_pointers[at+1] == int(a['pointer_target'],16), name
        for constant, anchor in [('TOOLTIP_SHEET_GETTER','TOOLTIP_SHEET_GETTER_ENTRY'),
                                 ('TOOLTIP_INFO_LOOKUP','TOOLTIP_INFO_LOOKUP_ENTRY'),
                                 ('TOOLTIP_ARC_DROP','TOOLTIP_ARC_DROP_ENTRY')]:
            assert numbers(declaration(adapter,constant)) == [int(profile['tooltip_anchors'][anchor]['rva'],16)]
        assert numbers(declaration(adapter,'TOOLTIP_DESCRIPTION_SLOTS')) == [0xe0,0xe8,0xf0]
        # Item effect text (1.5.0-dev29): the panel's getter, list builder and
        # list drop, the key/text slots, and every reviewed item table with
        # its key and text methods guarded.
        tips = profile['tooltip_anchors']
        if 'TOOLTIP_ITEM_SHEET_GETTER_ENTRY' in tips:
            for constant, anchor in [('TOOLTIP_ITEM_SHEET_GETTER','TOOLTIP_ITEM_SHEET_GETTER_ENTRY'),
                                     ('TOOLTIP_ITEM_LIST','TOOLTIP_ITEM_LIST_ENTRY'),
                                     ('TOOLTIP_ITEM_LIST_DROP','TOOLTIP_ITEM_LIST_DROP_ENTRY')]:
                assert numbers(declaration(adapter,constant)) == [int(tips[anchor]['rva'],16)], constant
            key_slot = numbers(declaration(adapter,'TOOLTIP_ITEM_KEY_SLOT'))
            text_slot = numbers(declaration(adapter,'TOOLTIP_ITEM_TEXT_SLOT'))
            assert key_slot == [0x58] and text_slot == [0x90]
            assert tips['TOOLTIP_ITEM_TEXT_CALL']['bytes'].endswith('90000000'), 'item text slot'
            tables = numbers(declaration(adapter,'TOOLTIP_ITEM_TABLES'))
            assert tables and len(set(tables)) == len(tables)
            for table in tables:
                for slot, what in ((0x58,'KEY'),(0x90,'TEXT')):
                    anchor = tips[f'TOOLTIP_ITEM_{table:X}_{what}_POINTER']
                    assert int(anchor['rva'],16) == table+slot, f'item table {table:#x}'
        layouts = numbers(declaration(adapter,'TOOLTIP_TABLE_LAYOUTS'))
        for n in range(0,len(layouts),3):
            table,size,alignment = layouts[n:n+3]
            assert tooltip_bytes[table+8] == struct.pack('<QQ',size,alignment)
    for name, anchor in [('COMBINE','PREVIEW_COMBINE_APPLY'),('RANGE','PREVIEW_RANGE_APPLY'),
                         ('LINEAR','PREVIEW_LINEAR_APPLY'),('WHIP_LINE','PREVIEW_CHANNEL_LINE_APPLY')]:
        if anchor not in anchors:
            continue
        assert numbers(declaration(preview,name)) == [int(anchors[anchor]['rva'],16)]


def verify_outline_setters(profile, image):
    """The outline's shader parameter setters are the functions the unit
    renderer calls (docs/version-migration.md: their siblings differ only in
    stack layout). 1.7.5-dev6 shipped them 1 and 3 bytes into the right
    functions, with prologue bytes read from those wrong places: the hook
    stepped aside in game. Both must be function starts the renderer calls."""
    adapter = adapter_source(profile)
    renderer = numbers(declaration(adapter, 'OUTLINE_ORIGINAL'))[0]
    called = set()
    for i in image.decoded(image.enclosing(renderer)):
        if i.mnemonic == 'call' and re.fullmatch(r'0x[0-9a-f]+', i.op_str):
            called.add(int(i.op_str, 16) - image.base)
    for name in ('OUTLINE_FLOAT_PARAM', 'OUTLINE_COLOR_PARAM'):
        setter = numbers(declaration(adapter, name))[0]
        assert setter in called, f'{name} {setter:#x} is not called by the unit renderer {renderer:#x}'
        assert image.enclosing(setter)[0] == setter, f'{name} {setter:#x} is not a function start'


def verify_outline_scale(profile, image):
    """The unit view's draw scale (`shared_renderer`): the entity renderer
    reads VIEW_DRAW_SCALE at OUTLINE_SCALE_SITE, shortly after it calls the
    unit renderer, off the register that held the view in that call."""
    adapter = adapter_source(profile)
    site = numbers(declaration(adapter, 'OUTLINE_SCALE_SITE'))[0]
    code = bytes(numbers(declaration(adapter, 'OUTLINE_SCALE_BYTES')))
    field = numbers(declaration(adapter, 'VIEW_DRAW_SCALE'))[0]
    assert image.pe.get_data(site, len(code)) == code, 'OUTLINE_SCALE_BYTES'
    read = next(image.cs.disasm(code, image.base + site))
    match = re.fullmatch(r'xmm\d+, dword ptr \[(\w+) \+ (0x[0-9a-f]+)\]', read.op_str)
    assert read.mnemonic == 'movss' and match and int(match[2], 16) == field, read.op_str
    sites = numbers(declaration(adapter, 'OUTLINE_SITES'))[::6]
    start = image.enclosing(site)[0]
    calls = [s for s in sites if image.enclosing(s)[0] == start and 0 < site - s < 0x100]
    assert len(calls) == 1, calls
    body = image.pe.get_data(calls[0] - 0x20, 0x20)
    views = [i.op_str for offset in range(8) for i in image.cs.disasm(body[offset:], image.base)
             if i.op_str.startswith('rdx, ')]
    assert f'rdx, {match[1]}' in views, views


def verify_play_fields(profile, image):
    """The play watch's team plan offsets (read only), each by a store the
    game makes: the commit writes {Assemble, with battle} at the record's
    phase (3 bytes before its None byte); the direct hunt writes the arrival,
    the deadline and the quorum 3 by monster; body 1 writes a stop's code 8
    bytes on, 1 to 5."""
    signals = (tables_folder(profile)/'signals.rs').read_text(encoding='utf-8')
    if declaration(signals, 'TEAM_CALL').strip() == 'None':
        return
    def value(name):
        return numbers(declaration(signals, name))[0]
    def lines(function):
        start, end = image.enclosing(value(function))
        return [f'{i.mnemonic} {i.op_str}' for i in
                image.cs.disasm(image.pe.get_data(start, end - start), image.base + start)]
    phase = value('CALL_RECORD_PHASE')
    assert phase == value('CALL_RECORD_NONE') - 3
    pattern = rf'mov dword ptr \[\w+ \+ \w+ \+ {phase:#x}\], 0x102'
    assert any(re.fullmatch(pattern, line) for line in lines('CALL_COMMIT')), pattern
    hunt = lines('CALL_HUNT')
    # The team plan off rcx up to 0.7.4, off rsi on 0.8.0.
    for name in ('CALL_ARRIVE', 'CALL_DEADLINE'):
        pattern = rf'mov qword ptr \[(rcx|rsi) \+ rdx\*8 \+ {value(name):#x}\], \w+'
        assert sum(bool(re.fullmatch(pattern, line)) for line in hunt) == 1, name
    quorum = rf'mov qword ptr \[(rcx|rsi) \+ rdx\*8 \+ {value("CALL_ARRIVE") + 0x10:#x}\], 3'
    dpt = f'cmp qword ptr [rsi + rdx*8 + {value("CALL_PRED_DPT"):#x}], 0'
    assert dpt in lines('CALL_COMMIT'), dpt
    assert any(re.fullmatch(quorum, line) for line in hunt), quorum
    # The stop codes, in body 1: five stores of one function.
    store = rb'\xc6\x84.' + re.escape(struct.pack('<I', value('CALL_STOP') + 8)) + rb'([\x01-\x05])'
    start = value('CALL_HUNT') & ~0xffff
    code = image.pe.get_data(start, 0x40000)
    found = [(start + m.start(), m[1][0]) for m in re.finditer(store, code, re.S)]
    assert sorted(c for _, c in found) == [1, 2, 3, 4, 5], found
    body = {image.enclosing(at)[0] for at, _ in found}
    assert body == {image.enclosing(value('CALL_HOLD_SITE'))[0]}, found


def verify_startup_bytes(profile, image):
    """Every (address, expected bytes) pair the hooks check when they install
    (`entries` in windows/mod.rs) holds in this executable. 1.7.5-dev7 gave
    the outline's float setter the colour setter's prologue (equal on 0.7.2,
    not on 0.7.3), and the outline stepped aside in game."""
    adapter = adapter_source(profile)
    hooks = (ROOT / 'probe/src/native_adapter/windows/mod.rs').read_text(encoding='utf-8')
    block = hooks[hooks.index('let entries = ['):]
    block = block[:block.index('];')]
    # Each entry is (family::F, (NAME, EXPECTED.as_slice())); the hooks check
    # only the families the version enables (0.8.0 Beta 1 one stage at a
    # time), and so does this.
    families = set(profile.get('families', [])) or None
    entries = re.findall(r'family::([A-Z]+),\s*\(\s*([A-Z_]+)(?:\[(\d)\])?,\s*([A-Z_]+)\.as_slice\(\)\s*\)', block)
    entries += [(m[0], 'SKILL_QUEUE_ANCHORS', m[1], None)
                for m in re.findall(r'family::([A-Z]+), SKILL_QUEUE_ANCHORS\[(\d)\]', block)]
    assert len(entries) >= 20, entries
    pairs = [(name, index, expected) for family_name, name, index, expected in entries
             if families is None or family_name.lower() in families or
             (family_name == 'STEERING' and 'movement' in families)]
    for name, index, expected_name in pairs:
        if expected_name is None:
            continue  # the skill queue anchors are checked with the guards
        rva = numbers(declaration(adapter, name))[int(index or 0)]
        expected = bytes(numbers(declaration(adapter, expected_name)))
        if rva == 0:
            continue  # a version without that function (CANCEL_RECALL_EVENT)
        assert image.pe.get_data(rva, len(expected)) == expected, f'{expected_name} differs at {name} {rva:#x}'


def verify(profile_path, executable=DEFAULT_EXE, check_sources=True):
    profile = json.loads(Path(profile_path).read_text())
    if profile.get('schema') != 1 or profile.get('reviewed') is not True:
        raise ValueError('Profile is not explicitly reviewed')
    if hashlib.sha256(Path(executable).read_bytes()).hexdigest() != profile['executable_sha256']:
        raise ValueError('Executable fingerprint differs; profile verification refused')
    image = Image(Path(executable))
    assert image.identity()['timestamp'] == profile['timestamp']
    assert image.identity()['size_of_image'] == profile['size_of_image']
    for name, a in (profile['anchors'] | profile['layout_anchors'] | profile.get('tooltip_anchors', {})).items():
        rva = int(a['rva'], 16)
        if 'bytes' in a:
            value = bytes.fromhex(a['bytes'])
            assert image.pe.get_data(rva,len(value)) == value, name
            if 'target' in a:
                assert value[0] in (0xe8,0xe9) and len(value) == 5, name
                assert rva+5+struct.unpack_from('<i',value,1)[0] == int(a['target'],16), name
        else:
            target = int.from_bytes(image.pe.get_data(rva,8),'little')-image.base
            assert target == int(a['pointer_target'],16), name
    if 'minimap' in profile:
        map_profile=profile['minimap']
        assert map_profile['reviewed'] is True
        assert map_profile['map_size']==352 and map_profile['padding']==4
        seen=set()
        for op in map_profile['operands']:
            rva=int(op['rva'],16)
            assert rva not in seen,op['name']
            seen.add(rva)
            value=bytes.fromhex(op['bytes'])
            assert image.pe.get_data(rva,len(value))==value,op['name']
            ins=list(image.cs.disasm(value,image.base+rva))
            assert len(ins)==1 and ins[0].size==len(value),op['name']
            ins=ins[0]
            offset=op['offset']
            assert 0<=offset<=len(value)-4,op['name']
            if op['kind']=='rip_f32x4':
                # RIP addressing always uses disp32, including UNPCKLPD with
                # 0x66. Capstone reports disp_size=2 for that prefixed opcode.
                from capstone.x86 import X86_OP_MEM, X86_REG_RIP
                assert ins.disp_offset==offset and offset+4==len(value),op['name']
                assert any(o.type==X86_OP_MEM and o.mem.base==X86_REG_RIP for o in ins.operands),op['name']
                target=rva+len(value)+struct.unpack_from('<i',value,offset)[0]
                assert target==int(op['data_rva'],16),op['name']
                data=bytes.fromhex(op['data_bytes'])
                assert len(data) in (4,8,16),op['name']
                assert image.pe.get_data(target,len(data))==data,op['name']
                assert len(op['values'])==4 and all(abs(v)<4096 for v in op['values']),op['name']
            else:
                assert op['kind']=='immediate' and len(bytes.fromhex(op['value']))==4,op['name']
                assert ins.imm_offset<=offset and offset+4<=ins.imm_offset+ins.imm_size,op['name']
    if 'camera' in profile:
        # The camera update's map margin loads (1.7.2-dev4): each an 8-byte
        # RIP-relative movss with its disp32 at +4, reading the game's float.
        from capstone.x86 import X86_OP_MEM, X86_REG_RIP
        cam = profile['camera']
        assert cam['reviewed'] is True
        assert [op['name'] for op in cam['margin_loads']] == ['margin_normal', 'margin_full_width']
        for op in cam['margin_loads']:
            rva = int(op['rva'], 16)
            value = bytes.fromhex(op['bytes'])
            assert len(value) == 8 and op['offset'] == 4, op['name']
            assert image.pe.get_data(rva, 8) == value, op['name']
            ins = list(image.cs.disasm(value, image.base + rva))
            assert len(ins) == 1 and ins[0].size == 8 and ins[0].mnemonic == 'movss', op['name']
            assert ins[0].disp_offset == 4, op['name']
            assert any(o.type == X86_OP_MEM and o.mem.base == X86_REG_RIP for o in ins[0].operands), op['name']
            target = rva + 8 + struct.unpack_from('<i', value, 4)[0]
            assert target == int(op['data_rva'], 16), op['name']
            data = bytes.fromhex(op['data_bytes'])
            assert len(data) == 4 and image.pe.get_data(target, 4) == data, op['name']
            assert struct.unpack('<f', data)[0] == op['game_value'], op['name']
        # The battlefield window's loads (1.7.7-dev2): the clamp's 9-byte
        # pand reads the size as a 16-byte operand; the renderer's two 8-byte
        # movsd read the size and the top. Each a RIP-relative load whose
        # disp32 ends the instruction, reading the game's two floats. That no
        # other instruction reads those constants was checked by hand for
        # 0.7.3 and 0.7.4 (docs/migration-0.7.4.md); re-check on a new version.
        assert [op['name'] for op in cam['battlefield_loads']] == ['size_clamp', 'size_render', 'top_render']
        # 0.8.0 Beta 1 clamps in xmm2 (8 bytes, no REX prefix; 0.7.x xmm8, 9).
        mnemonic = {'size_clamp': ('pand', (8, 9), 0), 'size_render': ('movsd', (8,), 0), 'top_render': ('movsd', (8,), 16)}
        for op in cam['battlefield_loads']:
            rva = int(op['rva'], 16)
            value = bytes.fromhex(op['bytes'])
            name, sizes, block = mnemonic[op['name']]
            size = len(value)
            assert size in sizes and op['offset'] == size - 4, op['name']
            assert op['block_offset'] == block, op['name']
            assert image.pe.get_data(rva, size) == value, op['name']
            ins = list(image.cs.disasm(value, image.base + rva))
            assert len(ins) == 1 and ins[0].size == size and ins[0].mnemonic == name, op['name']
            assert ins[0].disp_offset == size - 4, op['name']
            assert any(o.type == X86_OP_MEM and o.mem.base == X86_REG_RIP for o in ins[0].operands), op['name']
            target = rva + size + struct.unpack_from('<i', value, size - 4)[0]
            assert target == int(op['data_rva'], 16), op['name']
            data = bytes.fromhex(op['data_bytes'])
            assert len(data) == 8 and image.pe.get_data(target, 8) == data, op['name']
            assert list(struct.unpack('<2f', data)) == op['game_value'], op['name']
            if name == 'pand':
                # The 16-byte operand: the size, then zeros.
                assert target % 16 == 0 and image.pe.get_data(target + 8, 8) == bytes(8), op['name']
        assert cam['battlefield_loads'][0]['data_rva'] == cam['battlefield_loads'][1]['data_rva']
    if 'STATS_SITE_0' in profile['anchors']:
        import verify_stat_sites
        verify_stat_sites.verify(profile, image, tables_folder(profile))
    if check_sources and 'outline' in profile.get('families', ['outline']):
        verify_outline_setters(profile, image)
        verify_outline_scale(profile, image)
    if check_sources and 'signals' in profile.get('families', ['signals']):
        verify_play_fields(profile, image)
    if check_sources:
        verify_startup_bytes(profile, image)
    if check_sources:
        verify_sources(profile)
    return profile


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--profile', type=Path, default=ROOT/'tools/native_profiles/0.7.2.json')
    parser.add_argument('--executable', type=Path, default=DEFAULT_EXE)
    args = parser.parse_args()
    p = verify(args.profile, args.executable)
    print(f"Verified game {p['game_version']} (families: {', '.join(p.get('families', ['all']))}): "
          f"exact identity, {len(p['anchors'])} anchors, "
          f"{len(p['layout_anchors'])} layout guards, {len(p.get('tooltip_anchors', {}))} tooltip guards, "
          "call targets, pointers and Rust constants.")
