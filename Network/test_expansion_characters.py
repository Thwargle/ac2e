"""Offline AC2E creation, equipment and training via the client's UDP bridge.

AC2_DAT_DIRECTORY is the server data directory. Pass --later for native 7230.
A disposable, stopped store receives XP and two additional equipment pieces.
Every trained skill goes through the normal client request and server checks.
"""
import argparse
import json
import math
from contextlib import contextmanager
import os
import random
import socket
import subprocess
import time
import uuid

from test_network import DAT_DIRECTORY, ROOT, SERVER, Peer
from test_gameplay import until
from prepare_content import prepare


# Name, race, sex, first held item, holding location, prerequisite order
PLAYERS = [
    ('Orb Tester', 16, 4096, 0x47003855, 0x30, [0x623, 0x620, 0x61b]),
    ('Blindside Tester', 16, 8192, 0x47003858, 1, [0x789, 0x781]),
    ('Sneaky Tester', 8, 8192, 0x47003e34, 1, [0x838, 0x83a, 0x82e, 0x831, 0x824, 0x837, 0x839]),
    ('Precision Tester', 2, 4096, 0x47000807, 4, [0x1c2, 0x1be, 0x1bc, 0x4b8]),
    ('Phantom Tester', 2, 8192, 0x47000809, 1, [0x13f, 0x146]),
]
STARTERS = {16: {0x77a, 0x621, 0x5e9}, 8: {0x840}, 2: {0x166, 0x1a0, 0x111}}


OFFHANDS = {
    'Blindside Tester': (0x4700389e, 0x1f0004f7, 0x80, 2),
    'Phantom Tester': (0x47000809, 0x1f000057, 0xc0, 0x40000006),
}


def trained(event):
    return {s['id'] for s in event['items'] if s['trained']}


def port_pair():
    for _ in range(100):
        with socket.socket(type=socket.SOCK_DGRAM) as a, socket.socket(type=socket.SOCK_DGRAM) as b:
            port = random.randrange(20000, 45000, 2)
            try:
                a.bind(('127.0.0.1', port))
                b.bind(('127.0.0.1', port+1))
                return port
            except OSError:
                pass
    raise RuntimeError('No local UDP port pair')


def empyrean_route(peer, identity, phase, area, name, sex):
    # UDP checks interaction and persistence. UE's StarterClearance sweeps
    # the paths between the same landmarks against both client DATs.
    actors = {a['role']: a for a in area['actors']}
    spawn = until(peer, 0, 'object', lambda e: e['id'] == identity)['placement']
    # One new character leaves at level one. The other restarts between
    # confirmation and use, then leaves on the next login.
    exit_immediately = sex == 8192
    if phase == 'reload' or (exit_immediately and phase == 'train'):
        assert spawn['cell'] == area['overworld']['cell'], spawn
        assert math.dist(spawn['position'], area['overworld']['position']) < .02, spawn
        return
    if phase == 'create':
        until(peer, 0, 'chat', lambda e: 'Quick Exit' in str(e))

    def use(actor):
        iid = str(int(actor['id'], 16))
        peer.send('move', cell=actor['cell'], position=actor.get('approach', actor['position']),
                  heading=0, motion=[0, 0, 0])
        until(peer, 0, 'object', lambda e: e['id'] == iid and e['entity'] == actor['entity'])
        time.sleep(1.15)  # Respect the normal NPC interaction cooldown.
        mark = len(peer.events)
        peer.send('use', item=iid, target='0')
        return mark

    def read(actor, table, key):
        mark = use(actor)
        event = until(peer, mark, 'chat', lambda e: e['text'].get('table') == table
                      and e['text'].get('key') == key)
        assert event['text'].get('resolved'), event
        return event['text']

    if phase == 'create':
        assert spawn['cell'] == area['start']['cell'], spawn
        assert math.dist(spawn['position'], area['start']['position']) < .02, spawn
        greeting = read(actors['servitor'], 0x250084cf, 0x29d5cc4e)
        assert [v['key'] for v in greeting['variables']] == [0x15b20d98], greeting
        title = 'Master' if sex == 4096 else 'Mistress'
        assert f'{title} {name}' in greeting['resolved'], greeting
        for a in area['actors']:
            if a['role'] == 'training-stone' and a['entity'] <= 0x47001574:
                read(a, 0x2500163e + a['entity'] - 0x47001573, 0x6c459364)
        read(actors['warning-skull'], 0x2500164f, 0x63691d8f)
        read(actors['exit-warning'], 0x2500169e, 0x6c459364)
        mark = use(actors['shortcut-portal'])
        until(peer, mark, 'chat', lambda e: 'Warning Skull' in str(e))
        read(actors['warning-skull'], 0x2500164f, 0x2824fd4c)
    else:
        assert spawn['cell'] == actors['warning-skull']['cell'], spawn
    if phase == 'train' or exit_immediately:
        mark = use(actors['shortcut-portal'])
        until(peer, mark, 'portal_space', lambda e: e['active'])
        arrival = until(peer, mark, 'position', lambda e: e['id'] == identity
                        and e['cell'] == area['overworld']['cell'])
        assert math.dist(arrival['position'], area['overworld']['position']) < .02, arrival
        until(peer, mark, 'portal_space', lambda e: not e['active'])
        peer.send('ready')
        until(peer, mark, 'stop_fx', lambda e: e['id'] == identity and e['fx'] == 0x41000010)
        until(peer, mark, 'quests', lambda e: any(q['id'] == 0x800001c6 and q['status'] == 0x20000000
              and 'skipped' in str(q['journal']) for q in e['items']))
        assert not any(e['event'] == 'story_scenes' or (e['event']=='quests' and
                       any(q['id']==0x40000085 for q in e['items'])) for e in peer.events)
    assert not any(e['event'] == 'error' for e in peer.events)
    assert not any(q['id'] == 0x4000ff05 for e in peer.events if e['event'] == 'quests'
                   for q in e['items']), 'Quick Exit granted Human Shelter progression'


def tower_fixture(root):
    content = ROOT/'AC2E/emulator/content'
    empyrean = json.loads((content/'starter-areas-v1.json').read_text())['empyrean']
    # Include audited captures alongside the starter pack as the launcher
    # does. A second copy of the warning could otherwise look usable but
    # have no scripted interaction. Keep the UDP store limited to the tower and vault.
    world = root/'prepared.tsv'
    prepare(DAT_DIRECTORY, world)
    lines = world.read_text(encoding='utf8').splitlines()
    actors = empyrean['actors'] + empyrean['upper']['actors'] + empyrean['vault']['actors']
    cells = {a['cell'] for a in actors}
    entities = {a['entity'] for a in actors}
    entrance = [line for line in lines[1:] if line and not line.startswith('#')
                and int(line.split('\t')[3], 16) in cells and int(line.split('\t')[1], 16) in entities]
    assert sorted(line.split('\t')[0] for line in entrance) == sorted(a['id'] for a in actors), entrance
    fixture = root/'entrance.tsv'
    fixture.write_text('\n'.join([lines[0], *entrance]) + '\n', encoding='utf8')
    return empyrean, fixture


@contextmanager
def tower_server(root, fixture, env):
    data = root/'world'
    stop = data/'stop.request'
    stop.unlink(missing_ok=True)
    port = port_pair()
    with (root/'server.log').open('a') as log:
        proc = subprocess.Popen([str(SERVER), 'serve', '--bind', f'127.0.0.1:{port}',
            '--account', 'local', '--data', str(data), '--game-data', str(DAT_DIRECTORY),
            '--content', str(fixture), '--encounters', str(ROOT/'AC2E/emulator/content/development-encounters.tsv'),
            '--lifestones', 'false', '--portals', 'true', '--initialize-ui', 'true', '--seconds', '200'],
            env=env, stdout=log, stderr=log, creationflags=0x08000000)
        try:
            time.sleep(1)
            assert proc.poll() is None, (root/'server.log').read_text()[-1200:]
            yield port
        finally:
            if proc.poll() is None:
                # The server immediately unlinks stop.request. Publish only after
                # the writer closes so Windows never sees a shared-file conflict.
                pending = data/'stop.pending'
                pending.write_text('stop\n')
                pending.replace(stop)
                proc.wait(timeout=20)
            assert proc.returncode == 0, (root/'server.log').read_text()[-1200:]

def run(later, client):
    version = '7230' if later else '7148'
    root = ROOT/'Saved/AC2NetworkTests'/('expansion-'+uuid.uuid4().hex)
    root.mkdir(parents=True)
    data = root/'world'
    env = dict(os.environ, PYREALIUM_UNREAL_LEGIONS_DATA='0' if later else '1')
    empyrean, fixture = tower_fixture(root)
    players = {}
    offhands = {}
    investment = {}
    print('Local AC2E', version, root, flush=True)

    for phase in ['create', 'train', 'reload']:
        with tower_server(root, fixture, env) as port:
            for name, race, sex, weapon, socket_id, chain in PLAYERS:
                peer = Peer()
                try:
                    peer.send('connect', host='127.0.0.1', port=port, version=version,
                              account='local', dat_directory=client)
                    peer.wait('characters')
                    if phase == 'create':
                        peer.send('create', name=name, race=race, sex=sex,
                                  start_area={8: 0x40000009, 16: 0x40000007, 2: 0x40000006}[race],
                                  physical=[[1, 1], [2, 1], [4, .5]])
                        identity = peer.wait('created')['character']['id']
                    else:
                        identity, held = players[name]
                    peer.send('enter', id=identity)
                    peer.wait('player')
                    peer.send('ready')
                    peer.wait('status', lambda e: e['phase'] == 'world')
                    if race==8 and phase=='create':
                        scene, = until(peer, 0, 'story_scenes')['scenes']
                        assert scene['id']==0x40000068
                        peer.send('story_scene_complete', id=scene['id'])
                    known = STARTERS[race].copy()
                    if phase == 'reload':
                        known.update(chain)
                    snapshot = until(peer, 0, 'skills', lambda e: e['replace'] and e['items'])
                    assert trained(snapshot) == known, (name, snapshot, known)
                    if phase == 'create':
                        held = until(peer, 0, 'object', lambda e:
                            e.get('container') == identity and e.get('entity') == weapon)['id']
                        players[name] = identity, held
                        mark = len(peer.events)
                        peer.send('use', item=held, target='0')
                        ack = until(peer, mark, 'inventory_result', lambda e: e['id'] == held)
                        assert ack['status'] == 0 and ack['equipped'] == 0x40, ack
                    attached = until(peer, 0, 'object', lambda e:
                        e.get('id') == held and e.get('parent') == identity)
                    assert attached['holding'] == socket_id, (name, attached)
                    if phase == 'train':
                        if name in OFFHANDS:
                            definition, _, _, _ = OFFHANDS[name]
                            item = until(peer, 0, 'object', lambda e:
                                e.get('container') == identity and e.get('entity') == definition
                                and e.get('id') != held)['id']
                            bag = until(peer, 0, 'inventory', lambda e: item in e['items'])['items']
                            mark = len(peer.events)
                            peer.send('equip', id=item, location=0x80, slot=bag.index(item))
                            ack = until(peer, mark, 'inventory_result', lambda e: e['id'] == item)
                            assert ack['status'] == 0 and ack['equipped'] == 0x80, ack
                            offhands[name] = item
                        for skill in chain:
                            mark = len(peer.events)
                            peer.send('skill_train', skill=skill)
                            known.add(skill)
                            update = until(peer, mark, 'skills', lambda e: skill in trained(e))
                            assert trained(update) == known, (name, update, known)
                        # Raise the end of each chain with the native skill
                        # command. The reply and the next login must agree.
                        time.sleep(.15)
                        mark = len(peer.events)
                        peer.send('skill_raise', skill=chain[-1])
                        def invested(e):
                            return next((int(s['xp']) for s in e['items'] if s['id'] == chain[-1]), 0)
                        raised = until(peer, mark, 'skills', invested)
                        investment[name] = invested(raised)
                    if phase == 'reload':
                        xp = next(int(s['xp']) for s in snapshot['items'] if s['id'] == chain[-1])
                        assert xp == investment[name] > 0, (name, xp)
                    if name in offhands:
                        off = until(peer, 0, 'object', lambda e:
                            e.get('id') == offhands[name] and e.get('parent') == identity)
                        assert off['holding'] == OFFHANDS[name][3], off
                    if race == 16:
                        empyrean_route(peer, identity, phase, empyrean, name, sex)
                    mark = len(peer.events)
                    peer.send('logout', id=identity)
                    until(peer, mark, 'selection')
                    if race==8 and phase!='create':
                        assert not any(e['event']=='story_scenes' for e in peer.events)
                finally:
                    peer.close()
        log = (root/'server.log').read_text()
        assert 'application event rejected' not in log, log[-1800:]
        print(version, phase, len(players), 'players', flush=True)
        if phase == 'create':
            for name, (identity, _) in players.items():
                if name in OFFHANDS:
                    did, visual, mask, _ = OFFHANDS[name]
                    subprocess.run([str(SERVER), 'inventory-grant', '--data', str(data), '--account', 'local',
                                    '--character-id', str(identity), '--game-data', str(DAT_DIRECTORY),
                                    '--id', f'{did:x}', '--visual-did', f'{visual:x}', '--equipment-mask', f'{mask:x}'],
                                   check=True, env=env, stdout=subprocess.DEVNULL, creationflags=0x08000000)
                subprocess.run([str(SERVER), 'player-state', '--data', str(data), '--account', 'local',
                                '--character-id', str(identity), '--event', 'x,5000000000'],
                               check=True, env=env, stdout=subprocess.DEVNULL, creationflags=0x08000000)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--later', action='store_true')
    parser.add_argument('--client-data', default=str(DAT_DIRECTORY))
    args = parser.parse_args()
    run(args.later, args.client_data)
