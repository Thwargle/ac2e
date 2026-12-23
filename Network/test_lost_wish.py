"""Local Lost Wish kill, corpse, craft and pattern-use regression for both client DATs.

Disposable store, test travel and low-health actors at prepared homes.
No recipe, material, counter or XP grants bypass the server.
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
from test_gameplay import until
from test_network import ROOT, SERVER, DAT_DIRECTORY, Peer

QUEST = 0x40000115
MIX, PATTERN = 0x6f001f1c, 0x6f001f1d
SADDLES = {0x6f001f22, 0x6f001f23, 0x6f001f24}
SLIME, VENOM, SADDLE = 0x470017fc, 0x470017fd, 0x470017e1
CURE, HIDE, SCROLL = 0x470017e2, 0x470017e3, 0x470017e8
TARGETS = [0x4700181b, 0x47001821, 0x47001820]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--later', action='store_true')
    parser.add_argument('--client-data', default=str(DAT_DIRECTORY))
    args = parser.parse_args()
    run = ROOT / 'Saved/AC2NetworkTests' / ('lost-wish-' + uuid.uuid4().hex)
    run.mkdir(parents=True)
    version = '7230' if args.later else '7148'
    port = port_pair()
    print(run, flush=True)
    patched = not DAT_DIRECTORY.samefile(Path(args.client_data))

    def local(did):
        return {SLIME:0x4700089a, VENOM:0x47000899, SADDLE:0x4700089c, CURE:0x4700089b,
                HIDE:0x47000806, SCROLL:0x4700089d, 0x470017ed:0x4700089e}.get(did, did) if patched else did

    prepare(DAT_DIRECTORY, run / 'prepared.tsv')
    rows = [line.split('\t') for line in (run / 'prepared.tsv').read_text(encoding='utf-8').splitlines()
            if line.startswith('8140')]
    pack = []
    for target, count in zip(TARGETS, (11,10,5)):
        homes = [r for r in rows if int(r[1],16) == target and 0 < int(r[3],16) & 65535 <= 64]
        assert len(homes) >= count
        pack.extend(homes[:count])
    content = run / 'world.tsv'
    content.write_text('pyrealium-world-v4\n' + '\n'.join('\t'.join(r) for r in pack) + '\n')
    encounters = run / 'encounters.tsv'
    encounters.write_text('pyrealium-encounters-v1\nplayer\t1000\t1\t1000\t30\nregen\t1000\t1000\t1000\n' +
                          ''.join(f'npc\t{d:08x}\t1\t1\t60000\t3\t300000\t2\t4\n' for d in TARGETS))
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
            p.send('create', name='Lost Wish Tester', race=1, sex=4096, start_area=0, physical=[[1, 1], [2, 1]])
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
        until(p, 0, 'object', lambda e: e['id'] == str(int(row[0], 16)))
        time.sleep(.25)
        return mark

    def use(p, item, target='0'):
        time.sleep(1.1); mark = len(p.events); p.send('use', item=item, target=target); return mark

    def quest(p, mark, phase, reason=None):
        event = until(p, mark, 'quests', lambda e:any(q['id']==QUEST and q['phase']==phase for q in e['items']))
        row = next(q for q in event['items'] if q['id']==QUEST)
        assert row['level'] == 8 and row['status'] == (0x10000000 if phase else 0x30000000), row
        assert row['expires'] == (phase == 1), row
        if phase == 1:
            assert 0 < row['remaining'] <= 172800, row
        else:
            assert row['remaining'] == -1, row
        if not phase:
            assert 0 < row['retry'] <= 72000, row
        if reason is not None:
            assert event['update'] == reason, event
        return row

    def owned(p, did, mark=0):
        return until(p, mark, 'object', lambda e:e.get('entity')==local(did) and e.get('container')==p.id)['id']

    def craft(p, recipe, ids, success=True):
        time.sleep(1.1)
        mark = len(p.events)
        p.send('craft_execute', recipe=recipe, spinner=0, helper=p.id, ingredients=ids)
        assert (until(p,mark,'craft_complete')['error']==0) == success
        return mark

    def registry(p, mark, recipe):
        event = until(p,mark,'craft_registry',lambda e:recipe in e['recipes'])
        assert recipe not in event.get('unresolved',[]), event.get('unresolved')
        return next(r for r in event['catalog'] if r['id']==recipe)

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
            p = connect(True)
            character = p.id
            assert MIX not in until(p,0,'craft_registry')['recipes']
            for n,row in enumerate(pack):
                mark = kill(p,row,{0:SLIME,11:VENOM,21:SADDLE}.get(n))
                quest(p,mark,2 if n==25 else 1,0x10000000 if n==0 else 0x20000002 if n==25 else 0x20000000)
                if n == 0:
                    recipe = registry(p,mark,MIX)
                    assert [x['choices'] for x in recipe['ingredients']] == [[local(VENOM)],[local(SLIME)]]
                if n == 10:
                    leave(p)
                    stop()
                    server = start(log)
                    p = connect()
                    quest(p,0,1)
                    registry(p,0,MIX)
                    print('PASS first ten kills and restart',flush=True)
                if n == 11:
                    inputs = [owned(p,VENOM),owned(p,SLIME)]
                    craft(p,MIX,inputs[::-1],False)
                    owned(p,CURE,craft(p,MIX,inputs))
                    print('PASS antidote',flush=True)
            registry(p,mark,PATTERN)
            inputs = [owned(p,CURE),owned(p,HIDE),owned(p,SADDLE)]
            leave(p)
            stop()
            server = start(log)
            p = connect()
            quest(p,0,2)
            recipe = registry(p,0,PATTERN)
            assert [x['choices'] for x in recipe['ingredients']] == [[local(d)] for d in (CURE,HIDE,SADDLE)]
            for ordinal,item in enumerate(inputs,1):
                mark = len(p.events)
                p.send('craft_validate',recipe=PATTERN,ordinal=ordinal,item=item,spinner=0)
                assert until(p,mark,'craft_ingredient')['error']==0
            craft(p,PATTERN,inputs[::-1],False)
            mark = craft(p,PATTERN,inputs)
            quest(p,mark,3,0x20000003)
            pattern = owned(p,SCROLL,mark)
            leave(p)
            stop()
            server = start(log)
            p = connect()
            quest(p,0,3)
            assert pattern == owned(p,SCROLL)
            before = int(until(p,0,'quality',lambda e:e['key']==0x12c and e['table']==12)['value'])
            mark = use(p,pattern)
            quest(p,mark,0,0x30000000)
            receipt = until(p,mark,'chat',lambda e:e['text'].get('key')==0xdaa117f4)
            assert 'Lost Wish Curse of the Undead' in receipt['text']['resolved'] and ' 500 ' in receipt['text']['resolved'],receipt
            for recipe in SADDLES:
                registry(p,mark,recipe)
            until(p,mark,'craft_remove_recipe',lambda e:e['recipe']==PATTERN)
            until(p,mark,'quality',lambda e:e['key']==0x12c and int(e['value'])==before+500)
            leave(p)
            stop()
            server = start(log)
            p = connect()
            quest(p,0,0)
            registry_event = until(p,0,'craft_registry')
            assert SADDLES.issubset(registry_event['recipes']) and PATTERN not in registry_event['recipes']
            assert pattern not in until(p,0,'inventory')['items']
            assert int(until(p,0,'quality',lambda e:e['key']==0x12c and e['table']==12)['value']) == before+500
            owned(p,0x470017ed,craft(p,min(SADDLES),[]))
            leave(p)
            assert sum(1 for peer in peers for e in peer.events if e['event']=='quests' and not e['replace']
                       and any(q['id']==QUEST for q in e['items'])) == 28
            result = dict(status='PASS',quest=QUEST,kills=26,turn_in_xp=500,recipes=sorted(SADDLES),restarts=4)
            (run/'result.json').write_text(json.dumps(result))
            print('PASS',run,result)
        finally:
            for i,peer in enumerate(peers):
                (run/f'peer-{i}.json').write_text(json.dumps(peer.events))
                peer.close()
            stop()


if __name__ == '__main__':
    main()
