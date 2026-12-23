"""Compare isolated AC2E runs to native 2017 journals and inventory actions.

Run with the extracted corpus directory, then the output directories of
test_esper_camp, test_warder_notebook and test_nature_gathering --pump-level.
"""
import argparse
import json
import math
from pathlib import Path
import struct

from test_explorer_captures import packets, projection
from test_mines_captures import word


def read(root, day, stamp, numbers):
    name = f'pkt_2017-1-{day}_{stamp}_log.pcap'
    out = {i: b for i, b in packets(root, name, max(numbers)) if i in numbers}
    assert out.keys() == set(numbers), (name, set(numbers)-out.keys())
    return out


def journal(b):
    return word(b, 11), *projection(b)


def reference(root):
    camp = read(root,22,1485104940,[25,73,3933,4151,4171,4175,4176,4177,4178,4179,4190,4191,4199,4208,4211,4212])
    crag = read(root,22,1485105947,[94,106])
    corporal = read(root,22,1485106531,[259,270])
    scout = read(root,22,1485107775,[195,196])
    notebook = read(root,18,1484774003,[25522,25603,31183,31193,31197,31198,31200,31204,31208,31209,104072,104073])
    pump = read(root,28,1485657679,[107833,107834,107903,107905,117710,117713,117714,134646,135527,135537,
                                   135538,135585,135587,135588,140331,140332,140333,140363,140366,140367])
    cap = read(root,13,1484337616,[328162,328163])
    for d, start, reply, did in [(camp,4151,4171,0x470013fb),(notebook,31183,31193,0x47001b8d)]:
        assert word(d[start],1)==0x820e0036 and word(d[reply],1)==0x820e005e
        assert word(d[start],22)==word(d[reply],22)==36 and word(d[start],25)==0x2004f
        assert word(d[reply],32)==did and d[start][152:160]==d[reply][152:160]
    assert word(camp[4176],45)==0x6f001b0f and struct.unpack_from('<f',camp[4176],68)[0]==10800
    assert [word(camp[n],4) for n in (4177,4178,4179)]==[0x6f0002c2,0x6f0002c6,0x6f0002c7]
    assert word(camp[4199],16)==0x470010b1 and word(camp[4190],14)==320
    assert [word(notebook[n],16) for n in [31204,31208,31209]]==[0x4700111c,0x470010b7,0x470010bc]
    assert [word(notebook[n],14) for n in [31197,104072]]==[800,2500]
    assert journal(cap[328163])==journal(pump[140367])
    gifts=[pump[n] for n in [117710,135527,135585,140331]]
    assert all(word(g,22)==36 and word(g,25)==0x2004f for g in gifts)
    assert [word(g,32) for g in gifts]==[0x470014ea,0x47000aff,0x47001758,0x470014fe]
    assert gifts[2][152:160]!=gifts[2][216:224]
    return {
        'camp':[journal(camp[i]) for i in [25,73,3933,4191,4212]]+
               [journal(b) for b in [crag[94],crag[106],corporal[259],corporal[270],scout[195]]],
        'notebook':[journal(b) for b in [scout[196],notebook[25522],notebook[25603],notebook[31198],notebook[31200],notebook[104073]]],
        'pump':[journal(pump[i]) for i in [107834,107905,117714,135538,135588,140333,140367]],
        'awards':{42:word(pump[140366],14),49:word(cap[328162],14)},
        'ore':struct.unpack_from('<I7f',pump[134646],48),
        'pump_keys':[word(pump[n],k) for n,k in [(107833,11),(107903,9),(117713,11),(135537,11),(135587,11),(140332,9),(140363,11),(140366,9)]],
        'camp_keys':[word(camp[n],k) for n,k in [(4175,11),(4190,9),(4208,11),(4211,11)]],
    }


def compare(run, ref):
    result=json.loads((run/'result.json').read_bytes())
    assert result['result']=='PASS'
    events=[e for p in sorted(run.glob('peer-*.json')) for e in json.loads(p.read_bytes())]
    case={'nature':'pump','warder':'notebook','esper':'camp'}[run.name.split('-')[0]]
    expected=ref[case]
    ids={x[0] for x in expected}
    updates=[(e,q) for e in events if e['event']=='quests' and not e['replace'] for q in e['items'] if q['id'] in ids]
    assert len(updates)==len(expected),(case,len(updates),len(expected))
    for (e,q),(qid,row,remaining,retry) in zip(updates,expected):
        got=(q['phase'],q['status'],q['level'],q['expires'],q['changed'],e['update'])
        assert (q['id'],got)==(qid,row),(case,hex(qid),row,got)
        assert q['retry']==retry and (q['remaining']==remaining if remaining<0 or q['phase']==1 else 0<q['remaining']<=86400)
    keys=[e['text']['key'] for e in events if e['event']=='chat' and e['text'].get('resolved')]
    if case=='camp':
        assert [k for k in keys if k in ref['camp_keys']]==ref['camp_keys']
        assert any(x['duration']==10800 and x['did'] in (0x6f001b0f,0x6f000223)
                   for e in events if e['event']=='status_effects' for x in e['effects'])
    if case=='pump':
        assert [k for k in keys if k in ref['pump_keys']]==ref['pump_keys']
        assert result['award']==ref['awards'][result['level']]
        ore=next(e['placement'] for e in events if e['event']=='object' and int(e['id'])==0x8140d500470019da)
        assert ore['cell']==ref['ore'][0] and math.dist(ore['position'],ref['ore'][1:4])<.001
        gifts=[e for e in events if e['event']=='inventory_acquired' and e['owner']!='1']
        assert [e['source_item']!=e['id'] for e in gifts]==[False,False,True,False]
    if case=='notebook':
        assert keys.count(0xdaa117f4)==2
    print('PASS',case,len(expected),'journal transitions',result.get('level',''),result.get('award',''))


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('root',type=Path)
    parser.add_argument('runs',nargs='+',type=Path)
    args=parser.parse_args()
    ref=reference(args.root)
    for run in args.runs:
        compare(run,ref)
