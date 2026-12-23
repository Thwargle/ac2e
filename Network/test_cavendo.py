"""Real local UDP, temporary characters and stock server DATs. Seed raw supplies,
XP and gold via the operator CLI. No quest or recipe grants are seeded.
"""
import argparse
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import time
import uuid

from prepare_content import prepare
from test_expansion_characters import port_pair
from test_gameplay import until
from test_network import ROOT, SERVER, DAT_DIRECTORY, Peer

KANTEN=0x1a3c
STEALTH,EXPERIMENT=0x400001b5,0x400001b9
CHEX,CLACKETY,CLICK=0x453a,0x4543,0x4559
HELM,SPELL,MARTIAL=0x800002fa,0x800002fb,0x80000303
KJ=[0x40000175,0x40000179,0x4000017a,0x4000017b,0x40000180,STEALTH,EXPERIMENT]
ARMOR,WEAPON=0x6f005bcb,0x6f005bcc
LOCAL={0xee2:0xe02,0x3e06:0xe6b,0x2fbb:0xfac,0x2f31:0xcc7,0x27a2:0x906,0x1744:0x607,0x1745:0xb3e,0x1c23:0x3345,0x10fe:0x6c5,0x458d:0x8f0,0x447c:0x907,0x10a4:0x1cd3,0x2ad4:0x8d2,0xeff:0x671,0x171c:0xff7,0x171d:0xff9,0x10fa:0x6c3,
       0x453b:0x8d5,0x4544:0x8d6,0x4551:0x8d8,0x4537:0x8d7,0xf74:0x8d9,
       0x4533:0x18eb,0x453c:0x18fe,0x4548:0x1900,0x4545:0x18ff,0x4555:0x1901,
       0x4556:0x1902,0x4557:0x1904,0x4558:0x1905,0x4554:0x1906,0x2de3:0xcb3,0x10f3:0x6c1,
       0x10f4:0x6c6,0x10f5:0x6c7,0x27a8:0x8d3,0x141f:0x6cb,0x27a3:0x6ca,0x27a4:0x8fc,
       0x10f2:0x6bc,0x1400:0x6c8,0x454a:0x1caf,0x4539:0x1cb1,0x4482:0x1cae}


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--later',action='store_true')
    parser.add_argument('--islands', action='store_true', help='Exercise the 7230 Deacon and Hivekeeper objectives')
    parser.add_argument('--fail-stealth',action='store_true')
    parser.add_argument('--client-data',default=str(DAT_DIRECTORY))
    parser.add_argument('--arena',action='store_true',help='Run just the island duel and deliveries on a 7230 server with updated interior cells')
    parser.add_argument('--patrol',action='store_true',help='Run the 7230 Burun patrol, Orders and village objectives')
    parser.add_argument('--hunts',action='store_true',help='Four island hunts common to both DAT releases')
    parser.add_argument('--ranger',action='store_true',help='Exercise the full Ranger chain including seeded Mucor loot')
    parser.add_argument('--remains',action='store_true',help='Captured five-unit Ero-Bal grave hand-in and turn-in')
    parser.add_argument('--tachi',action='store_true',help='Extend --zu with the proposed lighthouse route and Tachi craft')
    parser.add_argument('--zu',action='store_true',help='Check the Zu ruins, crossings, island hunts and Ranger chain')
    parser.add_argument('--sanctuary',action='store_true',help='Check both Sanctuary exits on either server DAT profile')
    args=parser.parse_args()
    if args.tachi:
        args.zu=True
    if args.arena or args.patrol or args.zu or args.ranger or args.remains:
        args.islands=True
    run=ROOT/'Saved/AC2NetworkTests'/('cavendo-'+uuid.uuid4().hex)
    run.mkdir(parents=True)
    print(run,flush=True)
    version='7230' if args.later else '7148'
    patched=not DAT_DIRECTORY.samefile(Path(args.client_data))
    port=port_pair()
    prepare(DAT_DIRECTORY,run/'prepared.tsv',lighthouse_client=Path(args.client_data))
    rows=[x.split('\t') for x in (run/'prepared.tsv').read_text(encoding='utf8').splitlines() if x.startswith('8140')]
    lighthouse=sorted(r for r in rows if 0x8140d70300000048 <= int(r[0],16) <= 0x8140d7030000004b)
    assert len(lighthouse) in (0,4)
    if not args.later:
        assert not lighthouse
    actors={}
    for row in rows:
        actors.setdefault(int(row[1],16)&65535,row)
    need=[KANTEN,0x3724,0xfab,0x1c23,0x892,0x171c,0x171d,0xf8b,0x2f8e,0x2f8f]
    trainers=[CLICK,CHEX,CLACKETY,0x4547,0x4553,0x4582,0x455a,0x4536,0x4546,0x4549,0x448b]
    assert not [hex(d) for d in need if d not in actors]
    assert (set(trainers)&set(actors))==(set(trainers) if args.later else set()),[hex(d) for d in trainers if d not in actors]
    if args.later:
        need.extend(trainers+[0x82e,0x82c,0xf98,0xf97])
    island_rows = [0x462f,0x4658,0x45ff,0x45dd,0x4614,0x460a]
    assert set(island_rows).intersection(actors) == (set(island_rows) if args.later else set())
    marsh=[]
    def hunt(d,n):
        group=[r for r in rows if r[1]==f'4700{d:04x}'][:n]
        assert len(group)==n
        marsh.extend(group)
        return group
    if args.islands or args.hunts:
        hunt(0x101a,10)
    if args.hunts or args.zu:
        need.extend([0x430a,0x42f4,0x4308])
        ulu_hunt,faisi,awaro=hunt(0x7c9,10),hunt(0x7ca,10),hunt(0x823,10)
    if args.islands:
        assert args.later
        need.extend(island_rows)
        need.extend([0x2797,0x89a,0x46ad,0x46c9,0x46ab,0x46aa,0x46ac,0x1aaf,0x2301])
        LOCAL.update({0x45be:0x60f,0x46c9:0x1860,0x46a3:0x184c,0x46a6:0x1852,0x46a7:0x185e,
                      0x46a8:0x185f,0x46a4:0x184f,0x46a5:0x1851,0x22f3:0x1779})
        arena_exit=[row for row in rows if row[0]=='8140d7030000002c']
        if args.arena:
            assert arena_exit, "Arena requires updated cell_1.dat"
        if arena_exit:
            need.append(0x46a9)
        if args.patrol:
            need.extend([0x4631,0x1a98,0x4646,0x4702,0x45d0])
            LOCAL.update({0x45ba:0x14c2,0x4633:0x14c6,0x45e9:0x185c})
            scouts=[r for r in rows if r[1]=='470045fd'][:20]
            glissna=[r for r in rows if r[1]=='4700103d'][:10]
            ulu=[r for r in rows if r[1]=='47000f92'][:5]
            assert (len(scouts),len(glissna),len(ulu))==(20,10,5)
            bushes=[row for row in rows if row[1]=='47002301'][:3]
            assert len(bushes)==3
            marsh.extend(scouts+glissna+ulu+bushes[1:])
        if args.remains:
            need.extend([0x4637,0x4649])
            LOCAL[0x464a]=0x1baa
        if args.tachi:
            entrance_door,zu_exit,sapper,dusty=lighthouse
            assert [actors[0x46e9],actors[0x46ea]]==[sapper,dusty]
            marsh.extend(lighthouse)
            LOCAL.update({0x4686:0x1ba4,0x46ed:0x1ba8})
            expected_objects = {
                entrance_door[0]: (0x47001176, 0x1f00089b),
                zu_exit[0]: (0x47001154, 0x1f00031e),
                sapper[0]: (0x47002ba3, 0x1f000e79),
                dusty[0]: (0x47000f4d, 0x1f000099),
            }
        if args.ranger:
            need.extend([0x470d,0x470e,0x4711,0x1c53])
            LOCAL.update({0x1bc0:0x17ac,0x470f:0x11de,0x4710:0x11dd})
            # Teleporting to Bartholis after each loot can leash a nearby
            # second spawn. Pick separated outdoor camps for this fixture.
            camps=[]
            def isolated(d,n):
                selected=[]
                for r in rows:
                    if r[1]!=d or int(r[3][4:],16)>=256:
                        continue
                    xy=tuple(160*int(r[3][2*i:2*i+2],16)+float(r[4+i]) for i in (0,1))
                    if all(math.dist(xy,other)>60 for other in camps):
                        camps.append(xy)
                        selected.append(r)
                        if len(selected)==n:
                            return selected
                raise AssertionError((d,len(selected),n))
            claws_mobs=isolated("47001028",24)
            revenge=isolated("4700102b",15)
            marsh.extend(claws_mobs+revenge)
        if args.zu:
            need.extend([0x45ce,0x4678,0x467b,0x467d,0x4682,0x4681,0x4698,0x469b,0x4699,0x46e0,
                         0x470d,0x470e,0x4711,0x1c53,0x46de,0x46e2,0x46e1])
            LOCAL.update({0x467c:0x1ba7,0x4688:0x1ba6,0x4687:0x1ba5,0x1bc0:0x17ac,0x4685:0x1ba3})
            cellar=sorted(r for r in rows if r[0] in ('8140d70300000041','8140d70300000042'))
            assert len(cellar)==2
            marsh.extend(cellar)
            rea,nefane=hunt(0x1019,10),hunt(0x101c,5)
        LOCAL.update({0x45b9:0x60e,0x45e8:0x1858,0x4609:0x1110,0x45e7:0x184e})
    sanctuary = [row for row in rows if row[0] in ('8140d70300000007','8140d70300000008','8140d70300000033')]
    assert len(sanctuary) == 3
    content=run/'world.tsv'
    need_rows = [actors[d] for d in need]+marsh
    if args.islands or args.sanctuary:
        need_rows.extend(sanctuary)
    if args.islands:
        need_rows.extend(arena_exit)
    content.write_text('pyrealium-world-v4\n'+''.join('\t'.join(r)+'\n' for r in need_rows))
    encounters=run/'encounters.tsv'
    encounters.write_text('pyrealium-encounters-v1\nplayer\t1000\t1\t1000\t30\nregen\t1000\t1000\t1000\nnpc\t47000fab\t1\t1\t60000\t3\t300000\t0\t0\nnpc\t47000f8b\t1\t1\t60000\t3\t300000\t2\t4\n'+
                          ('npc\t47000f98\t1\t1\t60000\t3\t300000\t0\t0\nnpc\t47000f97\t1\t1\t60000\t3\t300000\t0\t0\nnpc\t4700448b\t1\t1\t60000\t3\t300000\t0\t0\n' if args.later else ''))
    if args.islands or args.hunts:
        with encounters.open('a') as f:
            for d in (0x45ff,0x4614,0x101a,0x46a9,0x45fd,0x103d,0xf92,0x1019,0x101c,0x823,0x1c53,0x46e2,0x7c9,0x7ca,0x1028,0x102b,0x46e9):
                hp = 2000 if args.arena and d == 0x4614 else 1
                f.write(f'npc\t4700{d:04x}\t{hp}\t1\t60000\t3\t300000\t0\t0\n')
    server,character,peers=None,None,[]
    env=dict(os.environ,PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1')

    if args.tachi:
        env['AC2_LIGHTHOUSE_DATA'] = str(args.client_data)
    if args.later:
        # First Runt rolls Rags with Sturdiness and a vacant slot. Only seed
        # the local loot generator. Crafting and server validation stay real.
        env['AC2_TEST_LOOT_SEED']='586'

    def inspect(iid):
        mark=len(p.events)
        p.send('examine',id=iid)
        return str(until(p,mark,'examination',lambda e:e['id']==iid))

    def cli(cmd,*flags):
        subprocess.run([str(SERVER),cmd,'--data',str(run/'world'),'--account','local','--character-id','1',*flags],
                       check=True,env=env,stdout=subprocess.DEVNULL,creationflags=0x08000000)

    def grant(definition,visual,count,limit):
        cli('inventory-grant','--game-data',str(DAT_DIRECTORY),'--id',f'4700{definition:04x}',
            '--visual-did',f'1f00{visual:04x}','--quantity',str(count),'--stack-limit',str(limit))

    def local(d):
        return 0x47000000+(LOCAL[d] if patched else d)

    world = run / 'world'

    def start(log):
        offset = (run/"server.log").stat().st_size
        p = subprocess.Popen([str(SERVER), 'serve', '--bind', f'127.0.0.1:{port}', '--account', 'local',
                              '--data', str(world), '--game-data', str(DAT_DIRECTORY),
                              '--content', str(content), '--encounters', str(encounters),
                              '--initialize-ui', 'true', '--portals', 'true' if args.islands or args.sanctuary else 'false',
                              '--lifestones', 'false', '--test-map-travel', 'true', '--seconds', '180'],
                             env=env, stdout=log, stderr=log, creationflags=0x08000000)
        deadline = time.monotonic()+30
        while time.monotonic()<deadline and p.poll() is None:
            if f'Listening on 127.0.0.1:{port} and '.encode() in (run/'server.log').read_bytes()[offset:]:
                break
            time.sleep(.1)
        assert p.poll() is None, (run / 'server.log').read_text()
        return p

    def stop():
        if server and server.poll() is None:
            pending = world / 'stop.pending'
            pending.write_text('stop\n')
            pending.replace(world / 'stop.request')
            assert server.wait(timeout=30) == 0, (run / 'server.log').read_text()[-800:]

    def connect(create=False):
        p = Peer(); peers.append(p)
        p.send('connect', host='127.0.0.1', port=port, account='local', version=version, dat_directory=args.client_data); p.wait('characters')
        if create:
            p.send('create', name='Cavendo Tester', race=4 if args.arena else 1, sex=4096, start_area=0, physical=[[1, 1], [2, 1]])
            p.id = p.wait('created')['character']['id']
        else:
            p.id = character
        p.send('enter', id=p.id); p.wait('player'); p.send('ready')
        p.wait('status', lambda e: e['phase'] == 'world'); until(p, 0, 'inventory')
        return p

    def at(p, row, distance=.5):
        pos = list(map(float, row[4:7])); pos[0] += distance
        cell = int(row[3], 16)
        if cell & 65535 < 256:
            dx, dy = math.floor(pos[0] / 160), math.floor(pos[1] / 160)
            pos[0] -= dx * 160; pos[1] -= dy * 160
            cell = (((cell >> 24) + dx) << 24) | ((((cell >> 16) & 255) + dy) << 16) | (int(pos[0] / 20) * 8 + int(pos[1] / 20) + 1)
        mark = len(p.events)
        p.send('move', cell=cell, position=pos, heading=0, motion=[0, 0, 0])
        obj = until(p, 0, 'object', lambda e: e['id'] == str(int(row[0], 16)))
        if args.tachi and row[0] in expected_objects:
            assert (obj['entity'],obj['visual']['did']) == expected_objects[row[0]], obj
        time.sleep(.25)
        return mark

    def use(p, item, target='0'):
        time.sleep(1.1); mark = len(p.events); p.send('use', item=item, target=target); return mark

    def travel(row, cell):
        at(p,row,2.5)
        mark=use(p,str(int(row[0],16)))
        until(p,mark,'portal_space',lambda e:e['active'])
        until(p,mark,'position',lambda e:e['id']==p.id and e['cell']==cell)
        p.send('ready')
        until(p,mark,'stop_fx',lambda e:e['id']==p.id and e['fx']==0x41000010)

    def leave(p):
        mark = len(p.events)
        p.send('logout', id=p.id)
        until(p, mark, 'selection')
        p.close()


    def kill(p, row, drop):
        at(p,row)
        mid = str(int(row[0],16))
        mark = len(p.events)
        for attempt in range(4):
            p.send('target',id=mid)
            p.send('attack',id=mid)
            try:
                until(p,mark,'quality',lambda e:e.get('id')==mid and e['key']==0x102 and e['value']==0,timeout=3)
                break
            except AssertionError:
                if attempt == 3:
                    raise
                place = next(e.get('placement',e) for e in reversed(p.events)
                             if e.get('id')==mid and e['event'] in ('object','position'))
                current = row.copy()
                current[3:7] = [f"{place['cell']:08x}", *map(str,place['position'])]
                at(p,current,.02)
        p.send('combat',enabled=False)
        until(p,mark,'combat',lambda e:not e['enabled'])
        if drop:
            start = len(p.events)
            p.send('open_container',id=mid)
            corpse = until(p,start,'container_state',lambda e:e['id']==mid and e['open'])
            item = until(p,start,'object',lambda e:e.get('entity')==local(drop))['id']
            p.send('take_item',container=mid,id=item,**{'from':corpse['items'].index(item)})
        return mark

    def actor(d):
        return str(int(actors[d][0],16))

    def approach(d):
        at(p,actors[d],1.0)

    def talk(d):
        approach(d)
        return use(p,actor(d))

    def owned(d,mark=0):
        return until(p,mark,'object',lambda e:e.get('container')==p.id and e.get('entity')==local(d))['id']

    def quest(d,mark,phase,status=0x10000000):
        e=until(p,mark,'quests',lambda e:any(q['id']==d and q['phase']==phase and q['status']==status for q in e['items']))
        return next(q for q in e['items'] if q['id']==d)

    def give(d,defn,n=1,remainder=False,item=None):
        item=item or owned(defn)
        time.sleep(.4)
        mark=len(p.events)
        p.send('give_item',id=item,target=actor(d),quantity=n,recipient_type=0x2004f,**{'from':bag.index(item)})
        if not remainder:
            bag.remove(item)
        return mark

    def collect(d,mark):
        ident=owned(d,mark)
        e=until(p,mark,'inventory_acquired',lambda e:e['id']==ident and e['owner']==p.id)
        bag.insert(e['slot'],ident)
        return ident

    def manufacture(recipe,material,product):
        iid=owned(material)
        for _ in range(16):
            time.sleep(1.1)
            mark=len(p.events)
            p.send('craft_execute',recipe=recipe,spinner=1,helper=iid,ingredients=[dict(ordinal=2,item=iid)])
            reply=until(p,mark,'craft_complete',lambda e:e['recipe']==recipe)
            until(p,mark,'craft_skills')
            if reply['error']==0:
                owned(product,mark)
                break
            iid=owned(material,mark)
        else:
            raise AssertionError('No successful gear roll')

    def extracted(mark, recipe, major):
        key = 0x8f4554ff if major else 0x8f4550fb
        notice = until(p, mark, 'chat', lambda e: e.get('text', {}).get('key') == key)
        assert notice['text']['table'] == (0x25001758 if patched else 0x25007a56)
        assert ('all of' if major else 'one of') in notice['text']['resolved']
        done = until(p, mark, 'craft_complete', lambda e: e['recipe'] == recipe)
        assert done['error'] == 0 and p.events.index(notice, mark) < p.events.index(done, mark)

    def current_bag():
        return until(p,0,'inventory',lambda e:e['items'])['items'].copy()

    def restart():
        nonlocal p,server,bag
        leave(p);stop();server=start(log);p=connect();bag=current_bag()

    with (run/'server.log').open('w') as log:
        try:
            server=start(log);p=connect(True);character=p.id
            if args.sanctuary:
                entrance,deep,near=sorted(sanctuary)
                for idx,row in enumerate([near,deep]):
                    if idx:
                        time.sleep(5.1)
                    travel(entrance,0x06f9021b)
                    time.sleep(5.1)
                    travel(row,0xc6ae000a)
                print('PASS Sanctuary both exits',version,flush=True)
                return
            leave(p);stop()
            if args.islands or args.hunts:
                if args.remains:
                    grant(0x464a,0x1cf,5,5)
                cli('player-state','--event','x,30000000' if args.tachi else 'x,8000000'  if args.zu or args.hunts else 'x,2000000')
                server=start(log); p=connect()
                mania, journal, sting = 0x80000324,0x80000344,0x80000342
                def finish(job, mark, title, xp, retry=518400):
                    end=quest(job,mark,0,0x30000000)
                    assert end['retry']==retry and end['remaining']==-1
                    receipt=until(p,mark,'chat',lambda e:e['text'].get('key')==0xdaa117f4)['text']
                    assert f"the {title.removeprefix('The ')} quest" in receipt['resolved'],receipt
                    assert int(receipt['variables'][0]['value'])==xp,receipt
                if args.remains:
                    bag=current_bag()
                    iid=owned(0x464a)
                    job=0x8000035e
                    quest(job,talk(0x4637),1)
                    approach(0x4649)
                    mark=give(0x4649,0x464a,5,item=iid)
                    quest(job,mark,2)
                    restart()
                    assert iid not in bag
                    quest(job,0,2)
                    finish(job,talk(0x4637),'Ero-Bal Remains',15000)
                    restart()
                    quest(job,0,0,0x30000000)
                    print('PASS Ero-Bal Remains, grave exchange, report and restart')
                    return
                if args.zu:
                    bag=current_bag()
                    hebian,lin,baishi=0x80000363,0x80000364,0x8000038d
                    quest(hebian,talk(0x4678),1)
                    quest(hebian,talk(0x467b),2)
                    mark=talk(0x467d)
                    quest(hebian,mark,3)
                    blade=collect(0x467c,mark)
                    approach(0x4678)
                    finish(hebian,give(0x4678,0x467c,remainder=True,item=blade),'The Ruins of Hebian-To',43000)
                    restart()
                    assert blade in bag
                    approach(0x4682)
                    quest(lin,give(0x4682,0x467c,remainder=True,item=blade),1)
                    quest(lin,talk(0x4681),2)
                    for row in nefane:
                        mark=kill(p,row,None)
                    quest(lin,mark,3)
                    mark=talk(0x4698)
                    quest(lin,mark,4)
                    wheel=collect(0x4688,mark)
                    approach(0x4682)
                    finish(lin,give(0x4682,0x4688,remainder=True,item=wheel),'The Ruins of Lin',43000)
                    quest(baishi,talk(0x469b),1)
                    quest(baishi,talk(0x4699),2)
                    travel(cellar[0],0x0bf20100)
                    mark=talk(0x46e0)
                    quest(baishi,mark,3)
                    key=collect(0x4687,mark)
                    time.sleep(6)  # Portal cooldown after the short test walk.
                    travel(cellar[1],0xd4900027)
                    approach(0x469b)
                    finish(baishi,give(0x469b,0x4687,remainder=True,item=key),'The Ruins of Baishi',215000)
                    restart()
                    assert {blade,wheel,key}<=set(bag)
                    print('PASS three ruins, both cellar routes, retained relic IDs after restart',flush=True)
                    yanshi=0x8000038f
                    quest(yanshi,talk(0x46de),1)
                    quest(yanshi,kill(p,actors[0x46e2],None),2)
                    mark=talk(0x46e1)
                    quest(yanshi,mark,3)
                    jade=collect(0x4685,mark)
                    approach(0x46de)
                    finish(yanshi,give(0x46de,0x4685,remainder=True,item=jade),'The Ruins of Yanshi',215000)
                    restart()
                    assert jade in bag
                    print('PASS Burun High Shaman, cache and Aged Jade',flush=True)
                    if args.tachi:
                        tou,recipe=0x8000038e,0x6f00603f
                        quest(tou,talk(0x46de),1)
                        travel(entrance_door,0x0bf10100)
                        quest(tou,kill(p,actors[0x46e9],None),2)
                        restart()
                        quest(tou,0,2)
                        mark=talk(0x46ea)
                        quest(tou,mark,3)
                        arrow=collect(0x4686,mark)
                        time.sleep(6)  # The test skips walking back up the stairs. Respect the portal cooldown.
                        travel(zu_exit,0xde950035)
                        print('PASS Tou-Tou summit door, Sapper, Dusty Chest and Zu return',flush=True)
                        approach(0x46de)
                        mark=give(0x46de,0x4686,remainder=True,item=arrow)
                        quest(tou,mark,4)
                        until(p,mark,'craft_registry',lambda e:recipe in e['recipes'])
                        restart()
                        relics=[blade,wheel,key,jade,arrow]
                        assert set(relics)<=set(bag)
                        until(p,0,'craft_registry',lambda e:recipe in e['recipes'])
                        inputs=[]
                        for n,iid in enumerate(relics,1):
                            mark=len(p.events)
                            p.send('craft_validate',recipe=recipe,ordinal=n,item=iid,spinner=0)
                            assert until(p,mark,'craft_ingredient')['error']==0
                            inputs.append(dict(ordinal=n,item=iid))
                        mark=len(p.events)
                        p.send('craft_execute',recipe=recipe,spinner=0,helper=arrow,ingredients=inputs)
                        assert until(p,mark,'craft_complete',lambda e:e['recipe']==recipe)['error']==0
                        finish(tou,mark,'The Ruins of Tou-Tou',1500000)
                        until(p,mark,'craft_remove_recipe',lambda e:e['recipe']==recipe)
                        sword=owned(0x46ed,mark)
                        restart()
                        assert set(relics).isdisjoint(bag) and bag.count(sword)==1
                        assert recipe not in until(p,0,'craft_registry')['recipes']
                        quest(tou,0,0,0x30000000)
                        mark=use(p,sword)
                        until(p,mark,'inventory_result',lambda e:e['id']==sword and e['status']==0 and e['equipped']==64)
                        print('PASS Tou-Tou, five relics, Tachi craft, recipe removal, restart and equip')
                        return
                if args.zu or args.ranger:
                    bag=current_bag()
                    treats,missing=0x80000379,0x8000037a
                    quest(treats,talk(0x470d),1)
                    mark=kill(p,actors[0x1c53],0x1bc0)
                    meat=collect(0x1bc0,mark)
                    approach(0x470d)
                    finish(treats,give(0x470d,0x1bc0,item=meat),"Ranger's Best Friend - Lasher Treats",200000)
                    quest(missing,talk(0x470d),1)
                    quest(missing,talk(0x470e),2)
                    restart()
                    assert meat not in bag
                    quest(missing,talk(0x470d),3)
                    finish(missing,talk(0x4711),"Ranger's Best Friend - Missing!",200000)
                    print('PASS both Ranger quests and grub corpse loot',flush=True)
                if args.ranger:
                    collar=0x8000037b
                    quest(collar,talk(0x470d),1)
                    delivered=0
                    for r in claws_mobs:
                        kill(p,r,None)
                        mid=str(int(r[0],16))
                        mark=len(p.events)
                        p.send('open_container',id=mid)
                        try:
                            obj=until(p,mark,'object',lambda e:e.get('entity')==local(0x470f),timeout=1)
                        except AssertionError:
                            continue
                        corpse=until(p,mark,'container_state',lambda e:e['id']==mid and e['open'])
                        p.send('take_item',container=mid,id=obj['id'],**{'from':corpse['items'].index(obj['id'])})
                        claw=collect(0x470f,mark)
                        approach(0x470d)
                        mark=give(0x470d,0x470f,item=claw)
                        delivered+=1
                        if delivered==6:
                            break
                    assert delivered==6
                    quest(collar,mark,2)
                    restart()
                    for r in revenge:
                        mark=kill(p,r,None)
                    quest(collar,mark,3)
                    mark=talk(0x470d)
                    finish(collar,mark,"Ranger's Best Friend - Lasher Collar",200000)
                    reward=collect(0x4710,mark)
                    restart()
                    assert bag.count(reward)==1
                    quest(collar,0,0,0x30000000)
                    print('PASS six Mucor Claws, fifteen Devolved kills, Lasher Collar and completion after restart')
                    return
                if args.zu or args.hunts:
                    targets_by_job=[
                        (0x4308,ulu_hunt,0x800000c8,'Eliminate the Ulu Sclavus',22000,72000),
                        (0x4308,faisi,0x800000c9,'Eliminate the Faisi Sclavus',30000,72000),
                        (0x430a,marsh[:10],0x800000ca,'Thin the Marsh Armoredillos',44000,72000),
                        (0x42f4,awaro,0x800000b6,'Release the Awaro-bal',100000,72000)]
                    if args.zu:
                        quest(0x80000374,talk(0x46ab),1)
                        targets_by_job.append((0x45ce,rea,0x80000360,'Revoke the Rea-Bal',15000,518400))
                    for npc,targets,job,title,xp,retry in targets_by_job:
                        quest(job,talk(npc),1)
                        for r in targets:
                            mark=kill(p,r,None)
                        quest(job,mark,11)
                        if args.zu and npc==0x430a:
                            quest(0x80000374,mark,2)
                        finish(job,talk(npc),title,xp,retry)
                    restart()
                    completed=[entry[2] for entry in targets_by_job]
                    if args.zu:
                        completed.extend((hebian,lin,baishi,yanshi,treats,missing))
                    for job in completed:
                        quest(job,0,0,0x30000000)
                    print('PASS island hunts and completions after restart',version,len(completed))
                    return
                if args.patrol:
                    interdiction,punish,orders=0x8000031e,0x80000321,0x80000348
                    quest(interdiction,talk(0x4631),1)
                    for count,row in enumerate(scouts,1):
                        mark=kill(p,row,None)
                        quest(interdiction,mark,count+1)
                        if count==19:
                            note=owned(0x45ba,mark)
                    restart()
                    assert note in bag
                    finish(interdiction,talk(0x4631),'Burun Interdiction',180000,0)
                    quest(punish,talk(0x4631),1)
                    quest(orders,give(0x4631,0x45ba,remainder=True,item=note),1)
                    approach(0x1a98)
                    mark=give(0x1a98,0x45ba,item=note)
                    quest(orders,mark,2)
                    translated=collect(0x4633,mark)
                    approach(0x4631)
                    quest(orders,give(0x4631,0x4633,remainder=True,item=translated),3)
                    restart()
                    assert translated in bag and note not in bag
                    approach(0x4646)
                    finish(orders,give(0x4646,0x4633,item=translated),'Burun Orders',50000,0)
                    print('PASS Burun Interdiction, Orders, translation and retained IDs',flush=True)
                    for row in scouts:
                        mark=kill(p,row,None)
                    quest(punish,mark,21)
                    finish(punish,talk(0x4631),'Burun Punishment',180000,259200)
                    print('PASS second patrol and three-day timer',flush=True)
                    crop,flowers,nefane=0x80000346,0x80000343,0x80000385
                    quest(nefane,talk(0x4702),1)
                    quest(crop,talk(0x45d0),1)
                    for row in glissna:
                        mark=kill(p,row,None)
                    quest(nefane,mark,11)
                    finish(nefane,talk(0x4702),'Punish the Glissna Nefane',43000)
                    for batch in range(2):
                        restart()
                        for row in ulu:
                            mark=kill(p,row,None)
                        quest(crop,mark,6+batch*5)
                    mark=talk(0x45d0)
                    finish(crop,mark,'Improve the Honey Crop',43000)
                    honey=collect(0x45e9,mark)
                    quest(flowers,talk(0x45d0),1)
                    # Nature gathering yields four per bush on AC2E. Keep
                    # the last stack's ID when giving only two of its four.
                    blossoms=[]
                    for row in bushes:
                        at(p,row)
                        blossoms.append(collect(0x22f3,use(p,str(int(row[0],16)))))
                    approach(0x45d0)
                    for iid,n in zip(blossoms,(4,4,2)):
                        mark=give(0x45d0,0x22f3,n,remainder=n==2,item=iid)
                    finish(flowers,mark,'Fetch Dried Flowers',43000)
                    restart()
                    assert honey in bag and blossoms[-1] in bag and not set(blossoms[:2]).intersection(bag)
                    until(p,0,'object',lambda e:e['id']==blossoms[-1] and e['quantity']==2)
                    print('PASS Sanduto, Komeua, Ulu Sclavus, honey and ten blossoms',flush=True)
                    return
                if args.arena:
                    bag=current_bag()
                else:
                    assert quest(mania,talk(0x462f),1)['remaining']==86400
                    at(p,actors[0x4658],3.5)
                    mark=use(p,actor(0x4658))
                    until(p,mark,'object',lambda e:e['id']==actor(0x45ff))
                    mark=kill(p,actors[0x45ff],0x45b9)
                    amulet=owned(0x45b9,mark)
                    quest(mania,mark,2)
                    restart()
                    approach(0x462f)
                    finish(mania,give(0x462f,0x45b9,remainder=True,item=amulet),'Moarsman Mania',170000)
                    print('PASS Deacon shrine, amulet, phase two and Polauri',flush=True)
                    quest(journal,talk(0x45dd),1)
                    mark=talk(0x45dd)
                    quest(journal,mark,2)
                    key=owned(0x4609,mark)
                    entrance,exit_portal,near_exit=sorted(sanctuary)
                    travel(entrance,0x06f9021b)
                    time.sleep(5.1)
                    travel(near_exit,0xc6ae000a)
                    time.sleep(5.1)
                    travel(entrance,0x06f9021b)
                    approach(0x460a)
                    mark=use(p,key,actor(0x460a))
                    until(p,mark,'quests',lambda e:any(q['id']==journal for q in e['items']))
                    mark=use(p,actor(0x460a))
                    opened=until(p,mark,'container_state',lambda e:e['id']==actor(0x460a) and e['open'])
                    assert len(opened['items'])==1
                    book=owned(0x45e7,use(p,opened['items'][0]))
                    restart()
                    assert key not in bag and book in bag and amulet in bag
                    travel(exit_portal,0xc6ae000a)
                    print('PASS Crumbled Sanctuary entrance and both exits',flush=True)
                    approach(0x45dd)
                    finish(journal,give(0x45dd,0x45e7,item=book),"The First Hivekeeper's Journal",60000)
                    print('PASS Battered Key, chest, Mysterious Book and Rekemeua',flush=True)
                    quest(sting,talk(0x45dd),1)
                    quest(sting,talk(0x45dd),2)
                    mark=kill(p,actors[0x4614],0x45e8)
                    nest=owned(0x45e8,mark)
                    restart()
                    assert nest in bag and book not in bag
                    approach(0x45dd)
                    finish(sting,give(0x45dd,0x45e8,remainder=True,item=nest),'The Exultant Sting',60000)
                    restart()
                    assert bag.count(nest)==bag.count(amulet)==1
                    print('PASS Master Swarm, Sting and both returned trophy IDs after restart',flush=True)
                    ancient=0x8000031c
                    approach(0x2797)
                    quest(ancient,give(0x2797,0x45b9,remainder=True,item=amulet),2)
                    approach(0x89a)
                    mark=give(0x89a,0x45b9,item=amulet)
                    quest(ancient,mark,3)
                    shiny=owned(0x45be,mark)
                    restart()
                    assert amulet not in bag and bag.count(shiny)==1
                    approach(0x2797)
                    quest(ancient,give(0x2797,0x45be,remainder=True,item=shiny),4)
                    finish(ancient,talk(0x462f),'Ancient Amulet',100000)
                    print('PASS Tuamoa, Great Deru Shrine, new amulet ID, Polauri and 100000 XP',flush=True)
                cunning,sieve,duel=0x80000376,0x80000377,0x80000374
                quest(cunning,talk(0x46aa),1)
                mark=talk(0x46ac)
                quest(cunning,mark,2)
                bucket=collect(0x46a7,mark)
                approach(0x1aaf)
                water=collect(0x46a8,give(0x1aaf,0x46a7,item=bucket))
                approach(0x46ac)
                quest(cunning,give(0x46ac,0x46a8,item=water),3)
                quest(sieve,talk(0x46ad),1)
                quest(sieve,talk(0x46ad),2)
                mark=talk(0x46c9)
                quest(sieve,mark,3)
                found=collect(0x46c9,mark)
                approach(0x46ad)
                mark=give(0x46ad,0x46c9,item=found)
                finish(sieve,mark,'The Sieve of Asshmak',130000)
                spittle=collect(0x46a3,mark)
                print('PASS bucket, geyser, Sieve and Asshmak Spittle',flush=True)
                if not arena_exit:
                    mark=talk(0x46ab)
                    until(p,mark,'chat',lambda e:"arena is unavailable" in e['text'].get('resolved',''))
                    print('PASS absent duel cells prevent travel',flush=True)
                else:
                    quest(duel,talk(0x46ab),1)
                    for row in marsh:
                        mark=kill(p,row,None)
                    quest(duel,mark,2)
                    quest(duel,talk(0x46ab),3)
                    travel(actors[0x46ab],0x03d70102)
                    quest(duel,kill(p,actors[0x46a9],None),5)
                    time.sleep(5.1)  # portal cooldown also applies to the one-hit test duel
                    travel(arena_exit[0],0xc7a10007)
                    mark=talk(0x46ab)
                    finish(duel,mark,"Who's the Bravest Warrior?",200000)
                    dust=collect(0x46a6,mark)
                    restart()
                    assert spittle in bag and dust in bag
                    print('PASS ten kills, arena entry, duel, return and Fang Dust',flush=True)
                    approach(0x46ac)
                    quest(cunning,give(0x46ac,0x46a6,item=dust),4)
                    mark=give(0x46ac,0x46a3,item=spittle)
                    finish(cunning,mark,'Shenua the Cunning',130000)
                    claws={owned(d,mark) for d in (0x46a4,0x46a5)}
                    assert len(claws)==2
                    restart()
                    assert claws.issubset(bag) and spittle not in bag and dust not in bag
                    claw_id=owned(0x46a4)
                    mark=use(p,claw_id)
                    until(p,mark,'inventory_result',lambda e:e['id']==claw_id and e['status']==0 and e['equipped']==64)
                    if args.arena:
                        offhand=owned(0x46a5)
                        time.sleep(.25)
                        mark=len(p.events)
                        p.send('equip', id=offhand, location=128, slot=[iid for iid in bag if iid != claw_id].index(offhand))
                        result=until(p,mark,'inventory_result',lambda e:e['id']==offhand)
                        assert result['status']==0 and result['equipped']==128, result
                        restart()
                        for iid,holding in [(claw_id,1),(offhand,0x11)]:
                            assert iid not in bag
                            until(p,0,'object',lambda e:e['id']==iid and e.get('parent')==p.id and e.get('holding')==holding)
                        print('PASS both Shenua claws restored on RHand and LHand2',flush=True)
                        # Use an untouched, high-health target after restoring the pair.
                        target = actor(0x4614)
                        at(p, actors[0x4614])
                        mark = len(p.events)
                        p.send('target',id=target)
                        p.send('attack',id=target)
                        def paired(e):
                            return e['id']==p.id and e.get('skill') in (0x330,0x331,0x332) and e['animated']
                        story = until(p,mark,'story',paired)
                        assert story.get('request') is None
                        start = p.events.index(story,mark)+1
                        behavior = 0x4100008f if story['skill']==0x331 else 0x41000077
                        motion = until(p,start,'behavior',lambda e:e['id']==p.id and e['behavior']==behavior)
                        assert 0.899999 <= motion['rate'] <= 1.100001 and motion['propagate']
                        again = until(p,start,'story',paired,timeout=6)
                        end = p.events.index(again,start)
                        next_behavior = 0x4100008f if again['skill']==0x331 else 0x41000077
                        follow = until(p,end+1,'behavior',lambda e:e['id']==p.id and e['behavior']==next_behavior)
                        assert 0.899999 <= follow['rate'] <= 1.100001 and follow['propagate']
                        p.send('combat',enabled=False)
                        until(p,end,'combat',lambda e:not e['enabled'])
                        # Both contacts publish health, including on a miss.
                        contacts = [e['value'] for e in p.events[start:end] if e['event']=='quality'
                                    and e.get('id')==target and e['key']==0x102]
                        assert len(contacts)==2 and 0 < contacts[1] <= contacts[0] <= 2000, contacts
                        print('PASS paired Tumerok auto-attack',hex(story['skill']),contacts,'rates',motion['rate'],follow['rate'],flush=True)
                    print('PASS Shenua both reward IDs survive restart and claw equips',flush=True)
                if args.arena:
                    return
                def vigor():
                    return int(next(e['value'] for e in reversed(p.events) if e['event']=='quality' and
                                    e['key']==0x108 and e.get('id') is None))
                initial=vigor()
                for iid,slot in [(shiny,1024),(nest,64)]:
                    mark=use(p,iid)
                    until(p,mark,'inventory_result',lambda e:e['id']==iid and e['status']==0 and e['equipped']==slot)
                    time.sleep(.3)
                    if iid==shiny:
                        until(p,mark,'quality',lambda e:e['key']==0x108 and int(e['value'])==initial+50)
                restart()
                assert vigor()==initial+50
                mark=len(p.events)
                p.send('unequip',id=shiny,location=1024,slot=len(bag))
                until(p,mark,'quality',lambda e:e['key']==0x108 and int(e['value'])==initial)
                print('PASS Sting equipped, Moarsman Vim +50 on equip, restart and removal',flush=True)
                return
            cli('player-state','--event','x,30000')
            cli('player-state','--event','g,2500')
            if not args.later:
                grant(0x10a4,0x1cf,3,1000)
                grant(0xeff,0x5c,1,1)
            if args.later:
                for d,n in [(0x10f3,300),(0x10f5,1500),(0x27a3,200),(0x141f,200),(0x10f4,1300),
                            (0x27a8,1750),(0x1400,500),(0x10f2,1300),(0x27a4,1750)]:
                    grant(d,0x234,n,1000000)
                for d,n in [(0x4539,2),(0x4482,4),(0x454a,3)]:
                    grant(d,0xf1c,n,1000)
                # Stable hand-ins irrespective of the two real, random workshop rolls.
                for d in (0x453b,0x4544,0x4551):
                    grant(d,0x1cf,1,1)
            server=start(log);p=connect();bag=current_bag()
            print('PASS seeded local character',flush=True)
            approach(KANTEN)
            if not args.later:
                for old in [0x4000fe01,0x40000181]:
                    quest(old,use(p,actor(KANTEN)),1)
                bag.append(until(p,0,'object',lambda e:e.get('entity')==0x47001c1e and e.get('container')==p.id)['id'])
            for qid in KJ:
                q=quest(qid,use(p,actor(KANTEN)),1)
                assert q['level']==15 and q['expires'],q
            print('PASS all seven offers',flush=True)
            if args.fail_stealth:
                mark=kill(p,actors[0xfab],None)
                quest(STEALTH,mark,0,0x20000000)
                restart()
                assert quest(STEALTH,0,0,0x20000000)['retry']>0
                quest(EXPERIMENT,0,1)
                until(p,talk(0x1c23),'chat',lambda e:'active Stealth and Speed' in str(e))
                print('PASS Drudge kill, failure, retry, no Recluse payout after restart',flush=True)
            purchases=[(0x3724,0x1744,2,1)]
            if not args.fail_stealth:
                purchases.extend([(0x2f8e,0x10fa,500,2),(0x2f8f,0x2ad4,500,1)])
            for vendor,good,price,count in purchases:
                shop=until(p,talk(vendor),'shop')
                offer=next(o for o in shop['offers'] if o['entity']==0x47000000+good and o['price']==price)
                for _ in range(count):
                    time.sleep(.4)
                    mark=len(p.events)
                    p.send('shop_buy',vendor=actor(vendor),offer=offer['id'])
                    until(p,mark,'chat',lambda e:'Bought ' in str(e))
                p.send('shop_close',vendor=actor(vendor))
            restart()
            if args.fail_stealth:
                # The normal run covers captured Give. Exercise UseWith separately
                # while the other quest is failed and Broth is not underway.
                mushroom=owned(0x1744)
                approach(0x892)
                quest(EXPERIMENT,use(p,mushroom,actor(0x892)),2)
                restart()
                assert mushroom not in bag
                quest(STEALTH,0,0,0x20000000)
                quest(EXPERIMENT,0,2)
                mark=talk(KANTEN)
                quest(EXPERIMENT,mark,0,0x30000000)
                potion=collect(0x1745,mark)
                restart()
                assert potion in bag
                quest(STEALTH,0,0,0x20000000)
                print('PASS mushroom UseWith and saved potion after failed Stealth',flush=True)
                return
            if args.later:
                for mob,d in [(0xf98,0x10a4),(0xf97,0xeff)]:
                    mark=kill(p,actors[mob],d)
                    collect(d,mark)
                    if mob==0xf98:
                        mid=actor(mob)
                        corpse=until(p,mark,'container_state',lambda e:e['id']==mid and e['open'])
                        armor=until(p,mark,'object',lambda e:e.get('entity')==local(0x3e06))['id']
                        move=until(p,mark,'container_state',lambda e:e['id']==mid and e['open'] and len(e['items'])==1)
                        assert move['items']==[armor] and len(corpse['items'])==2
                        time.sleep(1.1)
                        take_mark=len(p.events)
                        p.send('take_item',container=mid,id=armor,**{'from':0})
                        rags=collect(0x3e06,take_mark)
                        view=inspect(rags)
                        assert 'Sturdiness' in view and 'Available enchantment slots' in view,view[-650:]
                        print('PASS enchanted Rags from a real corpse with a free slot',flush=True)
                print('PASS Runt and Veteran drops',flush=True)
            approach(KANTEN)
            print('PASS Sabine and Wolfgang purchases',flush=True)
            spike=owned(0x10a4)
            for i,(d,n) in enumerate([(0x10a4,1),(0x2ad4,250),(0xeff,1)]):
                quest(KJ[i],give(KANTEN,d,n,i==1 or (i==0 and not args.later)),0,0x30000000)
            for plant in [0x171c,0x171d]:
                collect(plant,talk(plant))
            approach(KANTEN)
            quest(KJ[3],give(KANTEN,0x171c),2)
            restart()
            quest(KJ[3],0,2)
            if args.later:
                assert spike not in bag
            else:
                assert owned(0x10a4)==spike
                assert until(p,0,'object',lambda e:e.get('id')==spike)['quantity']==2
            coal=owned(0x2ad4)
            assert until(p,0,'object',lambda e:e.get('id')==coal)['quantity']==750
            approach(KANTEN)
            quest(KJ[3],give(KANTEN,0x171d),0,0x30000000)
            mark=give(KANTEN,0x10fa,20)
            quest(KJ[4],mark,0,0x30000000)
            mark=talk(0x1c23)
            quest(STEALTH,mark,2)
            quest(STEALTH,mark,0,0x30000000)
            approach(0x892)
            mushroom=owned(0x1744)
            quest(EXPERIMENT,give(0x892,0x1744),2)
            restart()
            quest(EXPERIMENT,0,2)
            assert mushroom not in bag
            mark=talk(KANTEN)
            quest(EXPERIMENT,mark,0,0x30000000)
            potion=collect(0x1745,mark)
            restart()
            assert potion in bag and owned(0x1745)==potion
            print('PASS Recluse phase and completion, cauldron, report and potion persisted',flush=True)
            for qid in KJ:
                quest(qid,0,0,0x30000000)
            for key,value in [(0x12c,37500),(0xc1c,2773)]:
                until(p,0,'quality',lambda e:e['key']==key and int(e['value'])==value)
            print('PASS Kanten rewards, persistent dye phase and stack remainders',flush=True)
            if args.later:
                for trainer,qid in [(CLICK,MARTIAL),(CLACKETY,SPELL),(CHEX,HELM)]:
                    q=quest(qid,talk(trainer),1)
                    assert q['level']==13 and not q['expires'] and q['remaining']==-1,q
                restart()
                reg=until(p,0,'craft_registry',lambda e:ARMOR in e['recipes'] and WEAPON in e['recipes'])
                for recipe in (ARMOR,WEAPON,0x6f002843):
                    assert any(r['id']==recipe for r in reg['catalog']),reg.get('unresolved',[])[:5]
                print('PASS three Drudge tutors and both practice recipes',flush=True)
                shop=until(p,talk(0x3724),'shop')
                offers={o['entity']:o for o in shop['offers']}
                for d in (0x10f2,0x10f4,0x10fe,0x141f,0x27a3):
                    assert 0x47000000+d in offers
                silver=offers[0x470010fe]
                for _ in range(4):
                    time.sleep(.4)
                    mark=len(p.events)
                    p.send('shop_buy',vendor=actor(0x3724),offer=silver['id'])
                    until(p,mark,'chat',lambda e:'Bought ' in str(e))
                p.send('shop_close',vendor=actor(0x3724))
                restart()
                approach(0x82c)
                products={local(d) for d in (0x453b,0x4544,0x4537,0x4551,0xf74)}
                for recipe,material,skill in [(ARMOR,0x10f4,0x6f005bb4),(WEAPON,0x10f2,0x6f005bb5)]:
                    assert next(r for r in reg['catalog'] if r['id']==recipe)['skill']==skill
                    iid=owned(material)
                    for attempt in range(16):
                        time.sleep(1.1)
                        mark=len(p.events)
                        p.send('craft_validate',recipe=recipe,ordinal=1,item=iid,spinner=1)
                        assert until(p,mark,'craft_ingredient')['error']==0
                        p.send('craft_execute',recipe=recipe,spinner=1,helper=iid,ingredients=[dict(ordinal=1,item=iid)])
                        reply=until(p,mark,'craft_complete',lambda e:e['recipe']==recipe)
                        progress=until(p,mark,'craft_skills')['progress'][0]
                        assert progress['id']==skill
                        supply=until(p,mark,'object',lambda e:e.get('container')==p.id and e.get('entity')==local(material))
                        assert supply['quantity']==1300-13*(attempt+1)
                        iid=supply['id']
                        if reply['error']==0:
                            until(p,mark,'object',lambda e:e.get('container')==p.id and e.get('entity') in products)
                            break
                    else:
                        raise AssertionError('No successful practice roll')
                manufacture(0x6f002843,0x10fe,0x2de3)
                restart()
                owned(0x2de3)
                print('PASS both practice crafts, quantities and crafted Athame',flush=True)
                mark=kill(p,actors[0x448b],0x4539)
                tooth=collect(0x4539,mark)
                # The first roll after restart (586) also awards Bone Leggings.
                # The equipment observation is independent of the lesson tooth.
                mid=actor(0x448b)
                leggings=until(p,mark,'object',lambda e:e.get('entity')==local(0xee2))['id']
                move=until(p,mark,'container_state',lambda e:e['id']==mid and e['open'] and e['items']==[leggings])
                time.sleep(1.1)
                pickup=len(p.events)
                p.send('take_item',container=mid,id=leggings,**{'from':0})
                saved_legs=collect(0xee2,pickup)
                assert saved_legs!=leggings
                print('PASS Veld Carenzi tooth and independent Bone Leggings pickup',flush=True)
                collect(0x4533,talk(0x4536))
                collect(0x453c,talk(0x4582))
                for trainer,qid,parts in [
                    (CHEX,HELM,[(0x453b,1),(0x10f3,300),(0x4539,3),(0x4533,10),(0x453c,1)]),
                    (CLACKETY,SPELL,[(0x4544,1),(0x141f,200),(0x27a3,200),(0x454a,3)]),
                    (CLICK,MARTIAL,[(0x4551,1),(0x10f5,200),(0x4482,4)])]:
                    approach(trainer)
                    for d,n in parts:
                        if d==0x4539:
                            give(trainer,d,item=tooth)
                            n-=1
                        mark=give(trainer,d,n,d==0x10f5)
                    if trainer==CHEX:
                        quest(qid,mark,0,0x30000000)
                    else:
                        quest(qid,mark,2)
                    print('PASS supplies',hex(qid),flush=True)
                restart()
                assert owned(0xee2)==saved_legs and saved_legs in bag
                print('PASS 7230 corpse equipment identity across restart',flush=True)
                talk(0x4549)
                collect(0x4548,talk(0x4546))
                approach(0x4547)
                give(0x4547,0x2de3)
                collect(0x4545,give(0x4547,0x4548))
                approach(CLACKETY)
                quest(SPELL,give(CLACKETY,0x4545),0,0x30000000)
                print('PASS Clackety and Kybee',flush=True)
                mark=talk(0x455a)
                jug=collect(0x4556,mark)
                collect(0x4555,mark)
                approach(0x4553)
                mark=use(p,jug,actor(0x4553))
                bag.remove(jug)
                collect(0x4558,mark)
                approach(0x4582)
                collect(0x4554,give(0x4582,0x4555))
                approach(0x455a)
                give(0x455a,0x4558)
                collect(0x4557,give(0x455a,0x4554))
                approach(CLICK)
                quest(MARTIAL,give(CLICK,0x4557),0,0x30000000)
                restart()
                for qid in [HELM,SPELL,MARTIAL]:
                    quest(qid,0,0,0x30000000)
                learned=set(range(0x6f005bbd,0x6f005bc1))|set(range(0x6f005bc4,0x6f005bcd))|{0x6f005c64,0x6f005c65}
                reg=until(p,0,'craft_registry')
                assert learned<=set(reg['recipes'])
                missing=learned-{r['id'] for r in reg['catalog']}
                assert not missing,[hex(d) for d in missing]
                entries={r['id']:r for r in reg['catalog']}
                for did,spin,difficulty in [(0x6f005c64,1,6),(0x6f005c65,20,93)]:
                    assert entries[did]['kind']=='extract'
                    assert entries[did]['difficulty'][spin]==difficulty
                assert reg['success'][511]==90.5
                for key,value in [(0x12c,40305),(0xc1c,2328)]:
                    until(p,0,'quality',lambda e:e['key']==key and int(e['value'])==value)
                print('PASS Click and Crotchet, rewards and persistent recipe catalog',flush=True)
                approach(0x82c)
                for recipe,material,product in [(0x6f005bbe,0x10f2,0x458d),(0x6f005bc9,0x10f5,0x447c)]:
                    manufacture(recipe,material,product)
                restart()
                owned(0x458d)
                owned(0x447c)
                print('PASS Spiked Cap and Short Board persisted',flush=True)
                leave(p); stop()
                # Major has difficulty 93 at its lowest spinner. Only the disposable
                # character gets prior days of Spellbinding XP and rank purchases.
                # Replay via the server's c1 records, never grant a recipe or a Totem.
                with (run/'world/characters.journal').open('ab') as journal:
                    for rank in range(1,130):
                        for raise_rank in (False,True):
                            change=dict(skill=0x6f00282d,xp=0 if raise_rank else 20000,
                                        time=int(time.time())-(130-rank)*86400,
                                        **{'raise':raise_rank})
                            record=('c1\t1\t-\t-\t'+json.dumps(change,separators=(',',':'))).encode()
                            checksum=2166136261
                            for byte in record:
                                checksum=((checksum^byte)*16777619)&0xffffffff
                            journal.write(record+f'\t{checksum:08x}\n'.encode())
                grant(0xf74,0x1cf,10,1000)
                grant(0x10fa,0x234,10,1000000)
                grant(0x27a2,0x234,10,1000000)
                grant(0x2fbb,0x1cf,1,1)
                server=start(log); p=connect(); bag=current_bag()

                def validate(recipe,level,slot,iid,allowed):
                    mark=len(p.events)
                    p.send('craft_validate',recipe=recipe,ordinal=slot,item=iid,spinner=level)
                    result=until(p,mark,'craft_ingredient')
                    assert (result['error']==0)==allowed,result

                minor,major=0x6f005c64,0x6f005c65
                cap=owned(0x458d)
                approach(0x82e)
                validate(minor,1,1,cap,False)
                charm=owned(0x2fbb)
                enchanted=owned(0x458d,use(p,charm,cap))
                assert enchanted!=cap
                validate(minor,1,1,enchanted,True)
                validate(major,19,1,enchanted,False)
                validate(major,20,1,enchanted,True)
                validate(major,20,4,owned(0x27a2),True)
                validate(minor,1,4,owned(0x27a2),False)
                inputs=[enchanted,owned(0xf74),owned(0x27a4),owned(0x10fa)]
                for ordinal,iid in enumerate(inputs[1:],2):
                    validate(minor,1,ordinal,iid,True)
                time.sleep(1.1)
                mark=len(p.events)
                p.send('craft_execute',recipe=minor,spinner=1,helper=enchanted,
                       ingredients=[dict(ordinal=i,item=v) for i,v in enumerate(inputs,1)])
                result=until(p,mark,'craft_complete',lambda e:e['recipe']==minor)
                assert until(p,mark,'craft_skills')['progress'][0]['level']==130
                assert result['error']==0,result
                totem=owned(0x2f31,mark)
                restart()
                assert not set([enchanted,cap,charm]) & set(bag)
                assert totem in bag
                print('PASS both extraction predicates, consumed source and persisted Totem',flush=True)
                approach(0x82c)
                manufacture(0x6f005bbe,0x10f2,0x458d)
                restart()
                new_cap=owned(0x458d)
                charged=owned(0x458d,use(p,totem,new_cap))
                restart()
                assert charged in bag and totem not in bag and new_cap not in bag
                validate(minor,1,1,charged,True)
                print('PASS Totem applied to a second cap and persisted after restart',flush=True)
                approach(0x82e)

                def quantity(d):
                    return sum(e['quantity'] for e in p.events if e['event']=='object'
                               and e.get('entity')==local(d) and e.get('container')==p.id)
                materials=[0xf74,0x27a4,0x27a2]
                before=[quantity(d) for d in materials]
                inputs=[charged]+[owned(d) for d in materials]
                mark=len(p.events)
                p.send('craft_execute',recipe=major,spinner=20,helper=charged,
                       ingredients=[dict(ordinal=i,item=v) for i,v in enumerate(inputs,1)])
                extracted(mark,major,True)
                token=owned(0x2f31,mark)
                restart()
                assert token in bag and charged not in bag and token!=totem
                assert [a-quantity(d) for a,d in zip(before,materials)]==[1,48,2]
                print('PASS Major extraction, exact material counts and saved Totem',flush=True)
                assert rags in bag
                combined=owned(0x3e06,use(p,token,rags))
                restart()
                assert combined in bag and token not in bag and rags not in bag
                view=inspect(combined)
                assert 'Sturdiness' in view and 'Workshop infusion' in view and 'Available enchantment slots' not in view
                # Compare both recipes on the same persisted two-charge item.
                # Fork the stopped disposable world, never a live journal.
                leave(p)
                stop()
                original = world
                world = shutil.copytree(original, run / 'minor-pair')
                server=start(log); p=connect(); bag=current_bag()
                assert combined in bag
                approach(0x82e)
                minor_materials=[0xf74,0x27a4,0x10fa]
                before=[quantity(d) for d in minor_materials]
                inputs=[combined]+[owned(d) for d in minor_materials]
                validate(minor,1,1,combined,True)
                mark=len(p.events)
                p.send('craft_execute',recipe=minor,spinner=1,helper=combined,
                       ingredients=[dict(ordinal=i,item=v) for i,v in enumerate(inputs,1)])
                extracted(mark,minor,False)
                selected=owned(0x2f31,mark)
                restart()
                assert selected in bag and combined not in bag
                assert [a-quantity(d) for a,d in zip(before,minor_materials)]==[1,3,1]
                assert {e['id'] for e in p.events if e['event']=='object'
                        and e.get('container')==p.id and e.get('entity')==local(0x2f31)} == {selected}
                view=inspect(selected)
                assert ('Sturdiness: +1 armor (spellcraft 9)' in view) != ('Armor infusion: +3' in view),view
                print('PASS Minor extracted one intact charge from two and persisted its ID',flush=True)
                leave(p)
                stop()
                world=original
                server=start(log); p=connect(); bag=current_bag()
                assert combined in bag
                approach(0x82e)
                inputs=[combined]+[owned(d) for d in materials]
                before=[quantity(d) for d in materials]
                mark=len(p.events)
                p.send('craft_execute',recipe=major,spinner=20,helper=p.id,
                       ingredients=[dict(ordinal=i,item=v) for i,v in enumerate(inputs,1)])
                extracted(mark,major,True)
                first=owned(0x2f31,mark)
                second=until(p,mark,'object',lambda e:e.get('entity')==local(0x2f31) and e['id']!=first and e.get('container')==p.id)['id']
                restart()
                assert set([first,second])<=set(bag) and combined not in bag
                assert [a-quantity(d) for a,d in zip(before,materials)]==[1,48,2]
                views=[inspect(first)]
                time.sleep(.2)  # Examine has a 100 ms per-peer cooldown.
                views.append(inspect(second))
                assert sum('Sturdiness' in v for v in views)==1 and sum('Armor infusion: +3' in v for v in views)==1
                print('PASS Major extracted two distinct Totems with persistent IDs and effects',flush=True)
                typed,other=(first,second) if 'Sturdiness' in views[0] else (second,first)
                approach(0x82c)
                manufacture(0x6f005bbe,0x10f2,0x458d)
                restart()
                new_cap=owned(0x458d)
                enchanted=owned(0x458d,use(p,typed,new_cap))
                restart()
                assert enchanted in bag and other in bag and typed not in bag and new_cap not in bag
                assert 'Sturdiness: +1 armor (spellcraft 9)' in inspect(enchanted)
                print('PASS reapplied captured Sturdiness to crafted armor with original rank',flush=True)
            else:
                assert not set(until(p,0,'craft_registry')['recipes'])&{ARMOR,WEAPON}
            result=dict(status='PASS',later=args.later,quests=KJ)
            (run/'result.json').write_text(json.dumps(result))
            print('PASS',run,result)
        finally:
            for i,peer in enumerate(peers):
                (run/f'peer-{i}.json').write_text(json.dumps(peer.events))
                peer.close()
            stop()


if __name__ == '__main__':
    main()
