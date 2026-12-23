"""Rebuild stacking metadata for AC2E's two server profiles and check Icefire aliases."""
import argparse
import re
from pathlib import Path

from ac2_dat import Dat
from import_skill_effects import LIST, NODE, floating, list_items, objects, skill, struct_fields


# Effect.7e returns zero without either high flag, otherwise evaluates
# field 28 at the grant rank. Fail closed on any non-constant priority.
def priority(archive, did):
    words, graph = objects(archive.read(did))
    f = struct_fields(words, graph[0][1])
    category = f[34]
    assert category > 0 and category < 65536
    if not (f[8] & 6):
        return category, 0
    node, off = graph[f[28]]
    assert node == NODE and words[off+2] == LIST
    index, = list_items(words, off)
    node, off = graph[index]
    assert node == NODE and words[off+2] in (0x31ed0000, 0x1b8d0000)
    assert words[off+3] == 2 and words[off+5] == 0
    value = floating(words[off+4])
    assert value.is_integer() and 0 < value < 256
    return category, int(value)


def buffs(directory):
    for row in (directory / 'skill-effects.tsv').read_text().splitlines():
        if row.startswith('#') or '\t' not in row:
            continue
        fields = row.split('\t')
        for n, value in enumerate(fields[-1].split(';')):
            if value == '-':
                continue
            p = value.split('/')
            if p[6] == '-' or not re.search(r'(?:^|\|)(?:3010[67]|40125|40262|80000[1278cd])@', p[8]):
                continue
            yield int(fields[0], 16), int(fields[1], 16), n, int(p[1], 16)


def mapping(archive):
    w, g = objects(archive.read(0x700016e2))
    k = g[1][1]
    return {w[k+4+2*i]: w[g[w[k+5+2*i]][1]+1] for i in range(w[k+3] & 65535)}


CONTENT = Path(__file__).resolve().parents[1] / 'content'


def auras(stock, ice, legions):
    # Player aura, not the pet variants (400 squared range). Only include
    # skill paths with a resolved regeneration or combat effect in AC2E.
    tables = [(dat, mapping(dat), profile) for dat, profile in
              [(legions, 'legions'), (stock, '7230'), (ice, '7230')]]
    rows = {}
    for key, _, _, _ in buffs(CONTENT):
        if key in rows:
            continue
        paths = []
        for dat, index, profile in tables:
            record = index[key]
            spell = skill(dat, record, profile=profile)
            if spell['kind'] != 0x61 or not spell['effects']:
                break
            (side, parent), *children = spell['effects']
            w, g = objects(dat.read(parent['record']))
            fields = struct_fields(w, g[0][1])
            if w[g[0][1]+2] >> 16 != (0x1b11 if dat is ice else 0x36d2):
                break
            assert side == 'self' and fields[35] == 300**2 and fields[37] == 1
            assert children
            for target, child in children:
                assert target == 'self'
                cw, cg = objects(dat.read(child['record']))
                duration = struct_fields(cw, cg[0][1])[0]
                row, = list_items(cw, cg[duration][1])
                _, at = cg[row]
                assert cw[at+2] in (0x31ed0000, 0x1b8d0000)
                assert cw[at+3] == 2 and floating(cw[at+4]) == 180 and cw[at+5] == 0
            paths.append((record, parent['record'], tuple(e['record'] for _, e in children)))
        if paths:
            assert len(paths) == 3 and paths[0] == paths[1]
            base, _, patched = paths
            assert len(base[2]) == len(patched[2])
            rows[key] = (base[0], base[1], patched[0], patched[1], *base[2])
    return '# Skill, source skill DID, aura DID, Icefire source, Icefire aura, child DIDs\n' + ''.join(
        f'{key:x}\t' + '\t'.join(f'{v:08x}' for v in values) + '\n' for key, values in sorted(rows.items()))


def catalog(stock, ice, legions):
    rows = {}
    wire = {}
    aliases = mapping(ice)
    for dat, directory, ward in [(legions, CONTENT, 0x6f00025c), (stock, CONTENT / '7230', 0x6f001dfa)]:
        for key, record, index, did in buffs(directory):
            value = priority(dat, did)
            if rows.setdefault(did, value) != value:
                raise ValueError(f'Profile priority mismatch for {did:08x}')
            if dat is stock:
                # Patched 6f and 70 IDs can both designate unrelated spells.
                # Follow the skill's own effect list in each archive.
                base = skill(stock, record, profile='7230')
                mirror = skill(ice, aliases[key], profile='7230')
                assert base['skill'] == mirror['skill'] == key
                side, effect = base['effects'][index]
                other_side, other = mirror['effects'][index]
                assert effect['record'] == did and side == other_side
                assert priority(ice, other['record']) == value
                if wire.setdefault(did, other['record']) != other['record']:
                    raise ValueError(f'Ambiguous Icefire alias for {did:08x}')
        # AC2E chooses the client's quest DID before scheduling the boon.
        assert priority(ice if dat is stock else dat, ward) == (21, 0)
        assert priority(dat, 0x70000a1c) == priority(ice, 0x70000a1c) == (23, 1)
        rows[ward] = (21, 0)
        rows[0x70000a1c] = (23, 1)
    # 5002 belongs to a single piece. Thickness is remapped in Icefire.
    for code in (0x979, 0x2365, 0x97d, 0x97b, 0x97c):
        for dat in (stock, ice, legions):
            local = 0x202a if dat is ice and code == 0x2365 else code
            assert priority(dat, 0x70000000 | local) == (5002, 1)
    # Combat rank ties can use a shared first comparator only while all
    # parent compounds have equal priority. Children contain the stat curves.
    from recover_armor_magic import SKILLS
    for _, original, patched, name in SKILLS:
        for dat, code in [(legions, original), (stock, original), (ice, patched)]:
            base = 0x6f000000 if code in (0x4394, 0x2785) else 0x70000000
            assert priority(dat, base | code)[1] == 1, name
    return '# Effect DID, category, priority, Icefire DID. Generated by import_buff_priority.py\n' + ''.join(
        f'{did:08x}\t{category}\t{power}\t{wire.get(did, did):08x}\n' for did, (category, power) in sorted(rows.items()))


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Validation requires Python assertions')
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('stock', 'icefire', 'legions'):
        parser.add_argument(name, type=Path, help='Path to portal.dat')
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    with Dat(args.stock) as stock, Dat(args.icefire) as ice, Dat(args.legions) as legions:
        data = catalog(stock, ice, legions)
        aura_rows = auras(stock, ice, legions)
    path = CONTENT / 'buff-auras.tsv'
    if args.write:
        path.write_text(aura_rows, encoding='ascii', newline='\n')
    assert path.read_text(encoding='ascii') == aura_rows
    print('PASS', aura_rows.count('\n') - 1, 'player aura paths on all three profiles')
    path = CONTENT / 'buff-priority.tsv'
    if args.write:
        path.write_text(data, encoding='ascii', newline='\n')
    assert path.read_text(encoding='ascii') == data
    print('PASS', data.count('\n') - 1, 'buff priorities, checked stock, Icefire and Legions')
