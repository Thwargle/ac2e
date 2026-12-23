"""Compare only recorded Early Osteth fields. The successful Mist return is guide-based."""
from collections import defaultdict
import argparse
import json
from pathlib import Path
import struct

from test_explorer_captures import packets

INCURSION=0x4000008c
BROTH, MIST = 0x40000022, 0x4000005b


# AC2E emits literal objectives. Compare the individual steps rather than
# relying on the parent reason, which is identical for all 14 intermediate updates.
INGREDIENTS = {0x2500144c:'Scale', 0x2500144d:'Flesh', 0x2500144f:'Tendon',
         0x25001450:'Oil', 0x25001451:'Blood'}
KEYS = [0x2e5c1e52, 0x2e5f1e52, 0x2e5e1e52, 0x2e591e52, 0x2e581e52]


def captured_steps(w):
    if w[11]==BROTH:
        return {INGREDIENTS[t]:KEYS.index(w[n-1]) for n,t in enumerate(w) if t in INGREDIENTS}
    if w[11]==INCURSION and w[20]:
        # A completed subquest is gone from the composite StringInfo.
        return [5-KEYS.index(w[w.index(table)-1]) if table in w else 0
                for table in (0x25001555,0x25001557)]


def displayed_steps(q):
    lines=q['journal']['literal'].splitlines()
    if q['id']==BROTH:
        return {name:['Hunt','Loot','Give'].index(line.split()[0])
                for name in INGREDIENTS.values() for line in lines if name in line}
    if q['id']==INCURSION and q['phase']:
        return [int(line.split()[-1]) for line in lines]


def references(root):
    expected = defaultdict(list)
    gives = []
    for i,b in packets(root, 'pkt_2017-1-18_1484774003_log.pcap', 86821):
        if len(b)<8:
            continue
        w = struct.unpack_from(f'<{len(b)//4}I', b)
        if w[0]==0x10053 and w[1]==0x820e0036 and w[12:14]==(1,0x4084a300) and w[22]==36:
            gives.append(w[38:40])
        if i==49476:
            assert w[1]==0x82050011 and w[14]==1100 and w[19]==0x25001556
        if i==86633:
            assert w[1]==0x82050011 and w[14]==850 and w[19]==0x2500144e
        if i==86638:
            assert w[1]==0x820e005e and w[22]==36 and w[26:28]==(1,0x4084a300)
            source = w[38:40]
        if i==86817:
            assert w[1]==0x82080017 and w[29:31]==source and w[31]==0x42
            assert struct.unpack('<f',b[17*4:18*4])[0]==3600 and 0x700006e9 in w
        if w[:2]!=(0x10066,0x82130024) or len(w)<39 or w[11] not in (BROTH,MIST,INCURSION) or not w[19]:
            continue
        # gmQuestInfo::StreamPack 0060af00. Nested string lengths change as items are handed in.
        expires,remaining,retry,fx = struct.unpack_from('<IddI',b,len(b)-40)
        if not expected[w[11]]:
            assert remaining=={BROTH:21600,MIST:7200,INCURSION:3600}[w[11]]
        if w[20]==0:
            assert remaining==-1 and retry==72000
        expected[w[11]].append([w[20],w[19],w[-15],bool(expires),bool(fx),w[-1],captured_steps(w)])
    assert len(gives)==len(set(gives))==5
    assert len(expected[INCURSION])==11 and len(expected[BROTH])==17 and len(expected[MIST])==2
    return expected


def verify(run,expected):
    summary = json.loads((run/'result.json').read_bytes())
    assert summary['status']=='PASS' and summary['broth_xp']==850
    rows=defaultdict(list)
    for p in sorted(run.glob('peer-*.json'), key=lambda p:int(p.stem.split('-')[-1])):
        for event in json.loads(p.read_bytes()):
            if event['event']!='quests' or event['replace']:
                continue
            for q in event['items']:
                if q['id'] not in expected:
                    continue
                rows[q['id']].append([q[k] for k in ('phase','status','level','expires','changed')] + [event['update'],displayed_steps(q)])
    assert rows[BROTH]==expected[BROTH],rows[BROTH]
    assert rows[INCURSION]==expected[INCURSION] and summary['incursion_xp']==1100
    print('PASS 11 Incursion updates and XP')
    assert rows[MIST][0]==expected[MIST][0]
    print('PASS',run.name,'17 Broth updates, XP, Mist acceptance')
    if summary.get('mist_failure'):
        assert rows[MIST][-1]==expected[MIST][-1]
        print('PASS Mist death failure')


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('captures',type=Path)
    parser.add_argument('runs',nargs='*',type=Path)
    args=parser.parse_args()
    expected=references(args.captures)
    for run in args.runs:
        verify(run,expected)
