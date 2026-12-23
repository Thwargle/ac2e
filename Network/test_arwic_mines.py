"""Arwic lesson acceptance: native placements, real UDP, disposable character store.

The quick run uses a 20 HP Outcast. --scaled starts the disposable player
at level 22 and uses the normal Outcast combat record without an override.
"""
import argparse
from pathlib import Path
from test_expansion_characters import port_pair
import json
import math
import os
import subprocess
import time
import uuid
from test_network import ROOT, SERVER, DAT_DIRECTORY, Peer
from test_gameplay import panel_text, until
from prepare_content import prepare

NPC, OUTCAST, HAMMER, IRON = 0x470015AD, 0x470015AC, 0x470015A9, 0x470010F3
SWORD, GLYPH, GUIDE, RECIPE, QUEST = 0x470015AA, 0x4700109F, 0x47002917, 0x6F001F0E, 0x400000C1
MILLER, REFERRAL = 0x470015C4, 0x400000C2
XP, POINTS = 0x12C, 0x7AC20003


def main():
    run = ROOT / 'Saved/AC2NetworkTests' / ('arwic-mines-' + uuid.uuid4().hex)
    run.mkdir(parents=True)
    parser = argparse.ArgumentParser()
    parser.add_argument('--later', action='store_true')
    parser.add_argument('--client-data', default=str(DAT_DIRECTORY))
    parser.add_argument('--scaled', action='store_true')
    args = parser.parse_args()
    award = 1 if args.scaled else 150
    version = '7230' if args.later else '7148'
    port = port_pair()
    print(run, flush=True)
    patched = not DAT_DIRECTORY.samefile(Path(args.client_data))
    def local(did):
        return {HAMMER:0x4700126d, SWORD:0x47000b21, IRON:0x470006c1,
                GUIDE:0x470006cd, GLYPH:0x470010ae}.get(did, did) if patched else did
    prepare(DAT_DIRECTORY, run / 'prepared.tsv')
    rows = [line.split('\t') for line in (run / 'prepared.tsv').read_text(encoding='utf-8').splitlines()
            if line.startswith('8140')]
    pack = [r for r in rows if r[0].startswith('8140d100')]
    assert len(pack) == 6 and sum(int(r[1], 16) == OUTCAST for r in pack) == 4
    overseers = [r for r in rows if int(r[1], 16) == NPC]
    assert len(overseers) == 1, 'Overseer must be present exactly once'
    npc = overseers[0]
    millers = [r for r in rows if int(r[1], 16) == MILLER]
    assert len(millers) == 1, 'The recipient of the mine referral must have a production placement'
    miller = millers[0]
    mob = next(r for r in pack if int(r[1], 16) == OUTCAST)
    content = run / 'world.tsv'
    content.write_text('pyrealium-world-v4\n' + '\n'.join('\t'.join(r) for r in [npc, miller, *pack]) + '\n')
    encounters = run / 'encounters.tsv'
    encounters.write_text((ROOT / 'AC2E/emulator/content/development-encounters.tsv').read_text() +
                          ('' if args.scaled else '\nnpc\t470015ac\t20\t1\t1500\t3\t120000\t19\t2\n'))
    server, character, peers = None, None, []
    env = dict(os.environ, PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1')

    def start(log):
        p = subprocess.Popen([str(SERVER), 'serve', '--bind', f'127.0.0.1:{port}', '--account', 'local',
                              '--data', str(run / 'world'), '--game-data', str(DAT_DIRECTORY),
                              '--content', str(content), '--encounters', str(encounters),
                              '--initialize-ui', 'true', '--portals', 'false',
                              '--lifestones', 'false', '--test-map-travel', 'true', '--seconds', '180'],
                             env=env, stdout=log, stderr=log, creationflags=0x08000000)
        time.sleep(1)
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
            p.send('create', name='Arwic Apprentice', race=1, sex=4096, start_area=0, physical=[[1, 1], [2, 1]])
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

    def quest(p, mark, phase, did=QUEST):
        event = until(p, mark, 'quests', lambda e: any(q['id'] == did and q['phase'] == phase for q in e['items']))
        row = next(q for q in event['items'] if q['id'] == did)
        assert row['level'] == (5 if did == QUEST else -999) and not row['expires'] and row['remaining'] == -1, row
        if not event['replace']:
            assert event['update'] == (0x20000000 | phase if phase > 1 else row['status']), event
        if not phase:
            assert 0 < row['retry'] <= 72000, row

    def owned(p, definition, mark=0):
        return until(p, mark, 'object', lambda e: e.get('entity') == local(definition) and e.get('container') == p.id)

    def craft(p, slots, success):
        time.sleep(1.1); mark = len(p.events)
        p.send('craft_execute', recipe=RECIPE, spinner=0, helper=p.id, ingredients=slots)
        assert (until(p, mark, 'craft_complete')['error'] == 0) == success
        return mark

    def peace(p):
        mark = len(p.events); p.send('combat', enabled=False)
        until(p, mark, 'combat', lambda e: not e['enabled'])

    def leave(p):
        mark = len(p.events); p.send('logout', id=p.id); until(p, mark, 'selection'); p.close()

    with (run / 'server.log').open('w') as log:
        try:
            server = start(log); p = connect(True); character = p.id
            assert RECIPE not in until(p, 0, 'craft_registry')['recipes']
            if args.scaled:
                leave(p); stop()
                subprocess.run([str(SERVER),'player-state','--data',str(run/'world'),'--account','local',
                                '--character-id',str(character),'--event','x,151522'],
                               check=True, env=env, stdout=subprocess.DEVNULL, creationflags=0x08000000)
                server = start(log); p = connect()
                until(p, 0, 'quality', lambda e:e['key']==0x12e and int(e['value'])==22)
            # The client cannot unlock a recipe by forging an execute request.
            starter = owned(p, 0x470007EE)
            craft(p, [{'ordinal': 1, 'item': starter['id']}], False)
            at(p, npc, 8); mark = use(p, str(int(npc[0], 16)))
            until(p, mark, 'chat', lambda e: 'four metres' in str(e))
            at(p, npc); mark = len(p.events); p.send('combat', enabled=True)
            until(p, mark, 'combat', lambda e: e['enabled'])
            mark = use(p, str(int(npc[0], 16))); until(p, mark, 'chat', lambda e: 'out of combat' in str(e))
            peace(p); mark = use(p, str(int(npc[0], 16))); quest(p, mark, 1)
            until(p, mark, 'chat', lambda e: e.get('text',{}).get('key') == 0x2ae6122c and 'Outcasts' in str(e))
            # Combat, owned corpse creation and native loot claims, not a grant shortcut.
            at(p, mob); mid = str(int(mob[0], 16)); mark = len(p.events)
            p.send('attack', id=mid)
            until(p, mark, 'quality', lambda e: e.get('id') == mid and e['key'] == 0x102 and e['value'] == 0, timeout=65 if args.scaled else 15)
            peace(p); mark = len(p.events); p.send('open_container', id=mid)
            corpse = until(p, mark, 'container_state', lambda e: e['id'] == mid and e['open'])
            hammer = until(p, mark, 'object', lambda e: e.get('entity') == local(HAMMER))
            mark = len(p.events); p.send('take_item', container=mid, id=hammer['id'], **{'from': corpse['items'].index(hammer['id'])})
            owned(p, HAMMER, mark); quest(p, mark, 2)
            leave(p); stop(); server = start(log); p = connect(); quest(p, 0, 2)
            assert RECIPE not in until(p, 0, 'craft_registry')['recipes']
            at(p, npc); mark = use(p, str(int(npc[0], 16))); quest(p, mark, 3)
            iron = owned(p, IRON, mark); assert iron['quantity'] == 20
            until(p, mark, 'inventory_acquired', lambda e:e['id']==iron['id'] and
                  e['owner']==p.id and e['from']==str(int(npc[0],16)) and e['status']==0)
            registry = until(p, mark, 'craft_registry', lambda e: RECIPE in e['recipes'])
            ingredient = registry['catalog'][0]['ingredients'][0]
            assert not registry['replace'] and ingredient['choices'] == [local(IRON)] and ingredient['quantities'] == [20], registry
            time.sleep(1.1); mark = len(p.events)
            p.send('craft_validate', recipe=RECIPE, ordinal=1, item=iron['id'], spinner=0)
            assert until(p, mark, 'craft_ingredient')['error'] == 0
            mark = craft(p, [{'ordinal': 1, 'item': iron['id']}], True)
            sword = owned(p, SWORD, mark); quest(p, mark, 4)
            slot = until(p, mark, 'inventory_acquired', lambda e: e['id']==sword['id'])['slot']
            mark = len(p.events); p.send('examine', id=sword['id'])
            assert 'Weapon damage: 10' in panel_text(until(p, mark, 'examination'))
            # Replay of the consumed Iron identity must fail without granting a second sword.
            craft(p, [{'ordinal': 1, 'item': iron['id']}], False)
            leave(p); stop(); server = start(log); p = connect(); quest(p, 0, 4)
            assert RECIPE in until(p, 0, 'craft_registry')['recipes']
            at(p, npc)
            before = int(until(p, 0, 'quality', lambda e: e['key'] == XP and e['table'] == 12)['value'])
            assert owned(p, SWORD)['id'] == sword['id']
            def give(source):
                mark = len(p.events)
                p.send('give_item', id=sword['id'], target=str(int(npc[0],16)), quantity=1,
                       recipient_type=0x2004f, **{'from': source})
                return mark
            until(p, give(slot+1), 'chat', lambda e: 'requested Arwic' in str(e))
            mark = give(slot)
            quest(p, mark, 0)
            quest(p, mark, 1, REFERRAL)
            until(p, mark, 'craft_remove_recipe', lambda e: e['recipe'] == RECIPE)
            receipt = until(p, mark, 'chat', lambda e: e['text'].get('key') == 0xdaa117f4)
            assert 'Arwic Mines and Crafting Quest' in receipt['text']['resolved'] and f' {award} ' in receipt['text']['resolved'], receipt
            for key in (0xa3033c8e,0xa3030c8e,0xa3031c8e):
                line = until(p, mark, 'chat', lambda e:e['text'].get('key') == key)
                assert line['speaker'].get('resolved') and line['text'].get('resolved'), line
            guide = owned(p, GUIDE, mark); glyph = owned(p, GLYPH, mark)
            assert int(guide['id']) + 1 == int(glyph['id'])
            for item in (guide, glyph):
                until(p, mark, 'inventory_acquired', lambda e:e['id']==item['id'] and
                      e['owner']==p.id and e['from']==str(int(npc[0],16)) and e['status']==0)
            mark = use(p, guide['id']); until(p, mark, 'chat', lambda e: 'Page 1/15' in str(e))
            mark = use(p, guide['id']); until(p, mark, 'chat', lambda e: 'Page 2/15' in str(e))
            mark = use(p, str(int(npc[0], 16))); until(p, mark, 'chat', lambda e: 'Miller of Kehan' in str(e))
            assert not any(e.get('event') == 'object' and e.get('entity') in (local(GLYPH), local(GUIDE)) for e in p.events[mark:])
            leave(p); stop(); server = start(log); p = connect(); quest(p, 0, 0)
            assert RECIPE not in until(p, 0, 'craft_registry')['recipes']
            assert owned(p, GLYPH)['id'] == glyph['id']
            assert owned(p, GUIDE)['id'] == guide['id']
            assert not any(e.get('event') == 'object' and e.get('container') == p.id and e.get('entity') == local(SWORD) for e in p.events)
            quest(p, 0, 1, REFERRAL)
            before_xp = int(until(p, 0, 'quality', lambda e: e['key'] == XP and e['table'] == 12)['value'])
            assert before_xp == before + award, (before_xp, before, award)
            before_points = int(until(p, 0, 'quality', lambda e: e['key'] == POINTS)['value'])
            assert before_points == 200, before_points
            at(p, miller)
            mark = use(p, str(int(miller[0], 16)))
            quest(p, mark, 0, REFERRAL)
            receipt = until(p, mark, 'chat', lambda e:e['text'].get('key')==0xdaa117f4)
            assert 'Find the Miller of Kehan' in receipt['text']['resolved'] and ' 30 ' in receipt['text']['resolved'], receipt
            until(p, mark, 'quality', lambda e: e['key'] == XP and int(e['value']) == before_xp + 30)
            mark = use(p, str(int(miller[0], 16)))
            until(p, mark, 'chat', lambda e: 'Map' in str(e) and 'south of Kehan' in str(e))
            leave(p); stop(); server = start(log); p = connect()
            quest(p, 0, 0, REFERRAL)
            assert int(until(p, 0, 'quality', lambda e: e['key'] == XP and e['table'] == 12)['value']) == before_xp + 30
            assert int(until(p, 0, 'quality', lambda e: e['key'] == POINTS)['value']) == before_points
            leave(p)
            report = {'result': 'PASS', 'lesson_xp': award, 'native_outcast': args.scaled, 'production_mine_spawners': len(pack), 'completed_miller_referral': True, 'checks': [
                'single Overseer, four Outcasts, two beetles in validated rooms',
                'unlearned craft, remote NPC and combat NPC use rejected',
                'actual combat and owned corpse hammer claim',
                'native quest journal and recipe unlock survive restarts',
                '20 Iron, no forge, guaranteed sword with damage inspection',
                'consumed ingredient replay rejected',
                'sword turn-in, glyph and readable 15-page guide, no duplicate rewards',
                'Miller referral accepted, resumed after restart and completed at Kehan for 30 XP; repeat talk and restart preserve balances']}
            (run / 'result.json').write_text(json.dumps(report, indent=2)); print(json.dumps(report)); print('Evidence:', run)
        finally:
            for i, p in enumerate(peers):
                (run / f'peer-{i}.json').write_text(json.dumps(p.events)); p.close()
            stop()


if __name__ == '__main__':
    main()
