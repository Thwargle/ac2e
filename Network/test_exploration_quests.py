"""Real UDP acceptance of the reconstructed ringway NPC/obelisk conversations.

Uses the prepared production placements and installed DATs, with a disposable
character store. Move to each departure, then use the actual Ringway and acknowledge arrival.
Run --later for stock 7230 and --client-data PATH for a patched client.
"""
import argparse
import json
import math
import os
import subprocess
import time
import uuid
from test_network import ROOT, SERVER, DAT_DIRECTORY, Peer
from test_gameplay import status_grant, until
from test_expansion_characters import port_pair, tower_fixture


def main():
    run = ROOT / 'Saved/AC2NetworkTests' / ('exploration-' + uuid.uuid4().hex)
    run.mkdir(parents=True)
    pack = json.loads((ROOT / 'AC2E/emulator/content/exploration-content-v1.json').read_text(encoding='utf-8'))
    parser = argparse.ArgumentParser()
    parser.add_argument('--later', action='store_true')
    parser.add_argument('--client-data', default=str(DAT_DIRECTORY))
    parser.add_argument('--scaled', action='store_true', help='Seed the stopped fixture to captured levels 18 and 22 before the last two searches')
    args = parser.parse_args()
    port = port_pair()
    print(run, flush=True)
    _, fixture = tower_fixture(run)
    version = '7230' if args.later else '7148'
    from pathlib import Path
    patched = not DAT_DIRECTORY.samefile(Path(args.client_data))
    first_boon = 0x6f001df7 if args.later else 0x6f000259
    entities = {pack['referral']['npc']}
    for q in pack['quests']:
        entities.update([q['npc'], *q['objectives']])
    prepared = (run / 'prepared.tsv').read_text(encoding='utf-8').splitlines()
    rows = [line.split('\t') for line in prepared
            if line.startswith('8140') and int(line.split('\t')[1], 16) in entities]
    assert {int(row[1], 16) for row in rows} == entities, 'A required quest actor is missing'
    for q in pack['quests']:
        for entity in q['objectives']:
            assert sum(int(row[1], 16) == entity for row in rows) == 1, 'Duplicate obelisk placement'
    # The actual ringways run north/east/south, NW/NE/SE and NW/SW/Millstone.
    # Esper starts at the Northeast Outpost on the stock server.
    legs = {0x40000016: [0x15,0x16,0x17,0x18], 0x40000017: [0x1d,0x1e,0x1f,0x20],
            0x40000018: [0x1a,0x1b,0x1c,0x19]}
    portals = {int(r[0],16) & 0xffff:r for r in (line.split('\t') for line in prepared)
               if r[0].startswith('81400000000100') and 0x15 <= int(r[0],16) & 0xffff <= 0x20}
    assert len(portals) == 12
    destinations = {r[0]:int(r[6],16) for r in (line.split('\t') for line in
        (ROOT/'AC2E/emulator/content/portal-routes.tsv').read_text().splitlines()) if len(r)==12}
    content = run / 'world.tsv'
    # Default encounter admission requires a matching placed creature. Retain
    # one native Idol Spawn in its distant tutorial interior, outside this route.
    encounter = next(line for line in prepared if line.startswith('8140') and line.split('\t')[1] == '470007d1')
    content.write_text(fixture.read_text(encoding='utf8') + '\n'.join('\t'.join(row) for row in [*rows, *portals.values()]) + '\n' + encounter + '\n', encoding='utf-8')
    by_entity = {int(row[1], 16): row.copy() for row in rows}
    # Keep the input manifest unchanged. The later server relocates these
    # four instances together, even with a previously prepared world.
    expected = {}
    if args.later:
        legs[0x40000018] = [0x19,0x1a,0x1b,0x1c]
        expected = {
            0x470015a0: ('66af0017',44.747883,131.13524,151.00443),
            0x4700086b: ('6cb90032',136.80324,23.2425,148.8515),
            0x47000865: ('5eb4002a',103.426804,30.66204,87.24299),
            0x47000866: ('5fa50036',129.98445,104.59134,90.560135),
        }
        for did, position in expected.items():
            by_entity[did][3:7] = list(map(str, position))
    env = dict(os.environ, PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1')
    peers, report = [], {}
    server = None
    character = None

    def stop():
        if server and server.poll() is None:
            pending = run / 'world/stop.pending'
            pending.write_text('stop\n')
            pending.replace(run / 'world/stop.request')
            server.wait(timeout=15)

    def start(log):
        p = subprocess.Popen([str(SERVER), 'serve', '--bind', f'127.0.0.1:{port}', '--account', 'local',
                              '--data', str(run / 'world'), '--game-data', str(DAT_DIRECTORY),
                              '--content', str(content), '--initialize-ui', 'true', '--portals', 'true', '--lifestones', 'false',
                              '--encounters', str(ROOT/'AC2E/emulator/content/development-encounters.tsv'),
                              '--seconds', '180'], env=env, stdout=log, stderr=log, creationflags=0x08000000)
        time.sleep(1)
        assert p.poll() is None, (run / 'server.log').read_text()
        return p

    def connect(create=False):
        p = Peer(); peers.append(p)
        p.send('connect', host='127.0.0.1', port=port, version=version, dat_directory=args.client_data, account='local'); p.wait('characters')
        if create:
            p.send('create', name='Ringway Walker', race=1, sex=4096, start_area=0, physical=[[1, 1], [2, 1]])
            p.id = p.wait('created')['character']['id']
        else:
            p.id = character
        p.send('enter', id=p.id); p.wait('player'); p.send('ready')
        p.wait('status', lambda e: e['phase'] == 'world'); until(p, 0, 'inventory')
        return p

    def at(p, entity, distance=.5):
        row = portals[entity] if entity in portals else by_entity[entity]
        pos = list(map(float, row[4:7])); pos[0] += distance
        cell = int(row[3], 16)
        # Outdoor coordinates are block-local. Arwic's south portal
        # can be used across a subcell boundary.
        dx, dy = math.floor(pos[0] / 160), math.floor(pos[1] / 160)
        pos[0] -= dx * 160; pos[1] -= dy * 160
        cell = (((cell >> 24) + dx) << 24) | ((((cell >> 16) & 255) + dy) << 16) | (int(pos[0] / 20) * 8 + int(pos[1] / 20) + 1)
        p.send('move', cell=cell, position=pos, heading=0, motion=[0, 0, 0])
        obj = until(p, 0, 'object', lambda e: e['id'] == str(int(row[0], 16)))
        if patched:
            local = {0x4700159f:0x470031e6,0x470015a0:0x470031e8,0x470015a1:0x470031ea,
                     0x470015ad:0x47002f39,0x47001454:0x4700114d}
            for q in pack['quests']:
                base = {0x40000016:0x470031ec,0x40000018:0x470031ef,0x40000017:0x470031f2}[q['id']]
                local.update({item:base+i for i,item in enumerate(q['objectives'])})
            assert obj['entity'] == local[int(row[1],16)], obj
        else:
            assert obj['entity'] == int(row[1],16)
        time.sleep(.2)

    def use(p, entity):
        time.sleep(1.1)  # Native dialogue admission has a one-second throttle.
        mark = len(p.events)
        p.send('use', item=str(int((portals[entity] if entity in portals else by_entity[entity])[0], 16)), target='0')
        return mark

    last_portal = 0

    def travel(p, leg):
        nonlocal last_portal
        at(p, leg, 2.5 if leg == 0x16 else .5)
        time.sleep(max(0, last_portal + 5.1 - time.monotonic()))
        mark = use(p, leg)
        until(p, mark, 'portal_space', lambda e: e['active'])
        until(p, mark, 'position', lambda e: e['id']==p.id and e['cell']==destinations[portals[leg][0]])
        p.send('ready')
        until(p, mark, 'stop_fx', lambda e:e['id']==p.id and e['fx']==0x41000010)
        last_portal = time.monotonic()

    def tell(p, mark, entity, key):
        iid = str(int(by_entity[entity][0],16))
        if entity in expected and key in (0x2ae6122c,0x9aa212db):
            goal = {0x470015a0:'Northeast Outpost',0x4700086b:'Northwest Outpost',
                    0x47000865:'Southwest Outpost',0x47000866:'Millstone Town'}[entity]
            return until(p, mark, 'chat', lambda e:e.get('speaker_id')==iid and goal in str(e['text']))
        reply = until(p, mark, 'chat', lambda e:e.get('speaker_id')==iid and e['text'].get('key')==key)
        assert reply['speaker'].get('resolved') and reply['text'].get('resolved'), reply
        assert reply['speaker']['table']==reply['text']['table']
        return reply

    def quest(p, mark, q, phase, completed=False):
        status = 0x30000000 if completed else 0x10000000
        event = until(p, mark, 'quests', lambda e: any(i['id'] == q and i['status'] == status and i['phase'] == phase for i in e['items']))
        record = next(i for i in event['items'] if i['id'] == q)
        if not event['replace']:
            assert event['update']==(0x20000000 | phase if phase>1 else status), event
        assert record['level']==(-999 if q==0x400000c0 else 4), record
        return record

    def check_rewards(p, mark, xp, points):
        until(p, mark, 'quality', lambda e: e['key'] == 0x12c and e['table'] == 12 and int(e['value']) == xp)
        until(p, mark, 'quality', lambda e: e['key'] == 0x7ac20003 and int(e['value']) == points)

    def leave(p):
        mark = len(p.events); p.send('logout', id=p.id); until(p, mark, 'selection'); p.close()

    def blessing(p, mark, did, duration):
        effect = status_grant(p, mark, did, [11, 103, 31, 21][did-first_boon])
        expected = ["Aunmauri's Courage", "Aunmauri's Speed", "Aunmauri's Vengeance", "Obelisk Ward"]
        assert effect.get('name') == expected[did-first_boon] and effect.get('icon'), effect
        assert effect['duration'] == duration and effect['flags'] == 0x42, effect
        return effect

    with (run / 'server.log').open('w') as log:
        try:
            server = start(log); p = connect(True); character = p.id
            first = pack['quests'][0]
            at(p, first['objectives'][0]); mark = use(p, first['objectives'][0])
            until(p, mark, 'chat', lambda e: 'before using' in str(e))
            at(p, first['npc'], 8); mark = use(p, first['npc'])
            until(p, mark, 'chat', lambda e: 'four metres' in str(e))
            at(p, first['npc']); mark = len(p.events); p.send('combat', enabled=True)
            until(p, mark, 'combat', lambda e: e['enabled'])
            mark = use(p, first['npc']); until(p, mark, 'chat', lambda e: 'out of combat' in str(e))
            p.send('combat', enabled=False); until(p, mark, 'combat', lambda e: not e['enabled'])
            report['unaccepted_remote_and_combat_use_rejected'] = True
            total = 0
            for index, q in enumerate(pack['quests']):
                amount = (80,32,0)[index] if args.scaled else 80
                if args.scaled and index:
                    leave(p); stop()
                    base = [0,40405,151522][index]
                    subprocess.run([str(SERVER),'player-state','--data',str(run/'world'),'--account','local',
                                    '--character-id',str(character),'--event',f'x,{base-total}'],
                                   check=True, env=env, stdout=subprocess.DEVNULL, creationflags=0x08000000)
                    server = start(log); p = connect()
                    check_rewards(p, 0, base, index*100)
                    total = base
                at(p, q['npc']); mark = use(p, q['npc']); accepted = quest(p, mark, q['id'], 1)
                assert accepted['expires'] and 0 < accepted['remaining'] <= q['limit_seconds']
                assert accepted['retry'] == 0
                tell(p, mark, q['npc'], 0x2ae6122c)
                at(p, q['objectives'][2]); mark = use(p, q['objectives'][2])
                until(p, mark, 'chat', lambda e: e.get('format')=='tell')
                assert not any(e['event']=='quests' for e in p.events[mark:])
                for i, entity in enumerate(q['objectives']):
                    travel(p, legs[q['id']][i])
                    at(p, entity)
                    mark = use(p, entity); quest(p, mark, q['id'], i + 2)
                    tell(p, mark, entity, 0x9aa212db)
                    boon = blessing(p, mark, first_boon + [1,0,2][i], 7200)
                    if index == 0 and i == 0:
                        until(p, mark, 'motion', lambda e: e.get('parameter') == 'velocity' and abs(e['value'] - 1.08) < .001)
                        leave(p); stop(); server = start(log); p = connect()
                        assert abs(blessing(p, 0, first_boon+1, 7200)['cast'] - boon['cast']) < 2
                        restored = quest(p, 0, q['id'], 2)
                        assert restored['bestowal'] == accepted['bestowal']
                        assert restored['expires'] and 0 < restored['remaining'] < accepted['remaining']
                        report['partial_progress_survives_restart'] = True
                travel(p, legs[q['id']][3])
                at(p, q['npc']); mark = use(p, q['npc']); completed = quest(p, mark, q['id'], 0, True)
                assert not completed['expires'] and completed['remaining'] == 0
                assert 0 < completed['retry'] <= q['repeat_seconds']
                tell(p, mark, q['npc'], 0xa3033c8e)
                reward = until(p, mark, 'chat', lambda e:e['text'].get('key')==0xdaa117f4)
                assert q['title'] in reward['text'].get('resolved','') and f' {amount} ' in reward['text']['resolved'], reward
                print(q['title'], f'all four Ringways, hand-in, Ward and {amount} XP', flush=True)
                total += amount
                if amount:
                    check_rewards(p, mark, total, 100 * (index + 1))
                else:
                    until(p, mark, 'quality', lambda e: e['key']==0x7ac20003 and int(e['value'])==300)
                    assert not any(e['event']=='quality' and e['key']==0x12c and int(e['value']) != total for e in p.events[mark:])
                latest_ward = blessing(p, mark, first_boon+3, 10800)
                if index == 0:
                    tell(p, mark, q['npc'], 0xa3030c8e)
                    referral = quest(p, mark, pack['referral']['id'], 1)
                    assert '44.0 N, 6.4 W' in str(referral['journal']) and 0 < referral['remaining'] <= 172800
                else:
                    # The referral was already accepted on the first return.
                    # Keep its cached state without retransmitting it on every
                    # subsequent quest completion.
                    quest(p, 0, pack['referral']['id'], 1)
                    assert not any(i['id'] == pack['referral']['id']
                                   for e in p.events[mark:] if e.get('event') == 'quests'
                                   for i in e['items']), 'Unchanged referral was resent'
                report[q['title']] = 'three ordered visits with timed blessings, return, Obelisk Ward and referral'
            at(p, pack['referral']['npc']); mark = use(p, pack['referral']['npc'])
            quest(p, mark, pack['referral']['id'], 0, True)
            until(p, mark, 'quests', lambda e: any(i['id']==0x400000c1 and i['phase']==1 and i['level']==5 for i in e['items']))
            leave(p); stop(); server = start(log); p = connect()
            for q in pack['quests']:
                quest(p, 0, q['id'], 0, True)
            quest(p, 0, pack['referral']['id'], 0, True)
            assert abs(blessing(p, 0, first_boon+3, 10800)['cast'] - latest_ward['cast']) < 2, 'Restart reset the Obelisk Ward timer'
            for offset in range(3):
                blessing(p, 0, first_boon+offset, 7200)
            check_rewards(p, 0, total, 300)
            report['persisted_rewards'] = {'xp': total, 'quest_points': 300}
            report['all_four_completed_journals_survive_restart'] = True
            report['grounded_obelisks'] = 9
            report['ringway_trips'] = 12
            assert not any(e['event']=='error' for peer in peers for e in peer.events)
            leave(p)
            (run / 'result.json').write_text(json.dumps(report, indent=2))
            print('PASS', run, json.dumps(report))
        finally:
            for i, peer in enumerate(peers):
                (run / f'peer-{i}.json').write_text(json.dumps(peer.events)); peer.close()
            stop()


if __name__ == '__main__':
    main()
