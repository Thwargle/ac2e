"""Compare an AC2RadarAudit TSV with the installed InqRadarLook dispatch table.

The baseline is a level-one viewer with no relationship or live overrides.
The two columns of offsets refer to WLib code in Legions and Icefire respectively.
They are independent of the C++ package hierarchy used for runtime lookup.
"""
import argparse
import csv
import sys
from pathlib import Path

from population_probe import Archive, Reader, entity

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'AC2E/emulator/tools'))
from wsl_function import Resolver, wlib_sections

# Legions, Icefire, filter bit, glyph, RGB (None means relative monster level).
LOOKS = [
    (0x088fb4, 0x08c7d0, 0, 11, 0xffffff),
    (0x041a60, 0x04299c, 4, 2, 0xffffff),
    (0x09758c, 0x09aeb4, 32, 1, 0xffffff),
    (0x09b628, 0x09efc8, 32, 1, 0xffffff),
    (0x099f24, 0x09d8c4, 32, 1, 0xffffff),
    (0x2a6138, 0x2b03b4, 32, 1, 0xff66ff),
    (0x09f974, 0x0a3314, 8, 5, 0xbf44ff),
    (0x0a05f0, 0x0a3f90, 8, 5, 0xbf44ff),
    (0x2bfbd8, 0x2c9e24, 8, 7, 0xbf44ff),
    (0x09eddc, 0x0a277c, 16, 6, 0x0066ff),
    (0x096fd8, 0x09a900, 16, 6, 0x0066ff),
    (0x34bb40, 0x35623c, 2, 7, 0xffff00),
    (0x349d58, 0x354454, 2, 7, 0xffff00),
    (0x34a6c8, 0x354dc4, 2, 7, 0xffff00),
    (0x349414, 0x353b10, 2, 7, 0xffff00),
    (0x34b23c, 0x355938, 2, 7, 0xffff00),
    (None,     0x347224, 2, 1, 0xffffff),
    (0x338900, 0x342c14, 1, 4, None),
    (0x33bd78, 0x3460a8, 1, 4, None),
    (0x339e38, 0x34414c, 1, 4, None),
    (0x3376c8, 0x3419dc, 1, 4, 0xffffff),
    (0x33a538, 0x34484c, 1, 4, 0x0000bf),
]


def templates(portal):
    r = Reader(portal.read(0x34000000))
    r.take(12)
    for _ in range(r.word()):
        r.word()
        r.string()
    types = {}
    for _ in range(r.word() & 65535):
        key = r.word()
        types[key] = r.word()
        r.take(16)
    result = {}
    for did, addr, size, _ in portal.entries():
        if did >> 24 == 0x47:
            r = Reader(portal.chain(addr, size))
            try:
                record = entity(r, types)
            except KeyError:
                # Older Legions NPCs encode AI_NPCTable as a 32-bit index.
                if did not in (0x470007e4, 0x470012b1, 0x470017dc, 0x47001829, 0x47001eb8):
                    raise
                r.pos = 0
                record = entity(r, {**types, 0x41000189: 1, 0x410001a9: 1, 0x41000172: 1})
            if r.pos != size:
                raise ValueError(f'Unparsed data at {did:08X}')
            props = {int(k.split(':')[1], 16): v for k, v in record.get('properties', {}).items()}
            result[did] = record['data'], props
    return result


def expected(did, records, resolver, looks):
    values = {}
    seen = set()
    while did in records:
        if did in seen:
            raise ValueError(f'Cyclic entity {did:08X}')
        seen.add(did)
        did, fields = records[did]
        values = {**fields, **values}
    # Visual assets and non-world classes have no radar method slot.
    offset = 0
    if 0 < did < len(resolver.packages):
        table = resolver.packages[did]
        if (table < len(resolver.tables) and len(resolver.tables[table]) > 454
                and resolver.tables[table][454] != 0xffffffff):
            offset = resolver.offset(0xb400c4, did)
    category, glyph, rgb = looks[offset]
    level = values.get(0x41000173, 1)
    group = int(bool(values.get(0x4100020d)))
    selectable = int(bool(values.get(0x410000c8, 1)))
    shape = 0x40000000 | glyph
    if category != 4 and offset != 0x347224:
        shape = values.get(0x41000292, shape)
    if rgb is None:
        rgb = ((0xffa300, 0xff0000), (0xbf6300, 0xbf0000))[group][level > 1]
    argb = 0xff000000 | rgb
    if 0x410002bb in values:
        argb = int.from_bytes(bytes.fromhex(values[0x410002bb])[:4], 'little')
    return category, shape, argb, selectable, level, group


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    parser.add_argument('report', type=Path)
    args = parser.parse_args()
    portal = Archive(args.directory / 'portal.dat')
    try:
        resolver = Resolver(wlib_sections(portal.read(0x56000005)))
        records = templates(portal)
    finally:
        portal.file.close()
    index = (0x41a60, 0x4299c).index(resolver.offset(0xb400c4, 6820))
    looks = {row[index]: row[2:] for row in LOOKS if row[index] is not None}
    looks[0] = (0, 11, 0xffffff)
    actual = {}
    with args.report.open(encoding='utf-8-sig', newline='') as report:
        for row in csv.DictReader(report, delimiter='\t'):
            did = int(row['entity'], 16)
            if did in actual:
                raise ValueError(f'Duplicate {did:08X}')
            actual[did] = tuple(int(row[key], base) for key, base in (
                ('category', 10), ('shape', 16), ('argb', 16), ('selectable', 10),
                ('level', 10), ('group', 10)))
    if records.keys() != actual.keys():
        raise ValueError(f'{len(records.keys() ^ actual.keys())} missing or unexpected entities')
    mismatches = 0
    for did in records:
        wanted = expected(did, records, resolver, looks)
        if wanted != actual[did]:
            mismatches += 1
            if mismatches <= 10:
                print(f'{did:08X} expected {wanted}, got {actual[did]}')
    print(f'{len(records)} entities, {mismatches} mismatches')
    return int(bool(mismatches))


if __name__ == '__main__':
    sys.exit(main())
