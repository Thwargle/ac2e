"""Early Osteth quests with real UDP using disposable stores, test travel and
one-hit targets at prepared homes. Only the starting XP is seeded.
"""
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import time
import uuid

from prepare_content import prepare
from test_expansion_characters import port_pair
from test_gameplay import status_grant, until
from test_network import ROOT, SERVER, DAT_DIRECTORY, Peer

INCURSION = 0x4000008c
BROTH, MIST = 0x40000022, 0x4000005b
CAULDRON, SHRINE, FOUNT = 0x47000892, 0x470012f8, 0x470012f7
POTION, CRACKED, OPAL, BOOTS = 0x4700117c, 0x4700119c, 0x4700119b, 0x47001198
TARGETS = [0x47000f8b, 0x47001276, 0x47000fc0, 0x47000f8d, 0x47000f96]
DROPS = [0x47000f53, 0x4700109e, 0x47000f79, 0x47000f55, 0x47000f58]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--later', action='store_true')
    parser.add_argument('--client-data', default=str(DAT_DIRECTORY))
    args = parser.parse_args()
    run = ROOT / 'Saved/AC2NetworkTests' / ('osteth-' + uuid.uuid4().hex)
    run.mkdir(parents=True)
    version = '7230' if args.later else '7148'
    port = port_pair()
    print(run, flush=True)
    patched = not DAT_DIRECTORY.samefile(Path(args.client_data))

    actors = {
        CAULDRON:0x47002f43, SHRINE:0x470031c6, FOUNT:0x470031c5, 0x47000fb1:0x470025d4,
        0x470016a7:0x4700239f, 0x47001079:0x47002388, 0x47001075:0x47002377,
        **dict(zip(TARGETS,[0x47002af7,0x470021bf,0x4700222e,0x47002a5b,0x470029e9])),
    }

    def local(did):
        return {**dict(zip(DROPS,[0x4700060c,0x47000608,0x47000609,0x4700060b,0x4700060a])),
                POTION:0x47000606, CRACKED:0x47000615, OPAL:0x47000616,
                BOOTS:0x47000617}.get(did,did) if patched else did

    prepare(DAT_DIRECTORY, run / 'prepared.tsv')
    rows = [line.split('\t') for line in (run / 'prepared.tsv').read_text(encoding='utf-8').splitlines()
            if line.startswith('8140')]
    def find(d):
        matches = [r for r in rows if int(r[1],16)==d and (d not in TARGETS or 0<int(r[3],16)&65535<=64)]
        assert matches and (d in TARGETS or len(matches)==1), (hex(d),matches[:3])
        return matches[0]
    pot, shrine, fount = map(find,[CAULDRON,SHRINE,FOUNT])
    pack = [pot,shrine,fount,*map(find,TARGETS)]
    spymaster,prowler,slinker = 0x470016a7,0x47001079,0x47001075
    def homes(d):
        return [r for r in rows if int(r[1],16)==d and 0<int(r[3],16)&65535<=64]
    route = [homes(spymaster)[0]]
    enemies = {0:iter(homes(prowler)),1:iter(homes(slinker))}
    route += [next(enemies[i]) for i in [0,1,0,0,1,0,1,0,1,1]]
    guard=next(r for r in rows if r[0]=='8140d60100000003')
    pack.extend([*route,guard])
    content = run / 'world.tsv'
    content.write_text('pyrealium-world-v4\n' + '\n'.join('\t'.join(r) for r in pack) + '\n')
    encounters = run / 'encounters.tsv'
    encounters.write_text('pyrealium-encounters-v1\nplayer\t1000\t1\t1000\t30\nregen\t1000\t1000\t1000\n' +
                          ''.join(f'npc\t{d:08x}\t1\t1\t60000\t3\t300000\t2\t4\n' for d in [*TARGETS,spymaster,prowler,slinker]) +
                          'npc\t47000fb1\t50000\t10000\t300\t3\t300000\t1\t0\n')
    server, character, peers = None, None, []
    env = dict(os.environ, PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1')

    def start(log):
        offset = (run/"server.log").stat().st_size
        p = subprocess.Popen([str(SERVER), 'serve', '--bind', f'127.0.0.1:{port}', '--account', 'local',
                              '--data', str(run / 'world'), '--game-data', str(DAT_DIRECTORY),
                              '--content', str(content), '--encounters', str(encounters),
                              '--initialize-ui', 'true', '--portals', 'false',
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
            pending = run / 'world/stop.pending'
            pending.write_text('stop\n')
            pending.replace(run / 'world/stop.request')
            assert server.wait(timeout=30) == 0, (run / 'server.log').read_text()[-800:]

    def connect(create=False):
        p = Peer(); peers.append(p)
        p.send('connect', host='127.0.0.1', port=port, account='local', version=version, dat_directory=args.client_data); p.wait('characters')
        if create:
            p.send('create', name=create, race=1, sex=4096, start_area=0, physical=[[1, 1], [2, 1]])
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
        spawned=until(p, 0, 'object', lambda e: e['id'] == str(int(row[0], 16)))
        stock=int(row[1],16)
        assert spawned['entity']==(actors[stock] if patched else stock), (hex(stock),spawned['entity'])
        time.sleep(.25)
        return mark

    def use(p, item, target='0'):
        time.sleep(1.1); mark = len(p.events); p.send('use', item=item, target=target); return mark

    def quest(p,mark,did,phase,reason=None):
        ev = until(p,mark,'quests',lambda e:any(q['id']==did and q['phase']==phase for q in e['items']))
        q = next(q for q in ev['items'] if q['id']==did)
        assert q['level']=={BROTH:10,MIST:12,INCURSION:13}[did],q
        assert q['status']==(0x10000000 if phase else 0x30000000),q
        assert q['expires']==bool(phase),q
        if phase:
            assert 0<q['remaining']<={BROTH:21600,MIST:7200,INCURSION:3600}[did],q
        else:
            assert q['remaining']==-1 and 0<q['retry']<=72000,q
        if reason is not None:
            assert ev['update']==reason,ev
        return q

    def owned(p, did, mark=0):
        return until(p, mark, 'object', lambda e:e.get('entity')==local(did) and e.get('container')==p.id)['id']

    def give(p, row, did, slot):
        ident = owned(p,did)
        time.sleep(.35)
        mark = len(p.events)
        p.send('give_item', id=ident, target=str(int(row[0],16)), quantity=1,
               recipient_type=0x2004f, **{'from':slot})
        return mark

    def boon(p,mark):
        buff = status_grant(p, mark, 0x700006e9, 13)
        assert buff['duration']==3600 and buff['flags']==0x42,buff
        base = next(int(e['value']) for e in reversed(p.events) if e['event']=='quality' and e['key']==0x101 and e['table']==4 and e.get('id') is None)
        until(p,mark,'quality',lambda e:e['key']==0x108 and e.get('id') is None and int(e['value'])==base+100)
        return buff['cast']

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
            owned(p,drop,start)
        return mark

    def leave(p):
        mark = len(p.events)
        p.send('logout', id=p.id)
        until(p, mark, 'selection')
        p.close()

    with (run/'server.log').open('w') as log:
        try:
            server = start(log)
            p = connect('Tanacha Tester')
            character = p.id
            leave(p); stop()
            subprocess.run([str(SERVER),'player-state','--data',str(run/'world'),'--account','local',
                            '--character-id',str(character),'--event','x,11004'],
                           check=True,env=env,stdout=subprocess.DEVNULL,creationflags=0x08000000)
            server=start(log); p=connect()
            at(p,pot)
            quest(p,use(p,str(int(pot[0],16))),BROTH,1,0x10000000)
            slots = {}
            for n,d in enumerate(DROPS):
                mark=kill(p,pack[n+3],d)
                quest(p,mark,BROTH,1,0x20000000)
                ident=owned(p,d,mark)
                slots[d]=until(p,mark,'inventory_acquired',lambda e:e['id']==ident)['slot']
                print('PASS kill and loot',hex(d),flush=True)
                if n==0:
                    at(p,pot)
                    quest(p,give(p,pot,d,slots[d]),BROTH,1,0x20000000)
                    leave(p); stop(); server=start(log); p=connect()
                    quest(p,0,BROTH,1)
            at(p,pot)
            for d in DROPS[:0:-1]:
                last = d==DROPS[1]
                quest(p,give(p,pot,d,slots[d]),BROTH,2 if last else 1,0x20000002 if last else 0x20000000)
            leave(p); stop(); server=start(log); p=connect()
            quest(p,0,BROTH,2)
            at(p,pot)
            mark=use(p,str(int(pot[0],16)))
            quest(p,mark,BROTH,0,0x30000000)
            def award(p,mark,total,points):
                for key,value in [(0x12c,total),(0x7ac20003,points)]:
                    until(p,mark,'quality',lambda e:e['key']==key and int(e['value'])==value)
            award(p,mark,11864,800)  # seed + five 2 XP enemies + 850 quest XP
            broth=owned(p,POTION,mark)
            grant=until(p,mark,'inventory_acquired',lambda e:e['id']==broth)
            assert grant['from']==str(int(pot[0],16)) and grant['owner']==p.id
            cast=boon(p,use(p,broth))
            print('PASS five ingredients, final brew, 850 XP, 800 points, boon',flush=True)
            at(p,shrine)
            mark=use(p,str(int(shrine[0],16)))
            quest(p,mark,MIST,1,0x10000000)
            stone=owned(p,CRACKED,mark)
            slot=until(p,mark,'inventory_acquired',lambda e:e['id']==stone)['slot']
            at(p,fount)
            mark=give(p,fount,CRACKED,slot)
            quest(p,mark,MIST,2,0x20000002)
            opal=owned(p,OPAL,mark)
            slot=until(p,mark,'inventory_acquired',lambda e:e['id']==opal)['slot']
            leave(p); stop(); server=start(log); p=connect()
            assert owned(p,OPAL)==opal and abs(boon(p,0)-cast)<2
            quest(p,0,MIST,2)
            at(p,shrine)
            mark=give(p,shrine,OPAL,slot)
            quest(p,mark,MIST,0,0x30000000)
            award(p,mark,12664,1050)
            boots=owned(p,BOOTS,mark)
            leave(p); stop(); server=start(log); p=connect()
            assert owned(p,BOOTS)==boots
            quest(p,0,MIST,0)
            quest(p,0,BROTH,0)
            assert abs(boon(p,0)-cast)<2
            bag = until(p,0,'inventory',lambda e:boots in e['items'])['items']
            mark = len(p.events)
            p.send('equip',id=boots,location=16,slot=bag.index(boots))
            ack=until(p,mark,'inventory_result',lambda e:e['id']==boots)
            assert ack['status']==0 and ack['equipped']==16,ack
            print('PASS Mist Shrine, Fount, repaired Opal, wearable boots and restart',flush=True)
            for n,row in enumerate(route):
                mark=kill(p,row,None)
                quest(p,mark,INCURSION,0 if n==10 else 1,0x10000000 if n==0 else 0x30000000 if n==10 else 0x20000000)
                if n==5:
                    leave(p); stop(); server=start(log); p=connect()
                    quest(p,0,INCURSION,1)
            until(p,mark,'quality',lambda e:e['key']==0x12c and int(e['value'])==12664+22+1100)
            leave(p); stop(); server=start(log); p=connect()
            quest(p,0,INCURSION,0)
            print('PASS Spymaster and interleaved Prowler/Slinker counts with restart',flush=True)
            leave(p); stop(); server=start(log)
            p=connect('Opal Tester')
            character=p.id
            leave(p); stop()
            subprocess.run([str(SERVER),'player-state','--data',str(run/'world'),'--account','local',
                            '--character-id',str(character),'--event','x,2904'],
                           check=True,env=env,stdout=subprocess.DEVNULL,creationflags=0x08000000)
            server=start(log); p=connect()
            at(p,shrine)
            quest(p,use(p,str(int(shrine[0],16))),MIST,1,0x10000000)
            mark=at(p,guard)
            p.send('attack',id=str(int(guard[0],16)))
            until(p,mark,'death',lambda e:e['dead']==1)
            def failed(p,mark):
                event=until(p,mark,'quests',lambda e:any(q['id']==MIST and q['status']==0x20000000 for q in e['items']))
                row=next(q for q in event['items'] if q['id']==MIST)
                assert row['remaining']==-1 and 0<row['retry']<=72000 and row['phase']==0,row
                return event
            assert failed(p,mark)['update']==0x40000000
            leave(p); stop(); server=start(log); p=connect()
            failed(p,0)
            print('PASS Mist death and persisted failure',flush=True)
            result=dict(mist_failure=True,incursion_xp=1100,status='PASS',broth_xp=850,mist_xp=800,points=1050,boots=boots,restarts=10)
            (run/'result.json').write_text(json.dumps(result))
            print('PASS',run,result)
        finally:
            for i,peer in enumerate(peers):
                (run/f'peer-{i}.json').write_text(json.dumps(peer.events))
                peer.close()
            stop()


if __name__ == '__main__':
    main()
