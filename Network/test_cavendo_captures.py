"""Compare real AC2E UDP events with the local, reassembled shutdown captures."""
import argparse
from collections import defaultdict
import json
from pathlib import Path
import struct

from test_explorer_captures import packets

# Date, recording, quest update indexes and (XP, gold) reward indexes.
SOURCES = [
    (18, 1484774003, [88090,88201,177297,177825], [(88200,88205),(177824,177828)]),
    (10, 1484095101, [88698,89290,124925,126249,128100,131547,131551], [(89289,89293),(126248,126253),(131550,None)]),
    (10, 1484119385, [19360,10973], []),
    (10, 1484121002, [597,905], [(904,908)]),
    (10, 1484095101, [5713,5979], [(5978,None)]),
    (19, 1484860325, [10403,11017,12209], []),
]
PRACTICE = {0x6f000f07:0x6f005bcc, 0x6f000e9f:0x6f005bcb}


def check_packet_identity(root):
    def rows(filename, indices):
        return {i: struct.unpack_from(f'<{len(data)//4}I', data)
                for i, data in packets(root, filename, max(indices)) if i in indices}

    def phase(packet, quest, step):
        assert packet[1] == 0x82130024 and packet[11] == quest
        assert packet[19:21] == (0x10000000 if step else 0x30000000, step)
        assert packet[-15] == {0x80000324:30, 0x8000035e:22}.get(quest,26)
        expires, remaining, retry, changed = struct.unpack_from('<IddI',struct.pack('<10I',*packet[-10:]))
        assert retry == (0 if step else 518400) and changed == 1
        if quest == 0x80000324 and step:
            assert expires and 0 < remaining <= 86400
        else:
            assert not expires and remaining == -1

    def trophy(r, mob, opened, created, give, xp, complete, returned, creature, definition, quest, amount):
        assert r[mob][0] == 0x10058 and creature in r[mob]
        iid = r[created][1:3]
        assert r[opened][1] == 0x820e005d and r[opened][20:22] == iid
        assert r[created][0] == 0x10058 and definition in r[created]
        assert r[give][1] == 0x820e0036 and r[give][38:40] == iid
        assert r[xp][1] == 0x82050011 and r[xp][14] == amount
        phase(r[complete], quest, 0)
        assert r[returned][1] == 0x820e005e and r[returned][32] == definition
        assert r[returned][38:40] == iid

    r = rows('pkt_2017-1-24_1485308826_log.pcap',
             [15912, 37503, 41843, 41847, 42200, 42201, 42220, 55352, 55422, 55423, 55437,
              52217,52220,52226,53367,55425,55660,55661,55716,55731,57235,57263,70573,70595,71759,71770,71773,
              74692,74722,78045,78068,79938,79969,81726,81727,95002,97195,97197,97198,
              59459,61616,61804,64541,64794,65804,65209,67672,67702,67703,67708,70855,70856,
              172981,174553,174587,174588,176750,186576,186626,186627,195170,195193])
    phase(r[15912], 0x80000324, 1)
    assert r[41843][1] == 0x82160016 and r[41843][13:15] == r[37503][1:3]
    assert r[42200][19] == 1
    phase(r[42220], 0x80000324, 2)
    trophy(r, 41847, 42200, 42201, 55352, 55422, 55423, 55437, 0x470027c7, 0x4700060e, 0x80000324, 170000)

    def completed(records, expected):
        for done, xp, amount, qid, level, table, cooldown, *key in expected:
            q=records[done]
            assert q[1] == 0x82130024 and q[11:14] == (0x80000000|qid,key[0] if key else 0xa8607cec,0x25000000|table)
            assert q[19:21] == (0x30000000,0) and q[-15]==level
            assert struct.unpack('<Idd',struct.pack('<5I',*q[-10:-5]))==(0,-1.,float(cooldown))
            assert records[xp][9]==0xdaa117f4 and records[xp][14]==amount

    def shown(records, created, offered, returned, definition):
        item=records[created]
        assert item[0]==0x10058 and definition in item
        assert records[offered][1]==0x820e0036 and records[returned][1]==0x820e005e
        assert records[returned][32]==definition
        assert item[1:3]==records[offered][38:40]==records[returned][38:40]

    shown(r,65209,67672,67708,0x47001ba5)
    for frames,cell,position in [([59459,61804,64794],0x0bf20100,(0.00603,-52.43613,101.04505)),
                               ([61616,64541,65804],0xd4900027,(88.69223,139.91634,90.0))]:
        for frame in frames:
            assert r[frame][0]==0x10086 and r[frame][6]==cell
            xyz=struct.unpack('<3f',struct.pack('<3I',*r[frame][7:10]))
            assert all(abs(x-y)<.00001 for x,y in zip(xyz,position))
    assert r[172981][1:3]==r[174553][38:40] and 0x470017ac in r[172981]
    assert [r[i][20] for i in [176750,186576,195193]]==[2,3,2]
    assert r[195170][35:37]==(6,6)
    completed(r,[(67703,67702,215000,0x38d,30,0x1812,518400),
                 (70856,70855,100000,0xb6,28,0x1603,72000,0xc9e4347f),
                 (174588,174587,200000,0x379,30,0x13d7,518400,0xdc005f6c),
                 (186627,186626,200000,0x37a,30,0x13d7,518400,0xdc003f6c)])
    jan21=rows('pkt_2017-1-21_1485054260_log.pcap',[48311,48312,71264])
    phase(jan21[71264],0x8000035e,1)
    grave=rows('pkt_2017-1-22_1485116763_log.pcap',
               [11281,11285,11701,11946,21412,21433,21448,94882,95071,95081,95083,95513,95965,95990,95991])
    # The arrival is independent of the Door creates. No observed crossing.
    assert grave[11281][0] == 0x10086 and grave[11281][6] == 0xde950035
    world = Path(__file__).resolve().parents[1]/'AC2E/emulator/content/tou-tou-v1.tsv'
    door = next(r.split('\t') for r in world.read_text().splitlines() if r.startswith('8140d70300000048'))
    for i in (11285,11946):
        obj = grave[i]
        assert (obj[0],obj[4],obj[24]) == (0x10058,0x1f00089b,0x47001176)
        assert obj[12] == int(door[3],16)
        assert struct.pack('<7I',*obj[13:20]) == struct.pack('<7f',*map(float,door[4:11]))
    assert grave[21412][1:3]==grave[21433][13:15]==grave[21448][17:19]
    assert grave[21448][16]==0x47001baa
    assert 0x470033ec in grave[94882] and grave[94882][12]==0xd68c0017
    offer,receipt=grave[95071],grave[95081]
    assert offer[1]==0x820e0036 and receipt[1]==0x820e005e
    assert offer[42:44]==grave[94882][1:3]==receipt[42:44]
    assert offer[38:40]==receipt[38:40] and offer[36]==receipt[36]==5 and receipt[32]==0x47001baa
    phase(grave[95083],0x8000035e,2)
    assert 0x470033e6 in grave[11701] and grave[11701][12]==0xdd94001d
    assert 0x470033e6 in grave[95513] and grave[95513][1:3]==grave[95965][13:15]
    completed(grave,[(95991,95990,15000,0x35e,22,0x1817,518400)])
    print('PASS Ero-Bal corpse, five-unit Give receipt, grave, trainer, journal, XP and retry')
    completed(jan21,[(48312,48311,22000,0xc8,23,0x1615,72000,0x1bb6efe0)])
    jan25=rows('pkt_2017-1-25_1485336630_log.pcap',[6509,6510,6517,23209,25186,25230,25233,25239])
    assert 0x470011dd in jan25[6517]
    shown(jan25,23209,25186,25239,0x47001ba3)
    completed(jan25,[(6510,6509,200000,0x37b,30,0x13d7,518400,0xdc001f6c),
                     (25233,25230,215000,0x38f,30,0x1816,518400)])
    completed(r,[(55661,55660,180000,0x31e,30,0x1503,0),
                 (71773,71770,50000,0x348,30,0x1505,0),
                 (81727,81726,100000,0x31c,30,0x1501,518400),
                 (97197,97195,180000,0x321,30,0x1506,259200)])
    assert r[52217][19:21]==(0x10000000,20)
    assert r[52220][1]==0x820e005e and r[52226][17:19]==r[52220][12:14]
    assert r[52220][38:40]==r[52226][1:3]
    assert r[97198][16]==0x47000538 and r[97198][19]==2000
    assert r[53367][20]==r[95002][20]==21
    assert r[55425][11]==0x8000031c and r[55425][20]==1
    for created, first, returned, consumed, definition in [
        (42201,74692,74722,78045,0x4700060e),
        (52226,55716,55731,57235,0x470014c2),
        (57263,70573,70595,71759,0x470014c6),
    ]:
        iid = r[created][1:3]
        assert definition in r[created]
        assert r[first][38:40]==r[returned][38:40]==r[consumed][38:40]==iid,hex(definition)
    assert r[78068][1:3]!=r[42201][1:3] and 0x4700060f in r[78068]
    assert r[78068][1:3]==r[79938][38:40]==r[79969][38:40]

    r = rows('pkt_2017-1-22_1485116763_log.pcap',
             [170334,170356,170359,185470,185732,185765,185768,185772,198222,209460,209575,209578,210485,243457,243459,243487,243495,
              191147,191445,202425,202490,211137,211215,211216,245765,247202,249230,249231,249964,250119,
              250149,250764,250765,250768,251966,251967,258759,258788,276139,279346,279347,280773,280859,
              283622,283625,283626,286319,286342,286343,286345,286348,288659,288673,288674,
              68942,68943,86519,96576,96602,96603,96606,96762,96801,112319,114099,114123,114124,
              114127,212453,212455,254600,254601])
    shown(r,86519,96576,96606,0x47001ba7)
    shown(r,86519,96762,96801,0x47001ba7)
    shown(r,112319,114099,114127,0x47001ba6)
    completed(r,[(68943,68942,15000,0x360,22,0x1819,518400),
                 (96603,96602,43000,0x363,25,0x1813,518400),
                 (114124,114123,43000,0x364,25,0x1814,518400),
                 (212455,212453,30000,0xc9,24,0x1616,72000,0xc2ca63d7),
                 (254601,254600,44000,0xca,25,0x1617,72000,0xbed0de0b)])
    print('PASS twelve island rewards, four returned relics and three Baishi round trips')
    phase(r[170334], 0x80000344, 1)
    phase(r[170356], 0x80000344, 2)
    assert r[185470][24:27] == (0x47001154,0xa6d91758,0x25001b44)
    assert r[185732][13:15] == r[185470][1:3] and r[185768][6] == 0x06f9021b
    assert r[210485][24:27] == (0x47001154,0x6d3a5847,0x25001b44)
    assert 0x47001110 in r[170359] and r[209460][13:15] == r[170359][1:3]
    assert r[209460][20:22] == r[209575][-2:]
    assert r[209575][20:22] == r[209578][1:3] and 0x4700184e in r[209578]
    assert r[243457][14] == 60000
    phase(r[243459], 0x80000344, 0)
    phase(r[243487], 0x80000342, 1)
    phase(r[243495], 0x80000342, 2)

    # All three departures land at the same bind point. The last is a
    # localized Lifestone recall, well away from the portal in room 015f.
    assert r[185765][6:11]==(0xc6ae000a,0x4205c929,0x4200dd0e,0x42b13061,0x117f7f7f)
    assert r[185772][1:3]==r[198222][1:3]!=r[210485][1:3]
    assert r[185772][24:27]==r[198222][24:27]==r[210485][24:27]
    assert r[185772][12:16]==r[198222][12:16]==(0x06f9021a,0xc21ffd56,0x422183ef,0x40a7fffe)
    assert r[210485][12]==0x06f9015f
    assert r[191147][6]==0x06f90299 and r[202425][6]==0x06f90298 and r[211137][6]==0x06f902a1
    assert r[211215][9:11]==(0x912eff1d,0x2500115a)
    assert r[191445][6:11]==r[202490][6:11]==r[211216][6:11] and r[211216][6]==0xcc8b0027
    completed(r,[(250765,250764,200000,0x374,29,0x1707,518400),
                 (251967,251966,43000,0x385,25,0x1716,518400),
                 (279347,279346,43000,0x346,25,0x1712,518400),
                 (283625,283622,130000,0x377,29,0x1718,518400),
                 (286348,286343,130000,0x376,29,0x1717,518400),
                 (288674,288673,43000,0x343,25,0x170f,518400)])
    assert r[245765][20]==r[276139][20]==11
    assert r[288659][35:37]==(10,10)
    assert r[249230][6:11]==(0x03d70102,0xc2d8434f,0xc2b3d247,0x430d566d,0x1f7f7f7f)
    assert r[250119][13:15]==r[249231][1:3] and r[249964][20]==5
    assert r[250149][6:11]==(0xc7a10007,0x41533e50,0x4309aa84,0x432cd349,0xd47f7f7f)
    for created,give,definition in [(247202,258759,0x185e),(258788,280773,0x185f),
                                    (250768,280859,0x1852),(283626,286319,0x184c)]:
        assert (0x47000000|definition) in r[created]
        assert r[created][1:3]==r[give][38:40],created
    assert 0x4700184f in r[286342] and 0x47001851 in r[286345]
    assert r[286342][1:3]!=r[286345][1:3]
    print('PASS ten island quest rewards, exchanges, arena travel and Sanctuary recall')

    r = rows('pkt_2017-1-25_1485393895_log.pcap', [59311,59883,59887,59896,63028,63038,63040,63049])
    assert r[59883][19] == 2
    assert r[59896][1] == 0x820a0009 and {0x25002c5a,0x25001715,0x2500058e}.issubset(r[59896])
    trophy(r, 59311, 59883, 59887, 63028, 63038, 63040, 63049, 0x47002da6, 0x47001858, 0x80000342, 60000)
    print('PASS Deacon shrine, Sanctuary, Hivekeeper and same-instance trophy returns')

    # Exclude multi-effect false positives by matching the ingredient IID
    # (not the workshop target) and identifying its recipe in the DAT.
    dye = rows('pkt_2017-1-29_1485726704_log.pcap', [7590,7625,7629,7711,7745,7782])
    assert dye[7625][1] == 0x820a0009 and dye[7625].count(0x414c08b6) == 2
    assert dye[7625][11:13] == dye[7629][14:16]
    for i in (7590,7629,7711,7745,7782):
        assert dye[i][1] == 0x82060012 and dye[i][-1] == 0x6f0056d0
    # Two supported effects appear together, but one modifies armor and
    # the other is an Adept bonus. Neither competes with the other.
    multi = rows('pkt_2017-1-30_1485835552_log.pcap', [7738,7771])
    for panel in multi.values():
        assert panel[1] == 0x820a0009 and panel[11:13] == (0x56746091,0x81300000)
        assert {0x25000890,0x2500175d,0x250012e1}.issubset(panel)
    print('PASS multi-effect panels identified separately from Minor and equal-stat ties')

    # Target selection (122761) is distinct from the Use that opens the corpse.
    r = rows('pkt_2017-1-12_1484260167_log.pcap', [122749, 122761, 122771, 122787, 122789, 122790])
    corpse = r[122749][1:3]
    assert r[122749][0] == 0x10058 and 0x47000539 in r[122749]
    assert r[122761][1] == 0x82120016 and r[122761][4:6] == corpse
    assert r[122771][:2] == (0x10053, 0x82160016) and r[122771][13:15] == corpse
    flag, contents, item = r[122787], r[122789], r[122790]
    assert flag[0] == 0x1006c and flag[1:3] == corpse and flag[4:6] == (0x2be, 1)
    assert contents[:2] == (0x10066, 0x820e005d) and contents[-2:] == corpse
    assert contents[19] == 1 and contents[20:22] == item[1:3]
    assert item[0] == 0x10058 and 0x47001c11 in item  # Tower Shield

    # These are Esprit and Acumen casts. Patched effect IDs alone would
    # misclassify the pair as two competing category 5007 modifiers.
    r = rows('player.buffs.himself.elog', [6, 13, 14, 16, 21, 34, 35, 37])
    for request, add, skill, effect, companion in [
        (6, 13, 0x29e, 0x6f0004ae, 0x6f002fd4),
        (21, 34, 0x29a, 0x6f0004aa, 0x6f002fd3),
    ]:
        assert r[request][1] == 0x8204000b and r[request][6] == skill
        assert r[add][1] == r[add + 1][1] == 0x82080017
        assert (r[add][-3], r[add + 1][-3]) == (effect, companion)
        assert r[add + 3][1] == 0x8214000d and r[add + 3][24] == skill


def minor_extractions(root):
    """Match sibling Minor recipes by source instance, result and Totem suffix."""
    outcomes = defaultdict(int)
    retried = False
    for date, stamp, last in [(13, 1484337616, 37433), (12, 1484260167, 67610)]:
        filename = f'pkt_2017-1-{date}_{stamp}_log.pcap'
        examined, rejected = {}, set()
        source = None
        for index, data in packets(root, filename, last):
            if len(data) < 8:
                continue
            op, fn = struct.unpack_from('<II', data)
            if source is None and fn not in (0x820a0009, 0x82060012):
                continue
            words = struct.unpack_from('<%dI' % (len(data)//4), data)
            if fn == 0x820a0009:
                examined[words[11:13]] = words
            elif (op, fn) == (0x10053, 0x82060012) and words[-1] in range(0x6f001081, 0x6f00108f, 2):
                assert source is None and words[13] == 1, index
                source, recipe = words[14:16], words[-1]
                panel = examined[source]
                assert panel.count(0x414c08b6) == 1, index
                start = panel.index(0x414c08b6)
                suffix, repeat = [t for t in panel[start:start+26] if t >> 24 == 0x25 and t != 0x25000011]
                assert suffix == repeat
                outputs, removed, notices = [], False, []
            elif source is not None:
                if op == 0x10058:
                    outputs.append(words)
                elif (op, fn) == (0x10066, 0x82050011) and words[9] in (0x8f4550fb, 0x8f4554ff, 0x8a19b545):
                    assert words[8] == 0xffff006a and words[10:] == (0x25001758, 0, 0, 1, 8)
                    notices.append(words[9])
                elif (op, fn) == (0x10066, 0x820e0058) and words[4:6] == source:
                    # Inventory removal precedes completion. Object destruction can follow it.
                    removed = True
                elif (op, fn) == (0x10066, 0x8206001c):
                    status = words[6]
                    assert notices == {0: [0x8f4550fb], 40025: [0x8a19b545], 40018: []}[status], index
                    assert words[-1] == recipe and removed == (status != 40018), index
                    if status == 0:
                        output, = outputs
                        assert output[1:3] != source and suffix in output
                        totem = 0x47000cc7 if recipe >= 0x6f001087 else 0x47000ccb
                        assert totem in output[15:28], index
                        retried |= source in rejected
                    else:
                        assert not outputs
                        if status == 40018:
                            rejected.add(source)
                    outcomes[status] += 1
                    source = None
        assert source is None
    assert retried and outcomes == {0: 13, 40025: 2, 40018: 1}, outcomes
    print('PASS 16 single-effect Minor attempts, 13 matching Totems, 2 failures and a rejected item later reused')


def references(root):
    journal, rewards, learned = defaultdict(list), {}, []
    for day, stamp, updates, receipts in SOURCES:
        filename = f'pkt_2017-1-{day}_{stamp}_log.pcap'
        frames = set(updates)
        for x,g in receipts:
            frames.add(x)
            if g is not None:
                frames.add(g)
        if 5713 in frames:
            frames.update([5705,5711,5990])
        if day == 19:
            frames.update([10400,11015,12208])
        if day == 18:
            frames.update([88186,88197])
        found = {}
        for i,b in packets(root, filename, max(frames)):
            if i not in frames:
                continue
            w = struct.unpack_from(f'<{len(b)//4}I',b)
            found[i] = w
            if i in updates:
                # gmQuestInfo::StreamPack 0060AF00. Variable-size journal StringInfo.
                assert w[:2]==(0x10066,0x82130024) and w[10]==0xffff00a0
                expires, remaining, retry, changed = struct.unpack_from('<IddI',b,len(b)-40)
                journal[w[11]].append((w[20],w[19],w[-15],bool(expires),bool(changed),w[-1],retry,remaining))
            elif day==19:
                assert w[1]==0x8206001b
                learned.append(PRACTICE[w[-1]])
        assert frames==found.keys()
        if day==18:
            give,ack=found[88186],found[88197]
            assert give[1]==0x820e0036 and ack[1]==0x820e005e and give[22]==ack[22]==36
            assert give[38:40]!=ack[38:40]  # split leaves the original with the player
        if 5713 in updates:
            give,ack,potion=found[5705],found[5711],found[5990]
            assert give[1]==0x820e0036 and ack[1]==0x820e005e
            assert give[22]==ack[22]==36 and give[38:40]==ack[38:40]
            assert ack[32:34]==(0x47000607,1)
            assert (potion[0],potion[4],potion[16],potion[19])==(0x10058,0x1f000a06,0x47000b3e,1)
        for x,g in receipts:
            xp=found[x]
            assert xp[1]==0x82050011 and xp[9]==0xdaa117f4 and xp[19]==0x250017c8
            if g is None:
                rewards[found[x+1][11]]=(xp[18],xp[14],0)
                continue
            gold=found[g]
            assert gold[0]==0x10058 and gold[16]==0x47000538
            rewards[found[x+1][11]]=(xp[18],xp[14],gold[19])
    assert len(journal)==10 and len(rewards)==7 and len(learned)==3
    return journal,rewards,learned


def verify(run, journal, rewards, learned):
    summary=json.loads((run/'result.json').read_bytes())
    assert summary['status']=='PASS'
    rows, skills, titles = defaultdict(list), [], []
    gains={0x12c:[],0xc1c:[]}
    for path in sorted(run.glob('peer-*.json'), key=lambda p:int(p.stem.split('-')[-1])):
        totals={}
        for e in json.loads(path.read_bytes()):
            if e['event']=='quests' and not e['replace']:
                for q in e['items']:
                    d=q['id']
                    if d not in journal or len(rows[d])==len(journal[d]):
                        continue
                    if e['update']==0x20000000:
                        continue  # extra item guidance, no phase change
                    rows[d].append(tuple(q[k] for k in ('phase','status','level','expires','changed'))+
                                   (e['update'],q['retry'],q['remaining']))
            elif e['event']=='craft_registry' and not e['replace']:
                skills.extend(d for d in e['recipes'] if d in PRACTICE.values())
            elif e['event']=='chat' and e['text'].get('key')==0xdaa117f4:
                xp,name=e['text']['variables'][:2]
                if name['text']['table']==0x250017c8:
                    titles.append((name['text']['key'],int(xp['value'])))
            elif e['event']=='quality' and e['key'] in gains:
                k,v=e['key'],int(e['value'])
                if k in totals and v>totals[k]:
                    gains[k].append(v-totals[k])
                totals[k]=v
    assert skills==(learned if summary['later'] else []),skills
    for did,expected in journal.items():
        if did not in rewards and not summary['later']:
            assert not rows[did]
            continue
        assert len(rows[did])==len(expected),(hex(did),rows[did])
        for row,ref in zip(rows[did],expected):
            assert row[:-1]==ref[:-1],(hex(did),row,ref)
            if row[0]==2:
                assert 0<row[-1]<=expected[0][-1]
            else:
                assert row[-1]==ref[-1],(row,ref)
    expected=[rewards[d] for d in summary['quests']]
    assert titles==[(key,xp) for key,xp,gold in expected],titles
    assert gains[0x12c][:len(expected)]==[xp for _,xp,_ in expected],gains
    assert gains[0xc1c]==[gold for _,_,gold in expected if gold],gains
    print('PASS',run.name,'Kanten journal, XP and gold, Drudge announcements',len(skills))


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('captures',type=Path)
    parser.add_argument('runs',nargs='+',type=Path)
    args=parser.parse_args()
    check_packet_identity(args.captures)
    minor_extractions(args.captures)
    refs=references(args.captures)
    for run in args.runs:
        verify(run,*refs)
