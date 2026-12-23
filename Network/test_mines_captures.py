"""Compare local AC2E Mines runs with retail messages, without exporting character data.

Pass the extracted packet directory followed by the run directories printed by
test_arwic_mines.py. Compare the stock and patched DIDs by role.
"""
import argparse
import json
from pathlib import Path
import struct
from test_explorer_captures import packets, projection

MINES, MILLER = 0x400000c1, 0x400000c2
# The recipe remains server-owned. Stock peers use the first column for items.
ITEMS = {
    0x470015a9: 0x4700126d,  # Hammer
    0x470010f3: 0x470006c1,  # Iron
    0x470015aa: 0x47000b21,  # Sword
    0x4700109f: 0x470010ae,  # Glyph
    0x47002917: 0x470006cd,  # Book
}


def word(data, n):
    return struct.unpack_from('<I', data, n * 4)[0]


def captured(root):
    # January 16, hammer helper and distinct Iron ingredient.
    wanted = {30024, 39378, 39390, 41937, 41991, 41992, 41993, 41999, 42061, 42066,
              42070, 42082, 42102, 42104, 42108, 42109, 42114, 42116, 42117, 42118, 42120, 42914, 42915}
    rows, lines, data = [], [], {}
    for n, b in packets(root, 'pkt_2017-1-16_1484598119_log.pcap', 42915):
        if n in wanted:
            data[n] = b
        if 30023 <= n <= 42119 and len(b) >= 52 and word(b, 1) == 0x82050017 and word(b, 12) == 0x250028d9:
            lines.append(word(b, 11))
    for n in (30024, 39390, 41991, 42066, 42109, 42120, 42915):
        b = data[n]
        row, remaining, retry = projection(b)
        assert remaining == -1 and retry == (0 if row[0] else 72000)
        rows.append((word(b, 11), *row))
    assert word(data[41937], 1) == 0x82160016
    assert word(data[41993], 19) == 20
    assert word(data[42061], 1) == 0x82060012
    assert data[42061][16:24] == data[39378][4:12]
    assert data[42061][56:64] == data[41993][4:12]
    assert word(data[42082], 1) == 0x820e0036 and word(data[42082], 22) == 36
    assert data[42082][152:160] == data[42070][4:12]
    assert data[42082][48:56] == data[41937][52:60]
    assert word(data[42102], 1) == 0x820e005e and word(data[42102], 22) == 36
    assert word(data[41999], 1) == 0x8206001b and word(data[42104], 1) == 0x82060018
    assert word(data[41999], 4) == word(data[42104], 4) == word(data[42061], 20) == 0x6f0002a6
    assert [word(data[n], 14) for n in (42108, 42914)] == [150, 30]
    assert {word(data[n], 16) for n in (39378, 41993, 42070, 42117, 42118)} == set(ITEMS.values())
    # The second run also permits Iron itself as the crafting helper.
    other = dict(packets(root, 'pkt_2017-1-22_1485087083_log.pcap', 718))
    assert word(other[718], 1) == 0x82060012
    assert other[718][16:24] == other[718][56:64] == other[701][4:12]
    for receipt, item in ((41992,41993), (42114,42117), (42116,42118)):
        assert word(data[receipt], 22) == 36
        assert data[receipt][104:112] == data[41937][52:60]
        assert data[receipt][152:160] == data[item][4:12]
    return rows, lines, [word(data[n], 16) for n in (41993,42117,42118)]


def compare(run, expected):
    events = [e for path in sorted(run.glob('peer-*.json')) for e in json.loads(path.read_bytes())]
    rows = [(q['id'], q['phase'], q['status'], q['level'], q['expires'], q['changed'], e['update'])
            for e in events if e['event'] == 'quests' and not e['replace']
            for q in e['items'] if q['id'] in (MINES, MILLER)]
    lines = [e['text']['key'] for e in events if e['event'] == 'chat' and
             e['text'].get('table') in (0x2500169c, 0x250028d9)]
    npc = next(e['speaker_id'] for e in events if e['event'] == 'chat' and
               e['text'].get('table') in (0x2500169c, 0x250028d9))
    moves = [e for e in events if e['event'] == 'inventory_acquired' and e['from'] == npc]
    assert len(moves) == 3 and len({e['owner'] for e in moves}) == 1
    owner = moves[0]['owner']
    items = {e['id']: e['entity'] for e in events if e['event'] == 'object' and e.get('container') == owner}
    assert set(ITEMS) <= set(items.values()) or set(ITEMS.values()) <= set(items.values())
    grants = [ITEMS.get(items[e['id']], items[e['id']]) for e in moves]
    assert (rows, lines, grants) == expected, (rows, lines, grants, expected)
    assert [e['recipe'] for e in events if e['event'] == 'craft_remove_recipe'] == [0x6f001f0e]


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('captures', type=Path)
    parser.add_argument('runs', nargs='+', type=Path)
    args = parser.parse_args()
    expected = captured(args.captures)
    for run in args.runs:
        compare(run, expected)
    print('PASS', len(args.runs), 'Mines runs, seven journal updates, Overseer lines, item roles and recipe withdrawal')
