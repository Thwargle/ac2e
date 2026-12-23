"""Recover armor enchantment frequencies and paired spellcraft observations.

Run with the extracted packet directory, patched Icefire, Legions and stock
7230 directories. Output files contain aggregate counts and DAT identifiers.
"""
import argparse
import collections
import json
import struct
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from import_loot_tables import Archive, item_signature
from import_skill_effects import objects, struct_fields, value_rows


# Patched suffix string table, stock singleton, patched singleton, display name.
# Equilibrium uses an indirect 6F reference instead of a 70 singleton.
SKILLS = [
    (0x12e0, 0x237a, 0x20bc, 'Strong Posture'),
    (0x12d8, 0x237c, 0x20be, 'Draw Energy'),
    (0x12d1, 0x237d, 0x20bf, 'Brutish Bolster'),
    (0x12e1, 0x2385, 0x20c7, 'Thaumaturge'),
    (0x12fa, 0x2392, 0x2108, 'Scheme'),
    (0x1312, 0x26ea, 0x2142, 'Burning'),
    (0x1369, 0x26f0, 0x21bb, 'Seething'),
    (0x1372, 0x26f2, 0x21e4, 'Walloping'),
    (0x138e, 0x26f6, 0x221f, 'Harming'),
    (0x132e, 0x2718, 0x2160, 'Insulting'),
    (0x1330, 0x2753, 0x2174, 'Mending'),
    (0x1379, 0x28c3, 0x222a, 'Avert Eyes'),
    (0x137d, 0x28c6, 0x222d, 'Blood Tithe'),
    (0x138d, 0x28cb, 0x2233, 'The Growl'),
    (0x130d, 0x2931, 0x2156, 'Begrudger'),
    (0x2dfb, 0x4394, 0x2785, 'Equilibrium'),
]
TABLES = {
    0x2500088D: 0x979,
    0x25001281: 0x2365,
    0x25000891: 0x97D,
    0x2500088F: 0x97B,
    0x25000890: 0x97C,
    **{0x25000000 | table: code for table, code, _, _ in SKILLS},
}


def modifiers(dat, code, patched_table=None):
    indirect = code in (0x4394, 0x2785)
    did = (0x6f000000 if indirect else 0x70000000) | code
    raw, graph = objects(dat.read(did))
    if patched_table:
        assert 0x25000000 | patched_table in raw
    sources = [did]
    if indirect:
        sources = [x for x in raw if x >> 24 == 0x6f and x != did]
        assert len(sources) == 2
    rows = []
    for ref in sources:
        data, graph = objects(dat.read(ref))
        words = list(data)
        for _, offset in graph:
            if words[offset+2] == 0x1b8d0000:
                words[offset+2] = 0x31ed0000
        for _, offset in graph:
            if words[offset+2] & 0xffff or words[offset+3] != 39:
                continue
            fields = struct_fields(words, offset)
            assert fields[3] == 6
            start = graph[fields[30]][1]
            assert words[start+2:start+4] == [0xffff000a, 1]
            stat = words[start+4]
            assert stat in (0x40127, 0x40128) or stat >> 16 == 0x80
            (lo, a), (hi, b) = value_rows(words, graph, fields[36])
            assert all(x.is_integer() for x in (lo, a, hi, b)) and hi > lo
            rows.append([stat, int(lo), int(a), int(hi), int(b)])
    assert 2 <= len(rows) <= 3, hex(did)
    return rows


def category(dat, code):
    # The nested type-6 modifiers have zero here. The parent effect carries
    # the category even when its two curves live in separate definitions.
    base = 0x6f000000 if code in (0x4394, 0x2785) else 0x70000000
    raw, nodes = objects(dat.read(base | code))
    root = struct_fields(raw, nodes[0][1])
    assert len(root) == 36 and root[34] > 0
    return root[34]


def check_skills(ice, legions, stock):
    result = {}
    for table, code, patched, name in SKILLS:
        rows = modifiers(ice, patched, table)
        assert rows == modifiers(stock, code) == modifiers(legions, code), name
        group = category(ice, patched)
        assert group == category(stock, code) == category(legions, code), name
        result[code] = dict(name=name, category=group, modifiers=rows)
    return result


def run(path):
    # Keep the original key local to one recording. Different recordings can
    # reuse instance IDs. Only aggregate observations leave the scanner.
    from capture_packets import reassemble
    from recover_order_cache_rolls import panel

    creates, opened, records = {}, set(), {}
    for message in reassemble(path.read_bytes(), collections.Counter()):
        data = message.data
        if len(data) < 8:
            continue
        op, fn = struct.unpack_from('<II', data)
        if op != 0x10058 and fn not in (0x820A0009, 0x820E005D):
            continue
        words = struct.unpack_from('<%dI' % (len(data) // 4), data)
        if op == 0x10058 and len(words) > 16:
            did = next((d for d in words[15:28] if d >> 24 == 0x47), None)
            if did:
                # Nested names can start with a blank substitution.
                suffixes = {words[j+1] for j in range(15, len(words)-1)
                            if words[j] == 0x5a43338d and words[j+1] >> 24 == 0x25}
                creates.setdefault(words[1:3], (did, tuple(sorted(suffixes))))
        elif fn == 0x820E005D and len(words) > 19 and words[19] <= 100:
            end = 20 + 2 * words[19]
            if end <= len(words):
                opened.update(words[i:i + 2] for i in range(20, end, 2))
        elif fn == 0x820A0009 and words[11:13] in creates:
            info = panel(words + (0, 0, 0, 0))
            if 'armor' in info:
                records.setdefault(words[11:13], (info, set(words) & TABLES.keys()))
    return [(creates[k], records.get(k)) for k in opened & creates.keys()]


def slot(portal, did):
    try:
        mask, _, _, preferred, category = item_signature(portal, did)
        if mask in (1, 2, 4, 8, 16, 32) and preferred == mask and category == 4:
            return mask
    except (ValueError, AssertionError, KeyError):
        pass


def recover(paths, ice):
    weights, ranks = collections.Counter(), collections.Counter()
    slots = {}
    with ProcessPoolExecutor(max_workers=4) as executor:
        for batch in executor.map(run, paths):
            for (did, suffixes), exam in batch:
                if did not in slots:
                    slots[did] = slot(ice, did)
                if not slots[did]:
                    continue
                assert len(suffixes) <= 1, (did, suffixes)
                effect = TABLES[suffixes[0]] if suffixes else 0
                weights[slots[did], effect] += 1
                if exam:
                    info, magic = exam
                    assert magic == set(suffixes)
                    free = info.get('slots', 0)
                    assert free <= 1 and info.get('minimum', 1) >= 1
                    band = min((info.get('minimum', 1) - 1) // 10, 4)
                    ranks[band, effect, info['spellcraft'] if effect else 0, free] += 1
    return weights, ranks


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('captures', 'icefire', 'legions', 'stock', 'output'):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    ice, legions, stock = [Archive(d / 'portal.dat') for d in
                           (args.icefire, args.legions, args.stock)]
    skills = check_skills(ice, legions, stock)
    paths = sorted(args.captures.rglob('*.pcap'), key=lambda p: -p.stat().st_size)
    weights, ranks = recover(paths, ice)
    if not weights or not ranks:
        raise SystemExit('Missing packet samples.')
    args.output.mkdir(exist_ok=True)
    for name, counts in [('armor-magic.tsv', ranks), ('armor-weights.tsv', weights)]:
        with (args.output / name).open('w', newline='\n') as out:
            for key, count in sorted(counts.items()):
                print(*key, count, sep='\t', file=out)
    (args.output / 'armor-skills.json').write_text(
        json.dumps(skills, indent=2) + '\n', encoding='utf8', newline='\n')
    print(len(paths), 'recordings,', sum(weights.values()), 'items,',
          sum(ranks.values()), 'panels,', len(skills), 'compound effects')
