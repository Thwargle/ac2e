"""Compare local Explorer acceptance reports to retail captures without logging character data.

Pass the extracted packet corpus and one or more run directories printed by
test_exploration_quests.py. The source recordings are never copied.
"""
import argparse
import json
from pathlib import Path
import struct
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'AC2E/emulator/tools'))
from capture_packets import reassemble

# Region, introduction, search, example capture, first and last update.
RUNS = [
    ('Arwic', 0x40000085, 0x40000016, 'pkt_2017-1-22_1485083715_log.pcap', 10, 540),
    ('Esper', 0x40000086, 0x40000018, 'pkt_2017-1-16_1484598119_log.pcap', 28314, 28905),
    ('Lost Wish', 0x40000087, 0x40000017, 'pkt_2017-1-22_1485102264_log.pcap', 15, 652),
]


def packets(root, filename, last):
    source = next(root.rglob(filename))
    for i, message in enumerate(reassemble(source.read_bytes())):
        yield i, message.data
        if i >= last:
            return


def projection(b):
    # 7148 gmQuestInfo::StreamPack 0060AF00. These particular one-record
    # updates have three fixed-size StringInfos without inline variables.
    assert len(b) == 156 and struct.unpack_from('<II', b) == (0x10066, 0x82130024)
    assert struct.unpack_from('<I', b, 40)[0] == 0xffff00a0
    status, phase = struct.unpack_from('<II', b, 76)
    level = struct.unpack_from('<i', b, 96)[0]
    expires, remaining, retry, fx = struct.unpack_from('<IddI', b, 116)
    reason = struct.unpack_from('<I', b, 152)[0]
    return (phase, status, level, bool(expires), bool(fx), reason), remaining, retry


def check_boon(data):
    # The source is the player, with no item. The embedded ID and
    # notification argument identify the same rank-one grant.
    w = struct.unpack('<48I', data)
    assert w[:2] == (0x10066, 0x82080017) and w[9:11] == (0x14e0000, 26)
    assert w[16] == 0x21300000 and w[19] == 0x3f800000
    assert w[29:32] == (0, 0, 0x42)
    assert w[34] == w[47] != 0 and w[35] == 1
    assert (w[37], w[38], w[40], w[41]) == (0xcd84cdc3, 0x0303cd84, 0x8201cdc3, 0xcd8202cd)


def retail(root, intro, qid, capture, first, last):
    race = {0x40000085: 'human', 0x40000086: 'lugian', 0x40000087: 'tumerok'}[intro]
    for _, b in packets(root, race + '.porting.from.shardroom.to.*.elog', 120):
        if len(b) == 156 and b[44:48] == struct.pack('<I', intro):
            row, remaining, _ = projection(b)
            assert row == (1, 0x10000000, -999, True, True, 0x10000000) and remaining == 10800
            break
    else:
        raise AssertionError(race)
    rows, effects, xp = [], [], []
    for i, b in packets(root, capture, last):
        if i < first or len(b) < 12:
            continue
        op, function = struct.unpack_from('<II', b)
        if op != 0x10066:
            continue
        if function == 0x82130024 and b[44:48] == struct.pack('<I', qid):
            rows.append(projection(b))
        elif function == 0x82080017 and len(b) == 192:
            state = struct.unpack_from('<I', b, 180)[0]
            if 0x6f001df7 <= state <= 0x6f001dfa:
                check_boon(b)
                effects.append((state, struct.unpack_from('<f', b, 68)[0]))
        elif function == 0x82050011 and len(b) == 96 and struct.unpack_from('<I', b, 36)[0] == 0xdaa117f4:
            xp.append(struct.unpack_from('<Q', b, 56)[0])
    assert len(rows) == 5 and rows[0][1] == 86400 and rows[-1][2] == 72000, rows
    assert effects == [(0x6f001df8, 7200), (0x6f001df7, 7200), (0x6f001df9, 7200), (0x6f001dfa, 10800)], effects
    assert xp == [80], xp
    return [r[0] for r in rows]


def later_esper(root):
    found = {}
    for filename, indices in [
        ('pkt_2017-1-22_1485104940_log.pcap', {137: 0x470031e8}),
        ('pkt_2017-1-17_1484698303_log.pcap', {2038: 0x470031ef, 2171: 0x470031f0, 2287: 0x470031f1}),
    ]:
        for n, b in packets(root, filename, max(indices)):
            if n in indices:
                assert struct.unpack_from('<I', b)[0] == 0x10058
                assert struct.unpack_from('<I', b, 96)[0] == indices[n]
                found[indices[n]] = struct.unpack_from('<Iff', b, 48)
    assert len(found) == 4
    return found


def check_scaled_captures(root):
    for filename, n, total, award in [
        ('pkt_2017-1-19_1484860325_log.pcap', 3802, 40405, 32),
        ('pkt_2017-1-20_1484948355_log.pcap', 52025, 151522, 0),
    ]:
        xp = receipt = completed = None
        for i, b in packets(root, filename, n + 9):
            if len(b) >= 16 and i <= n and struct.unpack_from('<II', b) == (0x100d4, 0x12c):
                xp = struct.unpack_from('<Q', b, 8)[0]
            if i == n:
                assert struct.unpack_from('<II', b) == (0x10066, 0x82050011)
                receipt = struct.unpack_from('<Q', b, 56)[0]
            if i > n and len(b) == 156 and struct.unpack_from('<I', b, 44)[0] == 0x40000017:
                completed = projection(b)[0][1]
        assert (xp, receipt, completed) == (total, award, 0x30000000), filename


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('captures', type=Path)
    parser.add_argument('runs', nargs='+', type=Path)
    args = parser.parse_args()
    check_scaled_captures(args.captures)
    anchors = later_esper(args.captures)
    checked = 0
    for region, intro, qid, capture, first, last in RUNS:
        expected = retail(args.captures, intro, qid, capture, first, last)
        for run in args.runs:
            events = [e for path in sorted(run.glob('peer-*.json')) for e in json.loads(path.read_bytes())]
            if region == 'Esper':
                locations = {e['entity']:e['placement'] for e in events if e['event'] == 'object'
                             and e.get('entity') in anchors}
                if locations:
                    assert locations.keys() == anchors.keys()
                    for did, (cell, x, y) in anchors.items():
                        p = locations[did]
                        assert p['cell'] == cell and max(abs(p['position'][0]-x), abs(p['position'][1]-y)) < .001
                    checked += 1
            actual = [(q['phase'], q['status'], q['level'], q['expires'], q['changed'], e['update'])
                      for e in events if e['event'] == 'quests' and not e['replace']
                      for q in e['items'] if q['id'] == qid]
            assert actual == expected, (region, run, actual, expected)
        print(region, 'PASS', len(args.runs), 'runs, all five journal transitions')
    print('PASS scaled receipts and', checked, 'patched Esper runs with all four recorded horizontal locations')


if __name__ == '__main__':
    main()
