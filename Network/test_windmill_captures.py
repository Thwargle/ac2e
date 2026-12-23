"""Check local windmill runs against reassembled retail packets without exporting player data.

Pass the extracted corpus directory and run directories from test_windmill.py.
"""
import argparse
from bisect import bisect_right
import re
import json
import math
from pathlib import Path
import struct

from test_explorer_captures import check_boon, packets, projection
from test_mines_captures import word
from capture_packets import reassemble


def captured(root):
    times = {}
    def read(stamp, *indices):
        day = 16 if stamp == 1484598119 else 22
        filename = f'pkt_2017-1-{day}_{stamp}_log.pcap'
        selected = {}
        end = max(indices)
        for n, msg in enumerate(reassemble(next(root.rglob(filename)).read_bytes())):
            if n in indices:
                selected[n] = msg.data
                times[stamp, n] = msg.time
            if n == end:
                break
        return selected

    a = read(1485087345, 182, 190, 191, 199, 220, 225)
    b = read(1485087416, 777, 785, 1112, 1135, 1161, 1162, 1168, 1187, 1190, 1191, 1192,
             2134, 2144, 2323, 2326, 2347, 2350, 2355, 2683, 2688, 2689, 2690, 2692, 2693, 2694, 2697, 2698)
    c = read(1485104940, 19, 23, 25, 26, 27, 28, 36, 37)
    d = read(1484598119, 15822, 15846, 15849, 15855, 15856, 15857, 15858, 15859, 15863, 15864, 15865, 15867, 15880, 15881, 18539, 18557,
             22052, 23597, 23604, 23770, 25188, 26162, 26171, 26174, 43506, 43507, 43508)
    # VisualDesc 0x102 includes a global PGD. The position starts at
    # word 19, not the offset used by a simple parent-only descriptor.
    assert d[22052][4:48] == b[2134][4:48]
    assert b[2134][4:12] == b[2144][4:12] == b[2350][4:12] == d[23770][4:12]
    assert d[22052][76:108] == b[2134][76:108]
    assert b[2144][24:40] == b[2134][76:92]
    fixture = struct.unpack_from('<I7f', b[2134], 76)
    assert word(b[2134],31) == 0x47002de8 and fixture[0] == 0x8ebb000b
    for position in (d[23597], b[2323]):
        assert 4 < math.dist(struct.unpack_from('<3f', position, 28), fixture[1:4]) < 7
    assert d[23604][16:] == b[2350][16:]
    assert d[23770][16:] == b[2134][12:48]
    assert word(d[23770], 12) == 0
    lifetime = times[1484598119, 23770] - times[1484598119, 23604]
    assert 19.9 < lifetime < 20.1
    assert word(d[26174], 11) == 0x400000c7 and word(d[26171], 14) == 200
    assert word(d[26162], 2) - word(d[25188], 2) == 200
    assert word(b[2690], 2) == 2271
    assert d[15822][152:160] == d[15846][152:160] == d[15859][152:160]
    assert d[15822][48:56] == d[15859][104:112]
    assert word(d[15849], 11) == 0xe3800d93
    assert [word(d[n], 1) for n in (15855, 15856, 15857, 15863, 15864, 15880)] == [
        0x8212001f, 0x82120021, 0x82120020, 0x8212001b, 0x8212001f, 0x82120021]
    assert word(d[15858], 4) == word(d[15881], 4) == 0x41000010
    assert d[15865][24:44] == d[15867][12:32] and word(d[15865], 6) == 0x8fb40015
    journal = [a[191], *(b[n] for n in (785, 1191, 2355, 2693, 2698)), c[19], c[25]]
    rows = [(word(data, 11), *projection(data)[0]) for data in journal]
    assert [projection(x)[1:] for x in (a[191], b[2693], b[2698], c[19], c[25])] == [
        (86400, 0), (-1, 72000), (172800, 0), (-1, 0), (86400, 0)]
    assert word(a[190], 1) == 0x8206001b and word(b[1162], 1) == 0x82060018
    assert word(a[199], 1) == 0x82060012 and a[199][16:24] == bytes(8)
    assert word(a[190], 4) == word(a[199], 17) == word(b[1162], 4) == 0x6f005d72
    assert word(a[220], 22) == 0 and a[220][152:160] == a[225][4:12] == b[777][52:60]
    assert word(b[777], 1) == 0x82160016
    for request, receipt, qty, split in [(d[18539], d[18557], 1, True),
                                         (b[1135], b[1161], 82, False),
                                         (b[2326], b[2347], 1, False)]:
        assert word(request, 1) == 0x820e0036 and word(receipt, 1) == 0x820e005e
        assert word(request, 22) == word(receipt, 22) == 36 and word(request, 25) == 0x2004f
        assert word(request, 36) == word(receipt, 36) == qty
        assert request[152:160] == receipt[216:224]
        assert (receipt[152:160] != request[152:160]) == split
    for receipt, item in [(1190, 1192), (2688, 2694)]:
        assert word(b[receipt], 22) == 36 and b[receipt][104:112] == b[1135][48:56]
        assert b[receipt][152:160] == b[item][4:12]
    assert b[1192][4:12] == b[2326][152:160] and b[2326][48:56] == b[2350][4:12]
    assert word(b[2350], 0) == 0x1009f and word(b[2350], 4) == 0x102
    aspect = struct.unpack_from('<I4xIf', b[2350], 36)
    check_boon(b[2689])
    assert word(b[2689], 45) == 0x6f001b1f and struct.unpack_from('<f', b[2689], 68)[0] == 10800
    assert word(b[2692], 14) == 200
    lines = [word(x, 11) for x in [a[182], *(b[n] for n in (1112, 1168, 1187, 2683, 2697)),
                                    c[23], c[36], c[37]]]
    assert [word(d[n], 4) for n in range(43506, 43509)] == [0x6f0002c4, 0x6f0002c5, 0x6f0002c7]
    recipes = [word(c[n], 4) for n in (26, 27, 28)]
    items = [word(x, 16) for x in (a[225], b[1192], b[2694])]
    landing = struct.unpack_from('<IfffI', d[15865], 24)
    return rows, lines, recipes, items, aspect, landing, fixture, lifetime


def compare(run, expected):
    rows, lines, recipes, items, aspect, landing, fixture, lifetime = expected
    events = [e for path in sorted(run.glob('peer-*.json')) for e in json.loads(path.read_bytes())]
    def records(kind):
        return (e for e in events if e['event'] == kind)
    actual = [(q['id'], q['phase'], q['status'], q['level'], q['expires'], q['changed'], e['update'])
              for e in records('quests') if not e['replace'] for q in e['items']
              if q['id'] in (0x400000c7, 0x400000cb, 0x400000d0)]
    assert actual == rows, (actual, rows)
    tells = [e['text'] for e in records('chat') if e.get('format') == 'tell'
             and e['text']['table'] in (0x2500291d, 0x2500290c, 0x250016aa, 0x250016b9)]
    patched = tells[0]['table'] == 0x2500291d
    # The older DAT combines the last two Warder instructions.
    keys = [t['key'] for t in tells if t['key'] not in (0x0cecb6e5, 0xe3800d93)]
    learned = [r for e in records('craft_registry') if not e['replace'] for r in e['recipes']]
    assert keys == (lines if 0x6f005d72 in learned else lines[:-1]), (keys, lines)
    assert all(t.get('resolved') or t.get('literal') for t in tells)
    assert [r - 0x6f001f0f + 0x6f0002c2 for r in learned if 0x6f001f0f <= r <= 0x6f001f14] == recipes
    assert [e['recipe'] for e in records('craft_remove_recipe')] == ([0x6f005d72] if 0x6f005d72 in learned else [])
    if patched:
        assert 0x6f005d72 in learned
        assert any(e['recipe'] == 0x6f005d72 and not e['error'] for e in records('craft_complete'))
    ids = {e['id']: e['entity'] for e in records('object')}
    roles = dict(zip((0x47002fa8, 0x470015b0, 0x470010a0), items))
    miller = next(i for i, did in ids.items() if did in (0x470015c4, 0x47002fbc))
    mill = next(i for i, did in ids.items() if did in (0x470015ce, 0x47002de8))
    transfers = list(records('inventory_acquired'))
    gifts = [e for e in transfers if e['owner'] in (miller, mill)]
    survey, stone, gear = gifts
    assert [e['owner'] for e in gifts] == [miller, miller, mill]
    assert ids[survey['id']] in (items[0], 0x47002fa8)
    if patched:
        assert any(t['key'] == 0xe3800d93 for t in tells)
    # Check the round trip and the order on the wire independently of
    # the test summary and travel coordinates in the server implementation.
    journey = events[events.index(survey) + 1:]
    sequence = []
    for event in journey:
        kind = event['event']
        if kind == 'portal_space':
            sequence.append('enter' if event['active'] else 'exit')
        elif kind in ('fx', 'stop_fx') and event['fx'] == 0x41000010 and event['id'] == survey['from']:
            sequence.append(kind)
            if kind == 'stop_fx':
                break
        elif kind == 'inventory_acquired' and event['from'] == miller:
            assert event['id'] == survey['id'] and event['owner'] == survey['from']
            sequence.append('return')
        elif kind == 'position' and event['cell'] == landing[0] and event['id'] == survey['from']:
            assert math.dist(event['position'], landing[1:4]) < .02
            assert abs(event['heading'] - (landing[4] >> 24) * 360 / 255) < .01
            sequence.append('land')
    assert sequence == ['enter', 'fx', 'return', 'exit', 'land', 'stop_fx'], sequence
    original = stone['source_item']
    assert ids[original] in (0x470006c6, 0x470010f4)
    assert ids[gear['id']] in (items[1], 0x470015b0) and gear['id'] == gear['source_item']
    if stone['id'] == original:
        assert any(e['id'] == original for e in records('inventory_remove'))
    else:
        count = next(e['quantity'] for e in records('object') if e['id'] == original)
        assert any(e.get('id') == original and e['key'] == 0x106 and e['value'] == count - 1
                   for e in records('quality'))
        assert not any(e['id'] == original for e in records('inventory_remove'))
    assert set(items) <= {roles.get(did, did) for did in ids.values()}
    grants = [ids[e['id']] for e in transfers if e['from'] == miller]
    assert [roles.get(did, did) for did in grants if did not in (items[0], 0x47002fa8)] == items[1:]
    placement = next(e['placement'] for e in records('object') if e['id'] == mill)
    assert placement['cell'] == fixture[0] and math.dist(placement['position'], fixture[1:4]) < .001
    assert tuple(placement['rotation']) == fixture[4:]
    table, key, _ = aspect
    if not patched:
        table = 0x2000025f
    visuals = [e['visual'] for e in records('visual') if e['id'] == mill]
    assert [v['aspects'] for v in visuals] == [[dict(table=table,key=key,value=x)] for x in (1,0)]
    report = json.loads((run/'result.json').read_bytes())
    assert abs(report['reset_seconds'] - lifetime) < 2
    level = report['turn_in_level']
    # Both recorded windmill turn-ins paid the base. At higher levels
    # compare against the starter estimate, not a fictitious mill capture.
    award = 200 if level <= 16 else max(2, 200 - 30 * (level-16))
    assert report['award'] == award
    assert [int(e['text']['variables'][0]['value']) for e in records('chat')
            if e['text'].get('key') == 0xdaa117f4] == [award]


def check_scaling(root):
    levels = Path(__file__).resolve().parents[1]/'AC2E/emulator/src/progression/levels.rs'
    thresholds = [int(x) for x in re.findall(r'\bxp: (\d+)', levels.read_text())]
    # Same quest at three levels, plus two intervening percentages
    # from different fixed rewards. Verify pre-award XP, not the level
    # after an award that might have crossed a threshold.
    samples = [
        (20,1484948355,150735,150737,150739,0x400000d5,23,4000,4000),
        (23,1485174825,34,36,37,0x400000d5,29,4000,1600),
        (18,1484775789,44138,44140,44144,0x400000d5,50,4000,40),
        (27,1485525936,292946,292950,292951,0x40000130,36,75000,63750),
        (30,1485831459,10008,10010,10011,0x40000294,48,800000,440000),
    ]
    for day,stamp,balance,payout,done,qid,level,base,xp in samples:
        filename = f'pkt_2017-1-{day}_{stamp}_log.pcap'
        data = {i:b for i,b in packets(root,filename,done) if i in (balance,payout,done)}
        assert struct.unpack_from('<II',data[balance]) == (0x100d4,0x12c)
        assert struct.unpack_from('<Q',data[payout],56)[0] == xp
        assert bisect_right(thresholds,struct.unpack_from('<Q',data[balance],8)[0]-xp) == level
        assert word(data[done],11) == qid
        row, _, _ = projection(data[done])
        assert row[1] == 0x30000000
        assert xp == base * max(1,100-15*max(0,level-row[2]-10)) // 100
    print('PASS five higher-level examples from other fixed quests')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('captures', type=Path)
    parser.add_argument('runs', nargs='+', type=Path)
    parser.add_argument('--scaling', action='store_true')
    args = parser.parse_args()
    if args.scaling:
        check_scaling(args.captures)
    expected = captured(args.captures)
    for run in args.runs:
        compare(run, expected)
    print('PASS', len(args.runs), 'runs against four captures, eight journal updates, transfers, repair, XP, dialogue and recipes')
