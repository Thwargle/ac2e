"""Verify the AC2E lesson catalog against original and patched local data."""
import argparse
import json
import re
from pathlib import Path
import struct
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / 'AC2E/emulator/tools'), str(ROOT / 'Tools/AC2')]
from craft_catalog import graph
from dat_probe import Archive
from import_audited_population import ContentProfile, localized_name
from population_probe import Reader, entity

MIRRORS = {
     0x5bcb:0xe9f, 0x5bcc:0xf07, 0x5c64:0xef8, 0x5c65:0xefa, 0x2843:0x1070,
     **dict(enumerate([0xef2,0xeee,0xeec,0xef0],0x5bbd)),
     **dict(enumerate([0xf13,0xf09,0xf11,0xf0f,0xf0d,0xf05,0xf0b],0x5bc4)),
}
SKILLS = {0x5bb4:0x691,0x5bb5:0x692,0x282d:0x6a6,0x2857:0x6a7}


def state(dat, did):
    return graph(dat.read(did), did)


def curve(dat, did):
    g=state(dat,did)
    f=g[0]['slots']
    if g[0]['package']==0x1e5:
        return g[f[0]]['list']
    assert g[0]['package']in (0x331f,0x1b8e)
    return [0]*f[0]+g[f[2]]['list']


def check_recipe(dat, g, recipe):
    f=g[0]['slots']
    def values(index, fallback):
        result = [fallback] if index==0xffffffff else curve(dat,g[index]['did'])
        if recipe['kind']=='extract' and len(result)==150:
            result.append(result[-1])
        return result
    assert (f[13],f[21])==(recipe['minimum'],recipe['maximum'])
    assert values(f[3],f[29])==recipe['difficulty']
    assert values(f[1],f[34])==recipe['cost']
    for node,ingredient in zip(g[f[7]]['list'],recipe['ingredients'],strict=True):
        row=g[node]['slots']
        assert (row[0],row[4])==(ingredient['ordinal'],ingredient['minimum'])
        assert values(row[18],row[12])==ingredient['quantities']
        if f[11]==recipe['skill']:
            assert [d for d,v in g[row[6]]['pairs'] if d==v]==ingredient['choices']
    if recipe['kind']=='extract':
        major=recipe['minimum']==20
        patched=f[11]!=recipe['skill']
        assert g[0]['package']==((0x1b07 if major else 0x1b08) if patched else (0x368a if major else 0x368b))
        assert g[f[31]]['did']==(0x6f000efb if patched else recipe['workshop'])
        ids=[g[g[n]['slots'][6]]['pairs'] for n in g[f[7]]['list']]
        idol=0x470008d9 if patched else 0x47000f74
        assert not ids[0] and [idol,idol] in ids[1] and len(ids[1])==(11 if major else 10)
        for _,branch in g[f[5]]['pairs']:
            for _,result in g[g[branch]['slots'][2]]['pairs']:
                ops=[g[n] for n in g[g[result]['slots'][0]]['list']]
                assert sorted(o['slots'][0] for o in ops if o['package']==0x13f)==[1,2,3,4]
        return
    branch=dict(g[f[5]]['pairs'])[0x40000000]
    products=sorted(g[g[branch]['slots'][2]]['pairs'])
    for (threshold,node),output in zip(products,recipe['outputs'],strict=True):
        assert struct.unpack('<f',struct.pack('<I',threshold))[0]==output['threshold']
        if f[11]==recipe['skill']:
            assert [g[i]['slots'][2] for i in g[g[node]['slots'][0]]['list']
                    if g[i]['package']==0x144]==[output['item']]


def verify_armor(dat,patched):
    from import_skill_effects import objects, struct_fields, value_rows
    table=state(dat,0x6f000005 if patched else 0x6f002fb9)
    row,high,low=table[0]['slots']
    assert (high,low)==(500,0xfffffe0c)
    chance=struct.unpack('<1001f',struct.pack('<1001I',*table[row]['list']))
    content=ROOT/'AC2E/emulator/content'
    assert list(chance)==json.loads((content/'professions-v1.json').read_bytes())['success']
    assert chance[500]==80 and chance[511]==90.5 and chance[529]==99.5
    assert all((x*2).is_integer() for x in chance)
    for code,lo,hi in [(0x979,1,1),(0x2365,2,2),(0x97d,3,3),(0x97b,4,5),(0x97c,5,7)]:
        key=0x202a if patched and code==0x2365 else code
        raw,nodes=objects(dat.read(0x70000000+key))
        w=list(raw)
        fields=struct_fields(w,nodes[0][1])
        assert fields[3] == 6 and fields[34] == 5002
        start = nodes[fields[30]][1]
        assert w[start+2:start+5] == [0xffff000a, 1, 0x40262]
        if patched:
            from recover_armor_magic import TABLES
            assert any(k in w and v==code for k,v in TABLES.items())
        for _,off in nodes:
            if off+2<len(w) and w[off+2]==0x1b8d0000:
                w[off+2]=0x31ed0000
        assert value_rows(w,nodes,fields[36])==[(0,lo),(50,hi)]
        assert value_rows(w,nodes,fields[31])==[(0,1)]
    print('PASS five armor rating effects, spellcraft ranks and all 1,001 chance values')


def check_extraction_branches(dat, did):
    # Each spinner branch has exactly one weighted result. Its action
    # plays success/failure FX. There is no list of source spell weights.
    g = state(dat, did)
    branches = dict(g[g[0]['slots'][5]]['pairs'])
    assert set(branches) == {0x3f800000, 0x3f8147ae, 0x3ffeb852, 0x40000000}
    for band, node in branches.items():
        success = band != 0x3f800000
        thresholds, _, results = g[node]['slots']
        assert g[thresholds]['list'] == [0x447a0000]  # one threshold, 1000
        (threshold, result), = g[results]['pairs']
        assert threshold == 0x447a0000
        ops, flag, weight, _ = g[result]['slots']
        assert (flag, weight) == (0x3f800000 if success else 0, threshold)
        operations = [g[i] for i in g[ops]['list']]
        # Full recipes identify the one/all outcome, independently of the
        # effect that plays. The short template lacks this message.
        if did != 0x6f00fe04:
            message, = [o for o in operations if o['package'] == 0x147]
            text = g[message['slots'][0]]
            minor = g[0]['package'] in (0x1b08, 0x368b)
            expected = (0x8f4550fb if minor else 0x8f4554ff) if success else 0x8a19b545
            assert text['native'] == 106 and text['string'][0] == expected, (hex(did), text)
        # 013e and 013c identify input ordinal one and the current band.
        # The float here is not a weight per enchantment on the item.
        choice, = [o for o in operations if o['package'] in (0x13e, 0x13c)]
        assert choice['package'] == (0x13e if success else 0x13c)
        assert tuple(choice['slots']) == (1, band)
        action, = [o for o in operations if o['package'] == 0x143]
        chance, ref, _, _ = action['slots']
        assert chance == 0x3f800000
        effect = dat.read(g[ref]['did'])
        assert struct.unpack_from('<I', effect, 64)[0] == (0x4100051e if success else 0x4100051c)


def check_claw_sequences(directory, patched, legacy):
    from import_skill_effects import objects, struct_fields, list_items, floating
    dat = Archive(directory/'portal.dat')
    def words(did):
        b = dat.read(did)
        return struct.unpack_from(f'<{len(b)//4}I', b)

    def labels(did):
        r = Reader(dat.read(did))
        r.word()
        r.word()
        table = {}
        for _ in range(r.word()):
            key = r.word()
            table[key] = r.string(1)
            r.align()
        return table

    families = labels(0x2300010f if patched else 0x23000121)
    assert (families[2],families[3]) == ('Decay','Martial')
    parents = labels(0x2300005e)
    assert (parents[1],parents[17]) == ('RHand','LHand2')
    assert labels(0x23000003)[0x200] == 'Unarmed'
    mode = 0x4100000f
    if not legacy:
        for key in ((0x184f,0x1851) if patched else (0x46a4,0x46a5)):
            w = words(0x81000000 | key)
            assert {(0x114,1),(0x115,17),(0x113,0xc0),(0xfa0,0x200),
                    (0x25a,mode),(0x25b,mode),(0x25c,mode)} <= set(zip(w,w[1:]))

    # Behavior -> rig animation map -> mode-specific clip -> trigger time.
    w = words(0x44000001)
    k = 2+5*(w[1]&65535)
    clips = {w[i+2]:w[i+3] for i in range(k+1,k+1+(w[k]&65535)*5,5)
             if (w[i],w[i+1]) == (0x40000001,mode)}
    skills = {0x2d9:0x1a30,0x2db:0x1a32,0x2de:0x1a35,0x2e3:0x1a3a,
              0x330:0x1a3f,0x331:0x1a40,0x332:0x1a41}
    table = ROOT/'AC2E/emulator/content/claw-sequences.tsv'
    for row in table.read_text().splitlines():
        if not row or row.startswith('#'):
            continue
        key,male,female,action,encoded,_ = row.split('\t')
        skill,behavior = int(key,16),int(action,16)
        v,g = objects(dat.read(0x70000000 | skills.pop(skill)))
        f = struct_fields(v,g[0][1])
        assert (f[0],f[30],f[49],f[43]) == (skill,0x200,0x200,behavior)
        hooks = [list_items(v,g[r][1]) for r in list_items(v,g[f[65]][1])]
        assert (male,female) == ('1c','34')
        for rig in (male,female):
            m = words(0x03000000 | int(rig,16))
            selector = words(dict(zip(m[2::2],m[3::2]))[clips[behavior]])
            s = words(dict(zip(selector[5::2],selector[6::2]))[mode])
            if 0x330 <= skill <= 0x332:
                assert round(floating(s[2])*1000) == (2042 if skill == 0x331 else 1875)
            ms = [round(floating(s[i+4])*floating(s[2])*1000) for i,j in enumerate(s[:-4])
                  if j == 0x40000002 and s[i+2] == 0x40000003]
            assert all(1 <= h[13] <= len(ms) for h in hooks)
            assert encoded == ','.join(f'{i}:{h[13]}:{ms[h[13]-1]}:0:{h[19]:x}'
                                       for i,h in enumerate(hooks)), (rig,key,encoded,ms)
    assert not skills
    print('PASS seven paired-claw schedules on both Tumerok rigs',directory.name)


def check_families(directory, patched, legacy):
    profile = ContentProfile(directory)
    def family(did):
        seen = set()
        while did >> 24 == 0x47:
            assert did not in seen
            seen.add(did)
            row = entity(Reader(profile.portal.read(did)), profile.types)
            for key, v in row.get('properties', {}).items():
                if key.endswith(':410002F9'):
                    return v
            did = row['data']
        return 0

    if patched:
        # Icefire remaps the templates. Check both Deathdealer variants,
        # the Bone Golem family and the Sapper against the patched DAT.
        for alias in (0x2390, 0x2393):
            assert family(0x47000000 | alias) == 3
        for alias in (0x24c9, 0x2510, 0x251a, 0x2524, 0x2526, 0x2530, 0x2571, 0x257a, 0x2ba3):
            assert family(0x47000000 | alias) == 2
        return

    root = ROOT / 'AC2E/emulator'
    code = (root/'src/encounters.rs').read_text(encoding='utf8')
    tables = re.findall(r'include_str!\("\.\./content/([^"]*combat[^"]*\.tsv)"', code)
    available = {d for d, *_ in profile.portal.entries()}
    checks = {}
    for file in tables:
        for line in (root/'content'/file).read_text(encoding='utf8').splitlines():
            if not line.startswith('47'):
                continue
            fields = line.split('\t')
            did = int(fields[0], 16)
            if did in available:
                checks.setdefault(did, int(fields[12] or 0) if len(fields) > 12 else 0)
    differences = {k: (v, family(k)) for k, v in checks.items() if v != family(k)}
    assert differences == ({} if legacy else {
        0x47001f7d: (1,2), 0x47001fcd: (1,2), 0x4700270d: (0,3)
    }), differences
    assert len(checks) >= (893 if legacy else 900)
    print('PASS inherited creature families', len(checks), directory.name)


def floor_samples(mesh):
    # Sample in half-metre increments, retaining height in centimetres.
    import math
    verts, indices = mesh['vertices'], mesh['indices']
    samples = set()
    for i in range(0,len(indices),3):
        (a,b,c),(d,e,f),(g,h,j) = [verts[k] for k in indices[i:i+3]]
        area = (e-h)*(a-g)+(g-d)*(b-h)
        if area < 1e-7:  # Ignore vertical walls and downward-facing surfaces.
            continue
        dx = ((e-h)*(c-j)+(h-b)*(f-j))/area
        dy = ((g-d)*(c-j)+(a-g)*(f-j))/area
        if dx*dx + dy*dy > 1.01:
            continue
        for x in range(math.ceil(2*min(a,d,g)-1e-5), math.floor(2*max(a,d,g)+1e-5)+1):
            for y in range(math.ceil(2*min(b,e,h)-1e-5), math.floor(2*max(b,e,h)+1e-5)+1):
                u = ((e-h)*(x/2-g)+(g-d)*(y/2-h))/area
                v = ((h-b)*(x/2-g)+(a-g)*(y/2-h))/area
                if min(u,v,1-u-v) >= -1e-5:
                    samples.add((x,y,round(100*(c*u+f*v+j*(1-u-v)))))
    return samples


def check_paths(rooms, edges, portal, endpoints):
    """Require continuous mesh support on each branch, including stair landings."""
    from collections import defaultdict
    from preview_mesh import decode_mesh
    templates, floor = {}, defaultdict(list)
    for i,room in rooms.items():
        w,x,y,z = room['quaternion']
        assert abs(x)+abs(y) < 1e-5
        c,s = round(w*w-z*z),round(2*w*z)
        assert c*c+s*s == 1
        a,b,h = room['position']
        did = room['mesh']
        if did not in templates:
            templates[did] = floor_samples(decode_mesh(portal.read(did)))
        for u,v,t in templates[did]:
            floor[i,round(a*2)+c*u-s*v,round(b*2)+s*u+c*v].append(round(h*100)+t)

    # Discard buried support layers. Render geometry alone cannot attest
    # capsule clearance, lateral obstructions or native spawn coordinates.
    # The rooms share axis-aligned rectangular portal polygons. Verify
    # both native references, including the horizontal stair openings.
    from world_dungeon import mesh_doorways
    doors, spans = {}, {}
    for i,room in rooms.items():
        w,_,_,z = room['quaternion']
        c,s = round(w*w-z*z),round(2*w*z)
        a,b,h = room['position']
        for door in mesh_doorways(portal.read(room['mesh']))['doors']:
            points = {(round(2*(a+c*u-s*v)), round(2*(b+s*u+c*v)), round(100*(h+t)))
                      for u,v,t in door['points']}
            assert len(points)==4
            doors[i,door['index']] = points
    for i,room in rooms.items():
        for p in room['portals']:
            j = p['other_cell']
            points = doors[i,p['index']]
            assert points == doors[j,p['other_index']], (i,j)
            spans[i,j] = [(min(axis),max(axis)) for axis in zip(*points)]
    assert len(spans)==66
    for key, surfaces in floor.items():
        floor[key] = [h for h in surfaces if not any(1 < z-h < 180 for z in surfaces)]
    points = [(i,round(x*2),round(y*2),round(z*100)) for i,x,y,z in endpoints]
    for i,x,y,z in points:
        assert any(abs(h-z)<=1 for h in floor[i,x,y]), (i,x,y,z)
    # Block one branch at a time. Only allow cross-room steps between
    # reciprocal portals and at most 36 cm rise per horizontal sample.
    for skip in (0x10b,0x10c):
        pending = [points[0]]
        seen = set(pending)
        while pending:
            i,x,y,z = pending.pop()
            for j in edges[i] | {i}:
                if j == skip:
                    continue
                for u,v in ((x,y),(x+1,y),(x-1,y),(x,y+1),(x,y-1)):
                    for h in floor.get((j,u,v), ()):
                        point = j,u,v,h
                        if abs(h-z)<=(1 if (u,v)==(x,y) else 36) and point not in seen:
                            if i != j and any(max(q,r)<lo or min(q,r)>hi
                                              for q,r,(lo,hi) in zip((x,y,z),(u,v,h),spans[i,j])):
                                continue
                            pending.append(point)
                            seen.add(point)
        for i,x,y,z in points:
            assert any((i,x,y,h) in seen and abs(z-h)<=1 for h in floor[i,x,y]), (skip,i,x,y,z)


def check_lighthouse(stock, ice, legacy):
    from prepare_content import asset_index, lighthouse_available
    from preview_assets import Assets, setup_meshes
    from preview_mesh import decode_mesh
    from world_dungeon import parse_cell

    def door(directory, visual):
        assets = Assets(directory)
        dat = Archive(directory/'portal.dat')
        setup = assets.visual(visual)['groups'][0x40000001]['setup']
        return [decode_mesh(dat.read(m))['vertices'] for m in setup_meshes(dat.read(setup),setup)]
    assert door(stock,0x1f001d95) == door(ice,0x1f00089b)

    base = asset_index(stock)
    assert not lighthouse_available(stock,base,ice)
    assert not lighthouse_available(legacy,asset_index(legacy),ice)
    mixed = {**base, 'cell_1.dat': asset_index(ice)['cell_1.dat']}
    assert lighthouse_available(ice,mixed,ice)
    assert not lighthouse_available(ice,mixed,stock)
    mixed['cell_1.dat'].remove(0x0bf10111)
    assert not lighthouse_available(ice,mixed,ice)

    cells = Archive(ice/'cell_1.dat')
    portal = Archive(ice/'portal.dat')
    rooms = {i: parse_cell(cells.read(0x0bf10000 | i)) for i in range(256,289)}
    edges = {i: {p['other_cell'] for p in room['portals']} for i,room in rooms.items()}
    reached, pending = set(), [256]
    while pending:
        i = pending.pop()
        if i in reached:
            continue
        reached.add(i)
        for j in edges[i]:
            assert i in edges[j]
            pending.append(j)
    assert reached == rooms.keys()

    content = ROOT/'AC2E/emulator/content'
    actors = [r.split('\t') for r in (content/'tou-tou-v1.tsv').read_text().splitlines() if r.startswith('8140')]
    assert len(actors) == 4
    points = [(int(r[3],16)&65535,*map(float,r[4:7])) for r in actors[1:]]
    routes = {r.split('\t')[0]: r.split('\t') for r in (content/'portal-routes.tsv').read_text().splitlines()}
    entry, back = (routes[r[0]] for r in actors[:2])
    assert entry[6] == back[2] == '0bf10100' and back[6] == 'de950035'
    check_paths(rooms, edges, portal, [(256,*map(float,entry[7:10])), *points])
    print('PASS Door mesh equivalence, 33 rooms, 33 paired portal polygons and floor samples on both paths, entry, exit, Sapper and chest floors and profile gates')


def verify_islands(directory, patched, legacy):
    from import_skill_effects import objects, struct_fields, value_rows
    profile = ContentProfile(directory)
    def qualities(did):
        obj = entity(Reader(profile.portal.read(did)), profile.types)
        return {int(key[9:],16) & 0xffffff: val for key,val in obj['properties'].items()}

    def island(stock, ice):
        return qualities(0x47000000 | (ice if patched else stock))

    for stock,ice,table_name in [(0x4308,0x3082,'IkE_Nell'),(0x430a,0x3084,'IkF_Baltor'),(0x42f4,0x306e,'HakA_Xamita')]:
        assert island(stock,ice)[0x189]=='NPCTable_'+table_name
    for stock,ice,suffix in [(0xf92,0x2a27,'IkE1_UluSclavus'),(0x7ca,0x2a1e,'IkE2_FaisiSclavus'),
                             (0x101a,0x21b9,'IkF_MarshArmoredillo'),(0x823,0x23e4,'HakA_AwaroErobal')]:
        assert 'Eff_IncrementQuest'+suffix in island(stock,ice).values(),suffix
    loc=Archive(directory/'local_English.dat')
    for stock,ice,key,title in [
        (0x8af1,0x1615,0x1bb6efe0,'Eliminate the Ulu Sclavus'),
        (0x8af2,0x1616,0xc2ca63d7,'Eliminate the Faisi Sclavus'),
        (0x8af3,0x1617,0xbed0de0b,'Thin the Marsh Armoredillos'),
        (0x8adf,0x1603,0xc9e4347f,'Release the Awaro-bal'),
    ]:
        assert localized_name(loc,dict(table=0x25000000|(ice if patched else stock),key=key))==title
    print('PASS shared island trainers, hunt callbacks and titles',directory.name)
    if legacy:
        ids = {did for did, *_ in profile.portal.entries()}
        assert ids.isdisjoint({0x470045ff, 0x47004614, 0x470045b9, 0x470045e8})
        assert ids.isdisjoint({0x470045fd, 0x470046a9, 0x470046ab, 0x470046c9, 0x470045be})
        assert ids.isdisjoint({0x47004637,0x47004649,0x4700464a,0x470046e9,0x470046ea,0x470046ed,0x6f00603f})
        assert ids.isdisjoint({0x4700467d,0x47004698,0x470046e0,0x470046e1,0x4700470d,0x47004710})
        print('PASS newer trophy and island quest templates absent on Legions')
        return

    deacon, master, amulet, sting = ((0x470027c7,0x47002da6,0x4700060e,0x47001858) if patched
                                     else (0x470045ff,0x47004614,0x470045b9,0x470045e8))
    for mob, drop in [(deacon,amulet),(master,sting)]:
        props = qualities(mob)
        assert (props[0x2fc],props[0x2fd]) == (drop,0x3f800000)
    if patched:
        strings = Archive(directory/'local_English.dat')
        assert localized_name(strings,dict(table=0x2500115a,key=0x912eff1d)) == 'You recall to your lifestone.'
        assert localized_name(strings,dict(table=0x25001b44,key=0x6d3a5847)) == 'Exit from Crumbled Sanctuary'

    for quest, stage, chest, relic, place in [
        (0x363,2,(0x467d,0xf50),(0x467c,0x1ba7),'HebianTo'),
        (0x364,3,(0x4698,0xf4f),(0x4688,0x1ba6),'Lin'),
        (0x38d,2,(0x46e0,0xf4e),(0x4687,0x1ba5),'Baishi'),
        (0x38e,2,(0x46ea,0xf4d),(0x4686,0x1ba4),'TouTou'),
        (0x38f,2,(0x46e1,0xf4c),(0x4685,0x1ba3),'Yanshi'),
    ]:
        container, item = island(*chest), island(*relic)
        assert (container[0x133],container[0x134])==(0x80000000|quest,0x10000000|stage)
        assert (item[0x21a],item[0x21b])==(f'Eff_AdvanceQuest_RuinsOf{place}Phase{stage+1}',stage+1)
    for server, client, suffix in [
        (0x1019,0x23e7,'_RevokeTheReabal'),(0x101c,0x288b,'_RuinsOfLinA'),
        (0x102b,0x2831,'_BF3_Devolved'),
    ]:
        assert 'Eff_IncrementQuest'+suffix in island(server,client).values(),suffix
    assert island(0x4637,0x33e6)[0x189]=='NPCTable_Zu_Andauri'
    assert island(0x4649,0x33ec)[0x189]=='NPCTable_TumerokGrave'
    for base,alias,rate in [(0x1b81,0x23e2,0x3ea8f5c3),(0x1dd5,0x23e9,0x3f800000)]:
        mob=island(base,alias)
        assert mob[0x2f9]==2
        assert (mob[0x2fc],mob[0x2fd])==((0x47001baa,rate) if patched else (0x4700464a,0x3d4ccccd))
    if patched:
        assert island(0x464a,0x1baa)[0x89]==5
    else:
        parents={0x47001b81,0x47001dd5}
        for low in (0x823,0x824,0x1019,0x1035,0x1046,0x1295,0x16b0,0x16b2,0x16b4,0x16b6,
                    0x16b8,0x16ba,0x16bb,0x32b7,0x32b8):
            did=0x47000000|low
            for _ in range(4):
                row=entity(Reader(profile.portal.read(did)),profile.types)
                assert 0x2fc not in qualities(did)
                did=row['data']
                if did in parents:break
            assert did in parents
    assert island(0x46e9,0x2ba3)[0x1a9]=='Eff_AdvanceQuest_RuinsOfTouTouPhase2'
    dusty=island(0x46ea,0xf4d)
    assert (dusty[0x133],dusty[0x134])==(0x8000038e,0x10000002)
    assert island(0x4686,0x1ba4)[0x21a]=='Eff_AdvanceQuest_RuinsOfTouTouPhase3'
    sword=island(0x46ed,0x1ba8)
    assert [sword[k] for k in (1,0x133,0x134,0x196,0x197,0x198,0x199)]==[35,0x8000038e,0x30000000,196,0x3e800000,15,15]
    door=island(0x45cc,0x1176)
    key,table=door[0x143]
    assert localized_name(loc,dict(table=table,key=key))=='Door'
    assert door[0x2ef]==0x4000004c and door[0x219]==0x3f800000
    for d,alias,prop in [(0x46a4,0x184f,0x327),(0x46a5,0x1851,0x328)]:
        claw=island(d,alias)
        if patched:
            key,table=claw[0x144]
            family='Decay' if prop==0x327 else 'Martial'
            assert family in localized_name(loc,dict(table=table,key=key))
        assert claw[prop]==0x3f8ccccd and (0x327+0x328-prop) not in claw
        assert (claw[0x196],claw[0x197])==(155,0x3e800000)
    g=state(profile.portal,0x6f0020c8 if patched else 0x6f00603f)
    root=g[0]['slots']
    assert root[11]==(0x6f0006a0 if patched else 0x6f0028d7)
    slots=g[root[7]]['list']
    assert len(slots)==5
    for n,(ref,low) in enumerate(zip(slots,[0x1ba7,0x1ba6,0x1ba5,0x1ba3,0x1ba4] if patched else
                                             [0x467c,0x4688,0x4687,0x4685,0x4686]),1):
        f=g[ref]['slots']
        assert f[0]==n and f[12]==1 and g[f[6]]['pairs']==[[0x47000000|low]*2]
    assert g[8]['slots'][1:3]==[1,0x47001ba8 if patched else 0x470046ed]
    print('PASS Ero-Bal parents, Tou-Tou objectives, five Tachi ingredient slots and Shenua bonuses',directory.name)
    assert island(0x46e2,0x2298)[0x1a9]=='Eff_AdvanceQuest_RuinsOfYanshiPhase2'
    claw=island(0x470f,0x11de)
    assert (claw[0x257],claw[0x258],claw[0x89])==(0x8000037b,0x10000000,6)
    mucor=island(0x1028,0x282f)
    assert (mucor[0x2fc],mucor[0x2fd])==(0x470011de if patched else 0x4700470f,0x3f000000)
    collar=island(0x4710,0x11dd)
    assert (collar[0x220],collar[0x135],collar[0x193])==('Eff_AnkoroLasherCollar',0xe6,1)
    shiny=island(0x45be,0x60f)
    assert (shiny[0x220],shiny[0x222])==('Eff_MoarsmanPeace','Eff_MoarsmanVim')
    for server,client,code in [(0x619f,0x192d,0x47af),(0x5f47,0x1c46,0x45e3),(0x5f46,0x1c47,0x45e4),(0x5e51,0x1ecd,0x44fe)]:
        raw,nodes=objects(profile.portal.read(0x6f000000 | (client if patched else server)))
        fields=struct_fields(raw,nodes[0][1])
        assert fields[5]==code
        words=list(raw)
        for _,off in nodes:
            if words[off+2]==0x1b8d0000:
                words[off+2]=0x31ed0000
        if code==0x47af:
            assert fields[34]==5080
            boosts={}
            for _,offset in nodes:
                if words[offset+2]&65535 or words[offset+3]!=39:
                    continue
                part=struct_fields(words,offset)
                boosts[words[nodes[part[30]][1]+4]]=value_rows(words,nodes,part[36])
            assert boosts=={0x8000e6:[(0,3)],0x8000ea:[(0,3)]}
        elif code==0x45e4:
            assert raw[nodes[fields[30]][1]+4]==0x40108 and value_rows(words,nodes,fields[36])==[(0,50)]
        elif code==0x44fe:
            assert value_rows(words,nodes,fields[37])==[(0,250)]
    print('PASS ruins gates, kill callbacks, Mucor loot, Moarsman Vim and Honey Goodness',directory.name)
    scout = island(0x45fd,0x22bc)
    assert (scout[0x1a9],scout[0x1ab]) == ('Eff_IncrementQuestBurunInterdiction','Eff_IncrementQuestBurunPunishment')
    assert island(0x46a9,0x2c2e)[0x1a9]=='Eff_AdvanceQuest_BravestWarriorPhase5'
    assert 'Eff_IncrementQuest_BravestWarrior_Kill' in island(0x101a,0x21b9).values()
    assert 'Eff_IncrementQuest_ImproveTheHoneyCrop' in island(0xf92,0x2a27).values()
    assert 'Eff_IncrementQuest_PunishTheGlissnaNefane' in island(0x103d,0x2889).values()
    sieve = island(0x46c9,0x1860)
    assert (sieve[0x257],sieve[0x258],sieve[0x21a])==(0x80000377,0x10000002,'Eff_AdvanceQuest_SieveOfAsshmakPhase3')
    assert island(0x22f3,0x1779)[0x89]==10
    assert island(0x45e9,0x185c)[0x147]=='Eff_HoneyPotion_MinorHeal'
    for claw in [island(0x46a4,0x184f),island(0x46a5,0x1851)]:
        assert [claw[k] for k in [1,0x196,0x197,0x198]]==[28,155,0x3e800000,4]
        assert (claw[0x133],claw[0x134])==(0x80000376,0x30000000)
    print('PASS island kill callbacks, Sieve phase, blossom stack, potion and Shenua rewards', directory.name)
    assert qualities(amulet)[0x21a] == 'Eff_AdvanceQuestMoarsmanManiaPhase2'
    props = qualities(sting)
    assert [props[k] for k in [1,0x196,0x197,0x198,0x199,0x8b,0x8c]] == [24,150,0x3e4ccccd,6,10,64,128]
    assert (props[0x257],props[0x258]) == (0x80000347,0x50000000)
    assert (props[0x226],props[0x227]) == ('Eff_ExultantSting_Regeneration',0x3f800000)
    raw,nodes = objects(profile.portal.read(0x6f001eca if patched else 0x6f005e63))
    fields = struct_fields(raw,nodes[0][1])
    assert raw[nodes[fields[10]][1]+4] == (0x25002c5a if patched else 0x25008ca1)
    assert fields[20] == 10 and raw[nodes[fields[30]][1]+4] == 0x30106
    words = list(raw)
    for _,off in nodes:
        if words[off+2] == 0x1b8d0000:
            words[off+2] = 0x31ed0000
    assert value_rows(words,nodes,fields[36]) == [(0,1.8)]
    print('PASS guaranteed trophies, Sting and Exultant Pain',directory.name)


def verify_modifiers(directory, patched):
    # Check the same stat targets on effects with explicit units in the DAT.
    from import_skill_effects import objects, struct_fields, value_rows
    dat = Archive(directory/'portal.dat')
    local = Archive(directory/'local_English.dat')
    # Burning and Insulting share a damage curve, but affect different
    # skills. Check the actual nested nodes for any additional priority
    # field before treating equal rounded points as interchangeable.
    damage = []
    for code in ((0x2142,0x2160) if patched else (0x26ea,0x2718)):
        raw,nodes = objects(dat.read(0x70000000 | code))
        parent = struct_fields(raw,nodes[0][1])
        assert parent[34] == 5007
        words = list(raw)
        for _,off in nodes:
            if words[off+2] == 0x1b8d0000:
                words[off+2] = 0x31ed0000
        for _,off in nodes:
            if words[off+2] & 0xffff or words[off+3] != 39:
                continue
            fields = struct_fields(words,off)
            if words[nodes[fields[30]][1]+4] == 0x40127:
                damage.append((parent, fields, value_rows(words,nodes,fields[36])))
    left,right = damage
    assert left[1:] == right[1:] and left[2] == [(0,5),(55,18)]
    assert [i for i,(a,b) in enumerate(zip(left[0],right[0],strict=True)) if a != b] == [5,19]

    if patched:
        # Requests on items with multiple Examine entries in 1485726704.
        dye = state(dat,0x6f0056d0)
        key,table = dye[dye[0]['slots'][8]]['string']
        assert dye[0]['package'] == 0x1af9
        assert localized_name(local,dict(key=key,table=table)) == 'Armor Dyeing'

    # A recording from a different revision can reuse both of these
    # patched DIDs without either effect contributing category 5007.
    for did, target in [(0x6f0004aa if patched else 0x6f0007d7, 0x8002ac),
                        (0x6f0004ae if patched else 0x6f0007d9, 0x8002ae)]:
        raw, nodes = objects(dat.read(did))
        words = list(raw)
        assert struct_fields(words, nodes[0][1])[34] == 5007
        for _, off in nodes:
            if words[off + 2] == 0x1b8d0000:
                words[off + 2] = 0x31ed0000
        stats = {}
        for _, off in nodes:
            if words[off + 2] & 0xffff or words[off + 3] != 39:
                continue
            fields = struct_fields(words, off)
            stat = words[nodes[fields[30]][1] + 4]
            stats[stat] = value_rows(words, nodes, fields[36])
        assert set(stats) == {target, 0x40127} and stats[0x40127] == [(0, 5), (55, 18)]
    if not patched:
        for did, group in [(0x6f0004aa, 31), (0x6f0004ae, 59)]:
            raw, nodes = objects(dat.read(did))
            assert struct_fields(raw, nodes[0][1])[34] == group
    checks = [
        (0x6f002930 if patched else 0x6f0017aa, 0x40128, [(0, -25)], '25 points'),
        (0x6f001da0 if patched else 0x6f0018c3, 0x40127, [(0, 15)], 'increased by 15'),
    ]
    if patched:
        checks.append((0x7000224f, 0x40128, [(0, -10), (50, -25)], '10-25 points'))
    for did, stat, curve, units in checks:
        raw, nodes = objects(dat.read(did))
        words = list(raw)
        table = next(v for v in words if v >> 24 == 0x25)
        text = localized_name(local, dict(table=table, key=0x6c459364))
        assert units in text, (hex(did), text)
        for _, off in nodes:
            if words[off+2] == 0x1b8d0000:
                words[off+2] = 0x31ed0000
        for _, off in nodes:
            if words[off+2] & 0xffff or words[off+3] != 39:
                continue
            fields = struct_fields(words, off)
            start = nodes[fields[30]][1]
            if words[start+2:start+5] == [0xffff000a, 1, stat]:
                assert fields[3] in (5, 6) and value_rows(words, nodes, fields[36]) == curve
                break
        else:
            raise AssertionError(hex(did))
    # Retail descriptions identify category controls independently of
    # the compound armor records. Check the category on the parent.
    for did, group, phrase in [
        (0x6f002930 if patched else 0x6f0017aa, 5031, 'Does not stack'),
        *([(0x6f002698, 5000, 'Does not stack with similar Adept'),
           (0x6f0028d9, 5007, 'Does not stack with other skill-boosting'),
           (0x6f000666, 5002, 'Does not stack with similar effects'),
           (0x6f002913, 5094, 'will stack with other effects')] if patched else []),
    ]:
        raw, nodes = objects(dat.read(did))
        assert struct_fields(raw, nodes[0][1])[34] == group
        table = next(v for v in raw if v >> 24 == 0x25)
        assert phrase in localized_name(local, dict(table=table, key=0x6c459364))
    print('PASS damage, vigor point units and stacking controls', directory.name)


def all_minor_templates(dat, patched):
    # Require the root package as well as the trailer. Three FE records
    # have a Minor trailer on an unrelated 01d7 root in the Icefire DAT.
    from craft_catalog import header
    package=0x1b08 if patched else 0x368b
    found=set()
    for did,*_ in dat.entries():
        if did>>24!=0x6f:
            continue
        raw=dat.read(did)
        if len(raw)<4 or struct.unpack_from('<I',raw,len(raw)-4)[0]!=package:
            continue
        _,offset=header(raw,did)
        if struct.unpack_from('<I',raw,offset+8)[0]>>16!=package:
            continue
        assert state(dat,did)[0]['package']==package
        found.add(did&65535)
    return found


def verify(stock, ice, legions):
    for dat in (stock,ice,legions):
        verify_armor(dat,dat is ice)
    from recover_kill_loot import MINOR
    catalogs=[all_minor_templates(dat,dat is ice) for dat in (stock,ice,legions)]
    assert [len(c) for c in catalogs]==[9,10,7] and set.union(*catalogs)==MINOR
    assert catalogs[2]<=catalogs[0]
    print('PASS exhaustive Minor recipe coverage, 9 stock, 10 Icefire, 7 Legions')
    from recover_armor_magic import check_skills
    effects = check_skills(ice, legions, stock)
    expected = json.loads((ROOT/'AC2E/emulator/content/armor-skills.json').read_bytes())
    assert {str(k): v for k, v in effects.items()} == expected
    for minor, major in [(0xef8, 0xefa), (0x56b7, 0x56b6)] + [(n, n+1) for n in range(0x1081, 0x108f, 2)]:
        check_extraction_branches(ice, 0x6f000000 | minor)
        check_extraction_branches(ice, 0x6f000000 | major)
        assert state(ice, 0x6f000000 | minor)[0]['package'] == 0x1b08
        assert state(ice, 0x6f000000 | major)[0]['package'] == 0x1b07
    check_extraction_branches(ice, 0x6f00fe04)  # short Minor template
    for dat in (legions, stock):
        minor = [0x2903, *range(0x2906, 0x2911, 2)]
        major = [0x2900, *range(0x2905, 0x2910, 2)]
        if dat is stock:
            minor.extend([0x58ce, 0x5c64])
            major.extend([0x58cf, 0x5c65])
        for code in minor + major:
            recipe = 0x6f000000 | code
            assert state(dat, recipe)[0]['package'] == (0x368b if code in minor else 0x368a)
            check_extraction_branches(dat, recipe)
    print('PASS 16 compound armor effects and extraction branches on all three DAT sets')
    data=json.loads((ROOT/'AC2E/emulator/content/drudge-recipes-v1.json').read_bytes())
    recipes={r['id']:r for r in data['recipes']}
    assert len(recipes)==15
    for skill in data['skills']:
        for dat,did in [(stock,skill['id']),(ice,0x6f000000+SKILLS[skill['id']&65535])]:
            f=state(dat,did)[0]['slots']
            assert (f[1],curve(dat,f[5]),curve(dat,f[7]))==(skill['cap'],skill['xp'],skill['limit'])
    for server,client in MIRRORS.items():
        did=0x6f000000+server
        a,b=state(stock,did),state(ice,0x6f000000+client)
        x,y=a[0]['slots'],b[0]['slots']
        assert a[x[8]]['string'][0]==b[y[8]]['string'][0]
        assert 0x6f000000+SKILLS[x[11]&65535]==y[11]
        if did in recipes:
            assert recipes[did]['skill']==x[11]
            check_recipe(stock,a,recipes[did])
            check_recipe(ice,b,recipes[did])
    print('PASS 2 skill curves, 16 recipe identities, 13 production recipes and both Clackety mutations')
    for did in range(0x6f003570,0x6f003576):
        for left,right in zip(state(legions,did),state(stock,did),strict=True):
            if left!=right:
                assert right['slots'].pop()==0 and right['tags'].pop()==2
                assert left==right
    actors={0x4700453a,0x47004543,0x47004559}
    assert actors<={d for d,*_ in stock.entries()}
    assert actors.isdisjoint(d for d,*_ in legions.entries())
    print('PASS six trader shelves and Drudge trainer availability')


def verify_errands(directory,patched):
    profile=ContentProfile(directory)
    locale=Archive(directory/'local_English.dat')
    title_table=0x250017c8 if patched else 0x25006faf
    for k,title in [(0x3fff6be7,'Stealth and Speed'),(0x3fff6b29,'Mucor Mushroom Experiment')]:
        assert localized_name(locale,dict(table=title_table,key=k))==title
    family=set()
    for did,*_ in profile.portal.entries():
        if did>>24!=0x47:
            continue
        try:
            row=entity(Reader(profile.portal.read(did)),profile.types)
        except (ValueError,KeyError,AssertionError):
            continue
        if 'Eff_IncrementQuestKanten2' in row.get('properties',{}).values():
            family.add(did)
    assert len(family)==115
    if not patched:
        ids=(ROOT/'AC2E/emulator/src/kanten_drudges.rs').read_text()
        assert sorted(family)==[int(k,16) for k in re.findall(r'0x47[0-9a-f]{6}',ids)]
    for did,visual in ([(0x3345,0x1ee),(0x607,0x960),(0xb3e,0xa06)] if patched else
                       [(0x1c23,0x1ee),(0x1744,0xe37),(0x1745,0xe3f)]):
        assert profile.portal.read(0x47000000+did) and profile.portal.read(0x1f000000+visual)
    print('PASS Kanten titles, Drudge death effects and quest assets',directory.name)


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    for option in ('stock','icefire','legions'):
        parser.add_argument(option,type=Path)
    args=parser.parse_args()
    # The Sanctuary is present even where 7230-only NPCs are missing.
    for filename, ids in [('portal.dat',(0x47001451,0x1f00031e)),
                          ('cell_1.dat',(0xc6aeffff,0x06f9021a,0x06f9021b,0x06f9015f))]:
        stock,legacy = [Archive(d/filename) for d in (args.stock,args.legions)]
        for did in ids:
            assert stock.read(did) and stock.read(did)==legacy.read(did), hex(did)
    print('PASS matching Sanctuary portal template, visual, exterior and rooms on both server DAT sets')
    check_lighthouse(args.stock, args.icefire, args.legions)
    for directory in (args.stock,args.icefire,args.legions):
        check_claw_sequences(directory, directory==args.icefire, directory==args.legions)
        check_families(directory, directory==args.icefire, directory==args.legions)
        verify_islands(directory,directory==args.icefire,directory==args.legions)
        verify_modifiers(directory,directory==args.icefire)
        verify_errands(directory,directory==args.icefire)
    verify(*(Archive(p/'portal.dat') for p in (args.stock,args.icefire,args.legions)))
