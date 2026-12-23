"""Compare AC2E mission runs with the reassembled January 2017 records.

Usage: test_warder_mission_captures.py Saved/PacketCorpus/extracted <run dirs...>
The captures stay local. Checks journal, cache, spawn and story fields, excluding per-session handles.
"""
import argparse
import json
import math
from pathlib import Path
import struct

from test_warder_captures import read, journal, word, packets


def paired_positions(root, day, stamp, members, checks):
    """Last observed relative locations. The quest update does not carry a radius."""
    last = {}
    file = f'pkt_2017-1-{day}_{stamp}_log.pcap'
    for i, b in packets(root, file, max(checks)):
        if len(b) >= 40 and word(b, 0) == 0x10086 and word(b, 2) == 0x21300000:
            last[word(b, 1)] = struct.unpack_from('<I3f', b, 24)
        if i in checks:
            qid, distance = checks[i]
            assert journal(b)[0] == qid
            a, c = (last[mid] for mid in members)
            assert a[0] >> 16 == c[0] >> 16
            assert abs(math.dist(a[1:], c[1:]) - distance) < .15, (stamp, i, a, c)


def credit_reference(root):
    party = (0x7c7d, 0xe205)
    paired_positions(root, 18, 1484775789, party, {
        21365:(0x400000d5,1.46), 39888:(0x400000d5,1.03), 44137:(0x4000010d,2.25)})
    paired_positions(root, 18, 1484774003, party, {
        142573:(0x400000d5,1.38), 160292:(0x400000d5,1.03), 164422:(0x4000010d,2.25)})
    # Emerald Mines is supporting evidence for a longer range on shared kills.
    for stamp, event in [(1485557660,132531),(1485555779,100813)]:
        paired_positions(root, 27, stamp, (0xdfd,0xa40c), {event:(0x4000018b,60.7)})


def verify_routes(table):
    lines = (Path(__file__).resolve().parents[1] / 'AC2E/emulator/content/portal-routes.tsv').read_text().splitlines()
    rows = {int(line.split('\t')[0],16):line.split('\t') for line in lines if line.startswith('8140')}
    for key, b in table.items():
        row = rows[key if key > 255 else 0x8140d50100000000 + key]
        cell, x, y, z, motion = struct.unpack_from('<I3fI', b, 24)
        assert word(b,0)==0x10086 and cell==int(row[6],16)
        if key==0x28:
            # Arwic starts over a meter in the air, then falls to terrain.
            # Keep the server's X/Y and facing but check the settled Z separately.
            assert math.dist([x,y],list(map(float,row[7:9])))<.002
            assert 1.18<z-float(row[9])<1.21
        else:
            assert math.dist([x,y,z],list(map(float,row[7:10])))<.002, key
        assert int(row[10]) == motion >> 24, key


def return_sources(room,story,tunnels,sql):
    # The server destination isn't in a CREATE. Verify object identity against
    # the captures and treat the separate historical pads as inferences.
    evidence=[
        (0x8140d50100000027, room[112571], 0x4007f30000000011, 0x4d3db83c, 136,
         'dng-hum-4b-warderhideout-exit', 'Exit to Surface from Warder Cache'),
        (0x8140d42ccf270c40, tunnels[16], 0x4000a70000000021, 0x8fe5c6ee, 156,
         'dng-isle-of-tears-underground-tunnels-exit', 'Exit to the Isle of Tears'),
        (0x8140d5010000000b, story[1577], 0x4001ac0000000007, 0x1becabcf, 108,
         'dng-hum-2l-vaultdungeon-exit', 'Surface Exit')]
    routes=Path(__file__).resolve().parents[1]/'AC2E/emulator/content/portal-routes.tsv'
    table={int(line.split()[0],16):line.split() for line in routes.read_text().splitlines() if line.startswith('8140')}
    source=sql.read_text(encoding='utf-8-sig',errors='replace').splitlines() if sql else []
    for target,b,iid,key,pad,label,name in evidence:
        row=table[target]
        assert word(b,0)==0x10058 and struct.unpack_from('<Q',b,4)[0]==iid
        assert word(b,4)==0x1f00031e and word(b,25)==key
        assert word(b,24)==(0x47001451 if pad==156 else 0x47001154)
        assert word(b,26)==(0x2500158c if pad==156 else 0x25001b44)
        assert word(b,12)==int(row[2],16)
        assert math.dist(struct.unpack_from('<3f',b,52),list(map(float,row[3:6])))<.001
        if not sql:
            continue
        prefix=f"({pad},'{label}:',"
        line,=[x for x in source if x.startswith(prefix)]
        fields=line[len(prefix):].split(',')
        assert int(fields[0])==int(row[6],16) and fields[8]=='1'
        x,y,z,w,qx,qy,qz=map(float,fields[1:8])
        assert math.dist([x,y],list(map(float,row[7:9])))<.001
        assert 0<=z-float(row[9])<.5 and qx==qy==0
        # Clockwise from +Y, truncated to the high byte of the motion word.
        heading=int((math.atan2(-qz,w)*255/math.pi)%255)
        assert heading==int(row[10]),(target,heading)
    # Confirm the shared Esper landing directly from the shard arrival.
    verify_routes({0x0b:story[3286]})
    return {key:(packet,name) for key,packet,_,_,_,_,name in evidence}


def item_effects(root):
    # Match the instance on the Examine panel to the source of an actual
    # WM_Effect add, never just to a nearby use or another item of that type.
    crones=[(56383,56479,0x470022f1),(58627,58906,0x470022f0),
            (59123,59333,0x470022ea),(136268,136448,0x470022ef)]
    checks=[
        (20,1484948355,[(110046,110134,0x9ac,9),(147079,147115,0xa18,59),(177154,177168,0xa18,88)]),
        (20,1484979989,[(42760,42787,0x9ac,21)]),
        (19,1484860325,[(15689,15695,0xa1c,81)]),
        (10,1484095101,[(94608,94679,0xa00,1)]),
        (16,1484598119,[(62142,62155,0xa00,1)])]
    for day,stamp,pairs in checks:
        indexes=[n for a,b,_,_ in pairs for n in (a,b)]
        if stamp==1484948355:
            indexes.extend([110020,110135]+[n for a,b,_ in crones for n in (a,b)])
        captures=read(root,day,stamp,indexes)
        for panel,add,key,expected in pairs:
            item=captures[panel]
            buff=captures[add]
            assert word(item,1)==0x820a0009 and word(buff,1)==0x82080017
            assert len(buff)==192 and word(buff,9)==0x14e0000 and word(buff,10)==26
            assert item[44:52]==buff[116:124] and word(buff,45)==0x70000000+key
            assert word(buff,34)==word(buff,47)
            spellcraft=item.index(struct.pack('<II',0x416aff79,0x25000011))
            assert word(item,spellcraft//4+6)==expected==int(struct.unpack_from('<f',buff,76)[0])
            if key==0x9ac:
                assert buff[60:68]==buff[116:124] and word(buff,31)==0xc1 and word(buff,17)==0x7f7fffff
            else:
                assert word(buff,31)==0x42 and struct.unpack_from('<f',buff,68)[0]=={0xa00:120,0xa18:30,0xa1c:300}[key]
        if stamp==1484948355:
            equip=captures[110135]
            assert captures[110020][4:12]==equip[56:64]==captures[110134][116:124]
            assert word(equip,1)==0x820e0051 and word(equip,24)==0 and word(equip,26)==0x400
            for create,impact,entity in crones:
                body,story=captures[create],captures[impact]
                assert word(body,0)==0x10058 and struct.pack('<I',entity) in body
                assert word(story,0)==0x100a8 and story[20:28]==body[4:12] and word(story,7)==0x730


def reference(root,sql=None):
    item_effects(root)
    credit_reference(root)
    library=dict(packets(root,'cragstone.excavation.library.exit.elog',43))
    assert word(library[29],6)==0x05f90150 and word(library[40],1)==word(library[29],1)
    assert word(library[38],1)==0x8212001b
    assert library[40][24:40]==library[43][12:28]
    mines=read(root,29,1485732337,[176050,176573,176603,176609,176611,176612,176643,192095,199728])
    assert word(mines[176609],1)==0x8212001b and word(mines[176643],0)==0x1008e
    assert mines[176611][24:36]==mines[176643][12:24]
    assert abs(struct.unpack_from('<f',mines[176643],24)[0]-166.6725)<.02
    room=read(root,10,1484095101,[96628,112434,112571])
    assert word(room[96628],25)==0xc001c713 and word(room[112571],25)==0x4d3db83c
    assert word(mines[176050],25)==0xf429030c
    giver = read(root, 18, 1484775789, [
        21354, 21365, 30589, 35055, 39831, 39888, 39892, 44113, 44137, 44144, 44145, 44149, 44153])
    assert [word(giver[i],1) for i in (21354,39831,39892,44113)] == [0x82160016,0x82160016,0x820e005e,0x820e0036]
    assert giver[35055][4:12] == giver[39831][52:60] == giver[39892][152:160] == giver[44113][152:160]
    assert word(giver[39892],32)==0x47001b8a and word(giver[44153],16)==0x4700111a
    camp = read(root, 22, 1485105947, [103, 229, 291, 292, 315, 406, 410, 412])
    intro = read(root, 22, 1485106531, [264])
    fort = read(root, 22, 1485106933, [2836, 8810, 11975, 11976, 11977, 11979])
    raid = read(root, 18, 1484774003, [
        98885, 118970, 118978, 118984, 118985, 20173, 25522, 25603, 31194, 31198, 31199, 31200, 104073, 118722, 118727, 164422, 164437, 164478, 164487, 164491,
        104078, 108882, 109036, 110303, 118725, 118726, 118728, 142570,
        142571, 142573, 160292, 164433, 164436])
    # Tie the return to the exact portal object rather than a later recall.
    for log,create,use,transit,reply in [(mines,mines[176050],176573,176603,176612),
                                         (raid,room[96628],118970,118978,118984)]:
        assert word(log[use],1)==0x82160016 and word(log[transit],1)==0x82120020
        assert word(log[reply],1)==0x82160021
        assert create[4:12]==log[use][52:60]==log[reply][56:64]
    hunt = read(root, 20, 1484948355, [
        103048, 108033, 110001, 110012, 110014, 110018, 110019, 110020, 110021, 110022,
        110083, 110088, 110091, 110094, 110104, 110110, 119514, 119516, 119518,
        54048, 54049, 62208, 62855, 78123, 78151, 78152, 107058, 107291,
        113191, 120993, 113227, 117096, 117567, 125299, 150778, 150779])
    story = read(root, 22, 1485105545, [122,1577,2675,3030,3245,3265,3271,3286,3365])
    verify_routes({0x81409716421427a3:library[40], 0x8140d98000000101:mines[199728],
                   0x8140d98000000102:mines[192095], 0x8140d97000000102:raid[98885],
                   0x26:room[112434], 0x28:mines[176611]})
    verify_routes({0x26:raid[118985]})
    verify_routes({1:hunt[113191], 4:hunt[120993], 0x8140d60000001001:giver[30589],
                   0x8140a0b0f886ea41:story[122], 9:story[2675], 10:story[3030], 0x8140fc1000aea451:story[3286]})
    assert word(story[3265],1)==0x82130023 and word(story[3265],8)==0x4000000b
    assert word(story[3271],1)==0x82130021 and word(story[3365],1)==0x82130013
    assert story[3271][24:]==story[3365][24:]
    assert word(raid[164478],1)==0x82160016 and word(raid[164491],16)==0x4700111a
    assert [word(hunt[i],1) for i in (110001,110012,110014,110104,110110)]==[
        0x82160016,0x820e005d,0x820e0058,0x820e006a,0x820e000c]
    assert word(hunt[110012],13)==5 and word(hunt[110104],34)==4
    for i,did in enumerate((0x47001c32,0x47000df4,0x470010a4,0x47000ded,0x47000df6)):
        assert struct.pack('<I',did) in hunt[110018+i]
    balances=[word(hunt[i],2) for i in (108033,110083,110088,110091,110094)]
    assert [b-a for a,b in zip(balances,balances[1:])]==[17,13,2,1]
    assert word(hunt[110104],16)==balances[-1]-balances[0]
    assert word(hunt[119514],1)==0x890757eb
    assert all(struct.pack('<I',0x4700080e) in hunt[i] for i in (119516,119518))
    vault = read(root, 16, 1484598119, [57925, 61625, 61989])
    assert word(hunt[78123], 1)==0x820e0036 and struct.pack('<I',0x2004f) in hunt[78123]
    assert word(hunt[107058], 1) == 0x82060012 and struct.unpack_from('<I', hunt[107058], -4)[0] == 0x6f0002be
    assert struct.unpack_from('<f', camp[406], 68)[0] == 10800
    assert struct.pack('<I', 0x6f001a9f) in camp[406]
    assert [word(m, 14) for m in (camp[410], fort[11976], raid[118725], raid[142570],
                                  raid[164433], hunt[78151], hunt[150778])] == [
                                      1000, 1700, 1500, 600, 4000, 13000, 5000]
    companion = read(root,16,1484598119,[41451])
    assert math.dist(struct.unpack_from('<3f',companion[41451],28),
                     struct.unpack_from('<3f',mines[176611],28))<.01
    return {
        'returns': return_sources(room,story,dict(packets(root,'isle.of.tears.elog',16)),sql),
        'library': [camp[i] for i in (103, 229, 291, 292, 315, 412)],
        'fort': [intro[264], fort[2836], fort[8810], fort[11975], fort[11977], fort[11979]],
        'esper': story[3271], 'gold': balances[-1]-balances[0],
        'party': [raid[31194],raid[31199]]*2 +
                 [giver[i] for i in (21365,39888,44137,44144,44145,44149)] +
                 [raid[i] for i in (142573,160292,164422,164436,164437,164487)],
        'raid': [raid[i] for i in (20173,25522,25603,31194,31198,31199,31200,104073,104078,108882,109036,110303,118722,118726,118727,118728,
                                  142571, 142573, 160292, 164422, 164436)] + [giver[44145],giver[44149]] +
                [hunt[i] for i in (54048, 54049, 62208, 62855, 78152, 150779)],
        'positions': {0x26:room[96628], 0x27:room[112571], 0x28:mines[176050], 7:giver[35055],16:hunt[103048],17:hunt[119516],18:hunt[119518],1: hunt[107291], 3: hunt[113227], 4: hunt[117096], 5: hunt[117567],
                      12: hunt[125299], 9: vault[61625], 10: vault[61989],
                      0x8140a0b0f886ea41: vault[57925]},
    }


def compare(run, ref):
    result = json.loads((run / 'result.json').read_bytes())
    assert result['result'] == 'PASS'
    route = result['route']
    rows = {int(f[0], 16): f for line in (run / 'prepared.tsv').read_text().splitlines()
            if line.startswith('8140') for f in [line.split('\t')]}
    for key, b in ref['positions'].items():
        row = rows[key if key > 255 else 0x8140d50100000000 + key]
        cell, x, y, z = struct.unpack_from('<I3f', b, 48)
        # First helper moved 50 cm to clear collision in all three DATs.
        if key==17:
            x+=.5
            z=122.5
        assert cell == int(row[3], 16) and math.dist([x, y, z], list(map(float, row[4:7]))) < .002, key
    events = [e for path in sorted(run.glob('peer-*.json'), key=lambda p:int(p.stem.split('-')[1])) for e in json.loads(path.read_bytes())]
    for target,(packet,name) in ref['returns'].items():
        assert rows[target][-1]==name,(target,rows[target])
        if ('fort' if target==0x8140d42ccf270c40 else 'returns')!=route:
            continue
        portals=[e for e in events if e['event']=='object' and e['id']==str(target)]
        assert portals and all(p['name']['literal']==name for p in portals)
        expected={0x8140d50100000027:0x91990017,0x8140d5010000000b:0x62a1002d,0x8140d42ccf270c40:0x80a1001c}
        assert any(e['event']=='position' and e['id']=='1' and e['cell']==expected[target] and e['contact'] for e in events)
    if route=='returns':
        assert [e['active'] for e in events if e['event']=='portal_space']==[True,False]*10
        arrivals=[e for e in events if e['event']=='position' and e['id']=='1']
        assert [e['teleport'] for e in arrivals]==list(range(1,11))
        assert [e['cell'] for e in arrivals]==[0x07f30105,0x07f3013c,0x91990017,0x91990017,
                        0x91990017,0x76b80027,0x62a1002d,0x05f90101,0x76a80025,0x78a5001e]
        print('PASS', run.name, '10 portal transitions')
        return
    if route.startswith('cache'):
        cache = 0x8140d50100000000 + int(route[-2:], 16)
        batch, = [e for e in events if e['event']=='inventory_bulk' and e['id']==str(cache)]
        assert not batch['remaining']
        # The server assigns permanent item IDs on pickup. Check that duplicate
        # templates remain distinct and survive restart with the same art.
        if not batch['transmute']:
            picked = {e['source_item']:e['id'] for e in events if e['event']=='inventory_acquired'
                      and e.get('from')==str(cache) and e['owner']==batch['owner']}
            assert set(picked)==set(batch['items']) and len(set(picked.values()))==len(picked)
            def objects(stream, owner):
                return {e['id']:(e['entity'],e['visual']['did'],e['quantity'],(e.get('name') or {}).get('literal')) for e in stream
                        if e['event']=='object' and e.get('container')==owner}
            opened = objects(events, str(cache))
            before, after = [objects(json.loads((run / f'peer-{i}.json').read_bytes()), batch['owner'])
                             for i in (1,2)]
            for src, dest in picked.items():
                assert opened[src][3] and opened[src]==before[dest]==after[dest], (src,dest)

        if result.get('opening')==110012:
            slots=[e['equipped'] for e in events if e['event']=='inventory_result' and 'equipped' in e]
            assert slots==[0x400,0],slots
            active=[x for e in events if e['event']=='status_effects' for x in e.get('effects',[]) if x['did']==0x700009ac]
            assert len(active)==2 and all(x['flags']==0xc1 and x['duration']>1e35 for x in active)
        if 'opening' in result:
            data=Path(__file__).resolve().parents[1]/'AC2E/emulator/content/order-caches-v1.json'
            sample,=[b for b in json.loads(data.read_bytes())['bundles'] if b['opening']==result['opening']]
            assert not batch['transmute'] and len(batch['items'])==len(sample['items'])
        elif result.get('mix') and route=='cache22':
            assert not batch['transmute'] and len(batch['items'])==7
            assert len({v[3] for v in opened.values()})==7
        elif result.get('mix'):
            assert batch['transmute'] and batch['gold']==42 and len(batch['items'])==7
        elif route in ('cache21','cache22'):
            assert batch['transmute'] and batch['gold']==(33 if route=='cache21' else 131)
        else:
            assert not batch['transmute']
            assert len(batch['items']) in {'cache23':(5,6,7),'cache24':(7,),'cache25':(5,)}[route]
            data=Path(__file__).resolve().parents[1]/'AC2E/emulator/content/order-caches-v1.json'
            t=json.loads(data.read_bytes())
            focus=set(t['armor' if route=='cache23' else 'trinkets'])
            expected={(d,v) for a,b,x,y in t['items'] if a in focus for d,v in ((a,x),(b,y))}
            count=sum(opened[i][:2] in expected for i in batch['items'])
            assert [len(batch['items']),count] in [s[1:] for s in t['armor_samples']]
        print('PASS', run.name, 'cache bulk result')
        return
    if route=='raid':
        sale,=[e for e in events if e['event']=='inventory_bulk' and e['transmute'] and e['id']==str(0x8140d50100000010)]
        assert sale['gold']==ref['gold'] and len(sale['items'])==4 and not sale['remaining']
    if route == 'vault':
        b=ref['esper']
        scene,=[s for e in events if e['event']=='story_scenes' for s in e['scenes']]
        assert scene['id']==word(b,10) and scene['act']==word(b,14)
        assert len(scene['frames'])==word(b,18)==15
        patched=scene['frames'][0]['voice']==0x2c00018b
        for i,f in enumerate(scene['frames']):
            off=(19+i*12)*4
            _,n,seconds,picture,audio,voice,key,table,_,_,tracks=struct.unpack_from('<IId8I',b,off)
            assert (f['number'],f['duration'],f['tracks'],f['audio'],f['text']['key'])==(n,seconds,tracks,audio,key)
            if patched:
                assert (f['video'],f['voice'])==(picture,voice)
            else:
                assert bool(f['video'])==bool(picture) and f['voice']==(0x2c000168 if voice else 0)
        # The placement captures have no 0x40000038 journal. Check the
        # DAT objective separately, without labeling the reward as captured.
        phases = [q['phase'] for e in events if e['event']=='quests' and not e['replace']
                  for q in e['items'] if q['id']==0x40000038]
        assert phases == [1, 0] and result['xp_delta']==831
        print('PASS', run.name, 'vault positions, DAT objective and 15 captured scene frames')
        return
    expected = [journal(b) for b in ref[route]]
    ids = {x[0] for x in expected}
    actual = [(q, e['update']) for e in events if e['event']=='quests' and not e['replace']
              for q in e['items'] if q['id'] in ids]
    assert len(actual) == len(expected), (route, len(actual), len(expected))
    for (q, reason), (qid, row, remaining, retry) in zip(actual, expected):
        fields = q['phase'], q['status'], q['level'], q['expires'], q['changed'], reason
        assert (q['id'], fields) == (qid, row), (hex(qid), row, fields)
        assert q['retry'] == retry, (hex(qid), q['retry'], retry)
        if remaining < 0 or q['phase'] == 1:
            assert q['remaining'] == remaining
        else:
            assert 0 < q['remaining'] <= 172800
    print('PASS', run.name, len(actual), 'journal transitions')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('root', type=Path)
    parser.add_argument('runs', nargs='+', type=Path)
    parser.add_argument('--telepads',type=Path,help='Local Pyreal 2017 SQL export for the three inferred returns')
    args = parser.parse_args()
    ref = reference(args.root,args.telepads)
    for run in args.runs:
        compare(run, ref)
