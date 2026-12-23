"""Compare reassembled 2017 quest transitions with isolated AC2E reports.

Pass Saved/PacketCorpus/extracted followed by one or more test_hunting_quests
--arwic, test_incursion_quests or test_lost_wish run directories. Compare
fields only. Neither the PCAPs nor their character-specific text is exported.
"""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import struct

from test_explorer_captures import packets

CURSE = 0x40000115
ARWIC = range(0x800000b2, 0x800000b6)
HUNTS = {0x40000009,0x4000000a,0x4000008f,0x4000009d,0x400000e6,0x400000eb}
SOURCES = {
    '22_1485083892': (1609, ARWIC),
    '22_1485085945': (13116, [*ARWIC,0x400000e6]),
    '22_1485087083': (1227, ARWIC),
    '22_1485106933': (10944, ARWIC),
    '18_1484774003': (73601, [0x4000008f]),
    '10_1484095101': (72779, [0x4000009d,0x400000eb,CURSE]),
    '16_1484598119': (112852, [0x40000009,0x4000000a,CURSE]),
    '11_1484170269': (26112, [CURSE]),
}


def census(root):
    """Audit the deduplicated capture inventory. Keep only public quest fields."""
    from capture_packets import reassemble
    sources = json.loads((root.parent/'audit-final/summary.json').read_bytes())['sources']
    stats = defaultdict(lambda: dict(updates=0, completed=0, challenges=set(), phases=set()))
    used = 0
    issues = Counter()
    for source in sources:
        expected = source['scripts'].get('82130024', 0)
        if not expected:
            continue
        # The older audit also indexes an extracted ServerReference tree.
        paths = (directory / name for directory in (root, root.parent.parent/'ServerReference/extracted')
                 for name in source['paths'])
        p = next((path for path in paths if path.is_file()), None)
        assert p is not None, source['sha256']
        used += 1
        count = 0
        for message in reassemble(p.read_bytes(), issues):
            b = message.data
            if b[:8] != struct.pack('<II', 0x10066, 0x82130024):
                continue
            count += 1
            native, qid = struct.unpack_from('<II',b,40)
            assert native == 0xffff00a0
            entry = stats[qid]
            entry['updates'] += 1
            # 2017 single-record updates have fixed title and description
            # references. The current journal can hold nested subgoals.
            if p.name.startswith('pkt_2017-') and len(b) >= 156 and b[56:60] == b'\0'*4 and b[68:72] == b'\0'*4:
                status,phase = struct.unpack_from('<II',b,76)
                entry['completed'] += int(status == 0x30000000)
                if status:
                    entry['phases'].add(phase)
                    entry['challenges'].add(struct.unpack_from('<i',b,len(b)-60)[0])
        assert count == expected, (source['sha256'],count,expected)
    print('Sources',used,'updates',sum(v['updates'] for v in stats.values()),'identities',len(stats))
    if issues:
        print('Capture issues',dict(issues))
    print('Quest ID,updates,2017 completions,2017 levels,2017 phases')
    for qid,entry in sorted(stats.items()):
        print(f'{qid:08x}',entry['updates'],entry['completed'],
              ' '.join(map(str,sorted(entry['challenges']))),
              ' '.join(map(str,sorted(entry['phases']))),sep=',')


def retail(root):
    expected = defaultdict(list)
    receipts = {}
    for capture, (end, ids) in SOURCES.items():
        curse, recipes, xp = [], [], {}
        for i, b in packets(root, 'pkt_2017-1-' + capture + '_log.pcap', end):
            if len(b)<8 or struct.unpack_from('<I', b)[0]!=0x10066:
                continue
            w = struct.unpack_from(f'<{len(b)//4}I', b)
            if w[1]==0x82050011 and len(w)>=20 and w[9]==0xdaa117f4:
                xp[w[18:20]] = (i,w[14])
            if w[1] in (0x8206001b,0x82060018) and w[-1] in (0x6f0002a8,0x6f0002a9,0x6f0002ae,0x6f0002af,0x6f0002b0):
                recipes.append((w[1],w[-1]))
            if w[1]!=0x82130024 or len(b)<156 or w[10]!=0xffff00a0 or w[11] not in ids or not w[19]:
                continue
            # gmQuestInfo::StreamPack (0060AF00). Composite StringInfos vary
            # in length. Read the fixed timing suffix relative to the end.
            qid, phase, status = w[11], w[20], w[19]
            expires, remaining, retry, fx = struct.unpack_from('<IddI', b, len(b)-40)
            row = [qid,phase,status,w[-15],bool(expires),bool(fx),w[-1]]
            if status==0x30000000:
                stamp, value = xp[w[12:14]]
                assert 0 < i-stamp < 8 and remaining==-1
                assert retry==(86400 if qid in (0x40000009,0x4000000a) else 72000)
                receipts[qid] = value
            if qid==CURSE:
                if not curse:
                    assert remaining==172800
                    assert [k for k in w if 0x25001410<=k<0x2500141f]==[0x2500141a,0x25001413,0x25001418]
                curse.append(row)
            else:
                expected[qid].append(row)
        if CURSE in ids:
            assert len(curse)==28 and (not expected[CURSE] or expected[CURSE]==curse)
            expected[CURSE] = curse
            assert recipes==[(0x8206001b,r) for r in (0x6f0002a8,0x6f0002a9,0x6f0002ae,0x6f0002af,0x6f0002b0)] + [(0x82060018,0x6f0002a9)]
    assert set(expected)==HUNTS.union(ARWIC,{CURSE})==set(receipts)
    return expected,receipts


def verify(directory, expected, receipts):
    report = json.loads((directory/'result.json').read_bytes())
    actual = defaultdict(list)
    rewards = {}
    if 'turn_in_xp' in report or 'all_completed_journals_survive_restart' in report:
        for p in sorted(directory.glob('peer-*.json')):
            for event in json.loads(p.read_bytes()):
                if event.get('event')!='quests' or event['replace']:
                    continue
                for q in event['items']:
                    if q['id'] in expected:
                        actual[q['id']].append([q[k] for k in ('id','phase','status','level','expires','changed')] + [event['update']])
        if 'turn_in_xp' in report:
            rewards[CURSE] = report['turn_in_xp']
        else:
            rewards = {int(q['journal'],16):q['xp'] for q in report.values() if isinstance(q,dict) and 'journal' in q}
            assert set(rewards)==set(ARWIC)
    else:
        for key,r in report.items():
            qid = int(key,16)
            if qid in HUNTS:
                assert r['status']=='passed', key
                actual[qid] = r['transitions']
                rewards[qid] = r['xp']
    assert actual and set(actual)==set(rewards)
    compared = 0
    for qid,rows in actual.items():
        # Only acceptance and completion survived for Shiela and Krestovmik.
        if qid in (0x800000b2,0x800000b4):
            assert len(rows)==7
            rows = [rows[0],rows[-1]]
        assert rows==expected[qid], (hex(qid),rows,expected[qid])
        assert rewards[qid]==receipts[qid], hex(qid)
        compared += len(rows)
    print('PASS',directory.name,compared,'journal transitions,',len(actual),'awards')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('captures',type=Path)
    parser.add_argument('--census',action='store_true',help='Index the full local packet audit by quest ID')
    parser.add_argument('runs',type=Path,nargs='*')
    args = parser.parse_args()
    if args.census:
        census(args.captures)
    if not args.runs:
        if not args.census:
            parser.error('Provide run directories or use --census')
        raise SystemExit(0)
    data = retail(args.captures)
    for directory in args.runs:
        verify(directory,*data)
