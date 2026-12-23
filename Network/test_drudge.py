"""Local Drudge creation, native story, outdoor Explorer and restart acceptance.

Run with the same server and client data options as test_sundering.py. For a
stock server with cached Icefire client data, use the alternate start matrix.
No account on a public server, inventory edits or XP grants are needed.
"""
import argparse
import json
import math
import os
from pathlib import Path
import struct
import sys
import time
import uuid

from test_expansion_characters import tower_fixture, tower_server, trained
from test_gameplay import until
from test_network import DAT_DIRECTORY, ROOT, Peer

sys.path.insert(0, str(ROOT/'Tools/AC2'))
from ui_probe import Archive, matrix

SCENE = 0x40000068
KIT = {0x47003e33, 0x47003e34, 0x47003e35}


def reference(client):
    dat = Archive(Path(client)/'portal.dat')
    try:
        nodes = matrix(dat)
        areas = dict(nodes[nodes[0]['slots'][6]]['pairs'])
        group = nodes[areas[0x40000009]]['slots']
        assert nodes[group[2]]['text'] == 'Drudge'
        starts = [struct.unpack('<I7f', bytes.fromhex(nodes[n]['position']))
                  for n in nodes[group[1]]['list']]
        assert len(starts) == 3
        master = dat.read(0x70001a87)
        offset = master.index(struct.pack('<III', 0xffff00a3, SCENE, 0xf016863c))+4
        header = struct.unpack_from('<9I', master, offset)
        assert header[4:] == (0x40000008, 3, 0, 0, 25)
        frames = [struct.unpack_from('<IId8I', master, offset+36+i*48) for i in range(25)]
        return starts, frames
    finally:
        dat.file.close()


def check_story(peer, frames):
    story, = until(peer, 0, 'story_scenes')['scenes']
    assert story['id'] == SCENE and story['act'] == 0x40000008 and story['playable']
    assert story['name']['resolved'] == "Champion's Blessing", story['name']
    assert len(story['frames']) == 25
    assert abs(sum(f['duration'] for f in story['frames']) - 104.5) < .001
    for shown, row in zip(story['frames'], frames):
        assert (shown['number'], shown['duration'], shown['video'], shown['audio'],
                shown['voice'], shown['text']['key'], shown['text']['table'], shown['tracks']) == (
                    row[1], row[2], row[3], row[4], row[5], row[6], row[7], row[10]), shown
        assert bool(shown['text'].get('resolved')) == (row[6] != 0xed6888ed), shown
    until(peer, 0, 'chat', lambda e: e['text'].get('key') == 0x65fdd6b3 and
          'Drudge' in e['text'].get('resolved',''))


def run(later, client):
    version = '7230' if later else '7148'
    starts, frames = reference(client)
    env = dict(os.environ, PYREALIUM_UNREAL_LEGIONS_DATA='0' if later else '1')
    env.pop('AC2E_DRUDGE_START_DATA', None)
    if not DAT_DIRECTORY.samefile(client):
        env['AC2E_DRUDGE_START_DATA'] = str(Path(client).resolve())
    root = ROOT/'Saved/AC2NetworkTests'/('drudge-'+uuid.uuid4().hex)
    root.mkdir(parents=True)
    print(version, root, flush=True)
    _, fixture = tower_fixture(root)
    rows = (root/'prepared.tsv').read_text(encoding='utf8').splitlines()
    explorers = {0x470015a0: 0x40000018, 0x4700159f: 0x40000016, 0x470015a1: 0x40000017}
    actors = {}
    with fixture.open('a', encoding='utf8') as out:
        for line in rows[1:]:
            if not line or line.startswith('#'):
                continue
            fields = line.split('\t')
            entity = int(fields[1], 16)
            if entity in explorers:
                actors[entity] = fields
                print(line, file=out)
    assert actors.keys() == explorers.keys()
    if later:
        actors[0x470015a0][3:7] = ['66af0017','44.747883','131.13524','151.00443']
    saved = {}
    # Interrupt the first presentation before PlayScenesDone. After restart
    # the same player gets the film again, at the same point with the same kit.
    for phase in ('interrupted', 'intro', 'reload'):
        with tower_server(root, fixture, env) as port:
            for index, entity in enumerate(explorers):
                if phase == 'interrupted' and index:
                    break
                peer = Peer()
                try:
                    peer.send('connect', host='127.0.0.1', port=port, version=version,
                              account='local', dat_directory=client)
                    peer.wait('characters')
                    if index not in saved:
                        peer.send('create', name=['Plank Tester','Nail Tester','Burrow Tester'][index],
                                  race=8, sex=8192 if index == 1 else 4096,
                                  start_area=0 if index == 0 else 0x40000009,
                                  physical=[[1,1],[2,1],[4,.5]])
                        owner = peer.wait('created')['character']['id']
                    else:
                        owner = saved[index][0]
                    peer.send('enter', id=owner)
                    peer.wait('player')
                    spawn = until(peer, 0, 'object', lambda e: e['id']==owner)['placement']
                    peer.send('ready')
                    peer.wait('status', lambda e:e['phase']=='world')
                    until(peer, 0, 'quality', lambda e:e.get('id') is None and e['key']==0x12e and e['value']==1)
                    until(peer, 0, 'quality', lambda e:e.get('id') is None and e['key']==0x12c and int(e['value'])==0)
                    assert trained(until(peer, 0, 'skills', lambda e:e['replace'] and e['items'])) == {0x840}
                    inv = until(peer, 0, 'inventory')
                    assert not inv['equipment'] and len(inv['items']) == 3
                    kit = {until(peer, 0, 'object', lambda e:e.get('id')==item)['entity']:item for item in inv['items']}
                    assert kit.keys() == KIT
                    if index in saved:
                        assert kit == saved[index][1]
                    quests = until(peer, 0, 'quests')['items']
                    if phase != 'reload':
                        assert not quests, quests
                        cell, x, y, z, w, _, _, rz = starts[index]
                        assert spawn['cell']==cell and math.dist(spawn['position'][:2],[x,y])<.002, spawn
                        assert abs(spawn['position'][2]-z)<1.1
                        heading = math.degrees(-2*math.atan2(rz,w)) % 360
                        assert abs(spawn['heading']-heading)<.72, spawn
                        check_story(peer, frames)
                        if index in saved:
                            assert spawn == saved[index][2]
                        saved[index] = owner, kit, spawn
                        if phase=='intro':
                            peer.send('story_scene_complete', id=SCENE)
                            # Test the ordinary outdoor quest path without walking across
                            # an entire landmass. Use the prepared NPC's actual position.
                            npc = actors[entity]
                            iid = str(int(npc[0],16))
                            time.sleep(.4)
                            peer.send('move', cell=int(npc[3],16), position=list(map(float,npc[4:7])),
                                      heading=0, motion=[0,0,0])
                            until(peer, 0, 'object', lambda e:e['id']==iid)
                            time.sleep(.6)
                            mark = len(peer.events)
                            peer.send('use', item=iid, target='0')
                            until(peer, mark, 'quests', lambda e:any(q['id']==explorers[entity] and
                                  q['phase']==1 for q in e['items']))
                    else:
                        assert spawn['cell']==int(actors[entity][3],16), spawn
                        assert [q['id'] for q in quests] == [explorers[entity]], quests
                        mark = len(peer.events)
                        peer.send('chat', channel='say', text='@quest shelter')
                        until(peer, mark, 'chat', lambda e: e['text'].get('key') == 0x65fdd6b3
                              and 'Drudge' in e['text'].get('resolved', ''))
                    mark = len(peer.events)
                    peer.send('logout', id=owner)
                    until(peer, mark, 'selection')
                    assert not any(e['event'] in ('portal_space','error') for e in peer.events)
                    assert sum(e['event']=='story_scenes' for e in peer.events)==int(phase!='reload')
                    print(phase, owner, hex(spawn['cell']), 'gear', len(kit), flush=True)
                finally:
                    (root/f'{phase}-{index}.json').write_text(json.dumps(peer.events),encoding='utf8')
                    peer.close()
    log = (root/'server.log').read_text()
    assert 'application event rejected' not in log and 'script request rejected' not in log, log[-900:]
    print('PASS', version, 'three outdoor starts, scene retry, Explorer quests and restart')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--later', action='store_true')
    parser.add_argument('--client-data', default=str(DAT_DIRECTORY))
    args = parser.parse_args()
    run(args.later, args.client_data)
