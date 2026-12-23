"""Exercise AC2E's Empyrean quest over loopback from creation to the shard.

Use the prepared tower actors and normal combat, item and portal commands.
Movement jumps between anchors. AC2.Data.StarterClearance checks the walking
paths separately. No skill grants, quest edits or inventory fixtures.
"""
import argparse
import hashlib
from pathlib import Path
import struct
import sys
import json
import math
import os
import time
import uuid

from test_expansion_characters import tower_fixture, tower_server
from test_gameplay import until
from test_network import DAT_DIRECTORY, ROOT, Peer


def check_first_portal(path, area):
    """Check the two catalog anchors and event sequence against the original .elog."""
    from capture_packets import messages

    packets = list(messages(path.read_bytes()))
    by_hash = {hashlib.sha256(p).hexdigest(): i for i, p in enumerate(packets)}

    def anchor(destination):
        index = by_hash[destination['capture']['message_sha256']]
        packet = packets[index]
        assert struct.unpack_from('<I', packet)[0] == 0x10086
        cell, x, y, z = struct.unpack_from('<I3f', packet, 24)
        assert cell == destination['cell'] and packet[43] == destination['heading']
        assert math.dist([x, y, z], destination['position']) < 0.001
        return index

    departure = anchor(area['return'])
    arrival = anchor(area['upper']['start'])
    assert departure < arrival
    sequence = packets[departure+1:arrival]
    assert [struct.unpack_from('<II', p) for p in sequence[:4]] == [
        (0x10066, call) for call in (0x82050011, 0x8212001f, 0x82120021, 0x82120020)]
    assert struct.unpack_from('<II', sequence[0], 36) == (0xade9426f, 0x25000014)
    assert struct.unpack_from('<I', sequence[0], 56)[0] == 8
    owner = packets[departure][4:12]
    assert [struct.unpack_from('<IQ4xI', p) for p in sequence[4:7]] == [
        (0x100a0, int.from_bytes(owner, 'little'), 0x410004fa),
        (0x100a0, int.from_bytes(owner, 'little'), 0x41000010),
        (0x100a0, 0x805000014da56a30, 0x41000044)]
    assert any(p[:12] == struct.pack('<I', 0x100a1) + owner and
               struct.unpack_from('<I', p, 16)[0] == 0x41000010 for p in packets[arrival+1:])
    print('Verified recorded portal positions, heading, transit messages and effects', flush=True)


def check_arwic_capture(path, destination):
    """The shared landing and referral are from a Human exit, not an Empyrean trace."""
    from capture_packets import messages

    packets = list(messages(path.read_bytes()))
    i = next(i for i, p in enumerate(packets)
             if hashlib.sha256(p).hexdigest() == destination['capture']['message_sha256'])
    pos = packets[i]
    cell, x, y, z = struct.unpack_from('<I3f', pos, 24)
    assert cell == destination['cell'] and pos[43] == destination['heading']
    assert math.dist([x, y, z], destination['position']) < .001
    play = packets[i-16]
    assert struct.unpack_from('<II', play) == (0x10066, 0x82130021)
    assert struct.unpack_from('<III', play, 32) == (0xffff00a4, 1, 0x40000021)
    receipt = packets[i-3]
    assert struct.unpack_from('<II', receipt) == (0x10053, 0x82130013)
    assert play[12:20] == receipt[12:20] and play[24:] == receipt[24:]
    assert [struct.unpack_from('<I', p, 4)[0] for p in packets[i-15:i-11]] == [
        0x82050011, 0x8212001f, 0x82120021, 0x82120020]
    referral = packets[i+1]
    assert struct.unpack_from('<II', referral) == (0x10066, 0x82130024)
    assert struct.unpack_from('<I', referral, 44)[0] == 0x40000085
    assert struct.unpack_from('<II', referral, 76) == (0x10000000, 1)
    assert struct.unpack_from('<i16xId', referral, 96) == (-999, 1, 10800.0)
    print('Verified Human Arwic landing, native scene receipt and Explorer referral', flush=True)


def run(later, client, portal_capture=None):
    version = '7230' if later else '7148'
    root = ROOT/'Saved/AC2NetworkTests'/('sundering-'+uuid.uuid4().hex)
    root.mkdir(parents=True)
    env = dict(os.environ, PYREALIUM_UNREAL_LEGIONS_DATA='0' if later else '1')
    area, fixture = tower_fixture(root)
    if portal_capture:
        sys.path.insert(0, str(ROOT/'AC2E/emulator/tools'))
        check_first_portal(portal_capture, area)
        arwic = portal_capture.parent/'dungeons.and.vaults'/'start.areas'/area['overworld']['capture']['file']
        if arwic.is_file():
            check_arwic_capture(arwic, area['overworld'])
    actors = {a['role']: a for room in (area, area['upper'], area['vault']) for a in room['actors']}
    matching = DAT_DIRECTORY.samefile(client)
    # Keep the actual captured Explorer placement from this profile's preparation.
    rows = (root/'prepared.tsv').read_text(encoding='utf8').splitlines()
    explorer, = [line for line in rows if '\t4700159f\t' in line]
    with fixture.open('a', encoding='utf8') as f:
        print(explorer, file=f)
    fields = explorer.split('\t')
    actors['explorer'] = dict(id=fields[0], cell=int(fields[3],16), position=list(map(float,fields[4:7])))
    print(version, root, flush=True)

    def iid(role):
        return str(int(actors[role]['id'], 16))

    def at(role):
        actor = actors[role]
        pos = actor['position'][:]
        pos[0] += .8
        peer.send('move', cell=actor['cell'], position=pos, heading=0, motion=[0,0,0])
        until(peer, 0, 'object', lambda e: e.get('id') == iid(role))
        time.sleep(.4)

    def use(role, item=None):
        time.sleep(.8)
        mark = len(peer.events)
        peer.send('use', item=item or iid(role), target=iid(role) if item else '0')
        return mark

    def quest(mark, phase, expected):
        until(peer, mark, 'quests', lambda e: any(
            q['id'] == 0x800001c6 and q['phase'] == phase and expected in str(q['journal'])
            and q['status'] == (0x10000000 if phase else 0x30000000)
            for q in e['items']))
        print('phase', phase, expected, flush=True)

    def reward(mark, xp, amount=None):
        until(peer, mark, 'quality', lambda e: e.get('id') is None and e['key']==0x12c and int(e['value'])==xp)
        if amount is not None:
            notice = until(peer, mark, 'chat', lambda e: e['kind']==8 and e['text'].get('key')==0xdaa117f4)
            text = notice['text']['resolved']
            assert 'Return From The Sundered Lands' in text and str(amount) in text, notice

    def referral(mark, complete=False):
        result = until(peer, mark, 'quests', lambda e: any(
            q['id']==0x40000085 and q['status']==(0x30000000 if complete else 0x10000000)
            for q in e['items']))
        quest = next(q for q in result['items'] if q['id']==0x40000085)
        assert quest['phase']==int(not complete) and quest['expires']==(not complete), quest
        if not complete:
            assert 0 < quest['remaining'] <= 10800 and '45.7 N, 7.8 W' in str(quest['journal']), quest
        return quest['bestowal']

    def dialogue(mark, key):
        event = until(peer, mark, 'chat', lambda e: e['text'].get('key') == key)
        assert event['text'].get('resolved'), event

    def kill(role, definition):
        at(role)
        mark = len(peer.events)
        peer.send('attack', id=iid(role))
        until(peer, mark, 'quality', lambda e: e.get('id') == iid(role)
              and e.get('key') == 0x102 and e.get('value') == 0, timeout=45)
        peer.send('combat', enabled=False)
        until(peer, mark, 'combat', lambda e: not e['enabled'])
        mark = use(role)
        listed = until(peer, mark, 'container_state', lambda e: e['id'] == iid(role) and e['open'])
        loot = until(peer, mark, 'object', lambda e: e.get('container') == iid(role)
                     and e.get('entity') == definition)
        peer.send('take_item', id=loot['id'], container=iid(role), **{'from':listed['items'].index(loot['id'])})
        item = until(peer, mark, 'object', lambda e: e.get('container') == owner and e.get('entity') == definition)
        ack = until(peer, mark, 'inventory_acquired', lambda e: e['id'] == item['id'] and e['owner'] == owner)
        assert ack['source_item'] == loot['id'], ack
        return item['id'], ack['slot']

    def give(item, slot, role='devlin'):
        mark = len(peer.events)
        peer.send('give_item', id=item, target=iid(role), quantity=1, recipient_type=0x2004f, **{'from':slot})
        return mark

    def arrive(mark, destination, portal):
        entered = until(peer, mark, 'portal_space', lambda e: e['active'], timeout=20)
        if portal == 'shard':
            event = until(peer, mark, 'story_scenes')
            story, = event['scenes']
            assert story['id']==0x40000067 and story['act']==0x40000008 and story['playable']
            frames = story['frames']
            assert story['name']['resolved'] == 'The Sundered Lands'
            assert [f['number'] for f in frames] == list(range(1,34))
            assert sum(f['duration'] for f in frames) == 94.5
            assert [f['tracks'] for f in frames]==[21]+[17]*32
            art, voice, table = (0x4100a77a,0x2c00044c,0x250014be) if matching else (0x41004ad9,0x2c000191,0x250018a3)
            assert (frames[0]['video'],frames[0]['voice'])==(art,voice), frames[0]
            assert all(f['text']['table']==table and bool(f['text'].get('resolved'))==(f['text']['key']!=0xe5fa82b6) for f in frames), frames[1]
            assert peer.events.index(event, mark)<peer.events.index(entered, mark)
            for effect in (0x4100000f,0x8100028e):
                until(peer, mark, 'fx', lambda e: e['id']==owner and e['fx']==effect)
        if portal in ('security-portal', 'return-portal', 'shard'):
            notice = until(peer, mark, 'chat', lambda e: e['text'].get('key') == 0xade9426f and e['kind'] == 8)
            assert peer.events.index(notice, mark) < peer.events.index(entered, mark)
        for target, effect in [(iid(portal), 0x41000044), (owner, 0x410004fa), (owner, 0x41000010)]:
            until(peer, mark, 'fx', lambda e: e['id'] == target and e['fx'] == effect)
        arrival = until(peer, mark, 'position', lambda e: e['id'] == owner and e['cell'] == destination['cell'])
        assert math.dist(arrival['position'], destination['position']) < .02, arrival
        if 'heading' in destination:
            assert abs(arrival['heading'] - destination['heading']*360/255) < .01, arrival
        until(peer, mark, 'portal_space', lambda e: not e['active'])
        peer.send('ready')
        until(peer, mark, 'stop_fx', lambda e: e['id'] == owner and e['fx'] == 0x41000010)

    for stage in ('tower','glyph','vault','world','explored'):
        with tower_server(root, fixture, env) as port:
            peer = Peer()
            try:
                peer.send('connect', host='127.0.0.1', port=port, account='local', version=version, dat_directory=client)
                peer.wait('characters')
                if stage == 'tower':
                    peer.send('create', name='Tower Traveler', race=16, sex=4096, start_area=0x40000007,
                              physical=[[1,1],[2,1],[4,.5]])
                    owner = peer.wait('created')['character']['id']
                peer.send('enter', id=owner)
                peer.wait('player')
                spawn = until(peer, 0, 'object', lambda e: e['id'] == owner)['placement']
                until(peer, 0, 'inventory')
                until(peer, 0, 'quests')
                peer.send('ready')
                until(peer, 0, 'fx', lambda e: e['id'] == owner and e['fx'] == 0x41000010)
                if stage == 'tower':
                    assert spawn['cell'] == area['start']['cell']
                    at('bester')
                    dialogue(use('bester'), 0x2f739752)
                    for role, phase, text, key in [('servitor',1,'Bester',0x29d5cc4e),
                                                   ('bester',2,'Calatin',0x98a44633),
                                                   ('calatin',3,'Grub',0x98a44633)]:
                        at(role)
                        mark = use(role)
                        dialogue(mark, key)
                        quest(mark, phase, text)
                    heart, slot = kill('grub', 0x47003e43)
                    quest(0, 4, 'give the Olthoi')
                    at('security-portal')
                    arrive(use('security-portal'), area['upper']['start'], 'security-portal')
                    at('devlin')
                    until(peer, give(heart, slot+1), 'chat', lambda e:'selected backpack slot' in str(e))
                    mark = give(heart, slot)
                    dialogue(mark, 0x86a0560a)
                    quest(mark, 5, 'Worker')
                    reward(mark, 45, 40)
                    until(peer, mark, 'inventory_acquired', lambda e:e['id']==heart and e['owner']==iid('devlin'))
                    potions = [until(peer, mark, 'object', lambda e:e.get('container')==owner and
                                     e.get('entity')==did)['id'] for did in (0x47001583,0x47001584,0x47001585)]
                    assert len(set(potions)) == 3
                    potion = potions[0]
                    potion_slot = until(peer, mark, 'inventory_acquired', lambda e: e['id'] == potion)['slot']
                    refusal = give(potion, potion_slot)
                    dialogue(refusal, 0x1e699d43)
                    assert not any(e['event'] in ('inventory_remove', 'inventory_acquired')
                                   and e['id'] == potion for e in peer.events[refusal:])
                    eye, slot = kill('worker', 0x47003e41)
                    quest(0, 6, 'Return the Crystalline Eye')
                    at('devlin')
                    mark = give(eye, slot)
                    dialogue(mark, 0xd378968a)
                    dialogue(mark, 0xd37b968a)
                    quest(mark, 7, 'Sundering Glyph')
                    glyph = until(peer, mark, 'object', lambda e:e.get('container')==owner
                                  and e.get('entity')==0x47003e42)['id']
                elif stage == 'glyph':
                    quest(0, 7, 'Sundering Glyph')
                    until(peer, 0, 'object', lambda e:e.get('id')==glyph and e.get('container')==owner)
                    assert potion in until(peer, 0, 'inventory')['items']
                    at('devlin')
                    dialogue(give(potion, potion_slot), 0x468d3f04)
                    at('return-portal')
                    arrive(use('return-portal'), area['return'], 'return-portal')
                    time.sleep(5)  # server portal cooldown
                    at('security-portal')
                    arrive(use('security-portal'), area['upper']['start'], 'security-portal')
                    at('sundering-portal')
                    until(peer, use('sundering-portal'), 'chat', lambda e:'Sundering Glyph' in str(e))
                    until(peer, use('devlin',glyph), 'chat', lambda e:'Target the Vault' in str(e))
                    mark = use('sundering-portal',glyph)
                    arrive(mark, area['vault']['start'], 'sundering-portal')
                    quest(mark, 7, 'Exodus')
                    until(peer, mark, 'inventory_remove', lambda e:e['id']==glyph)
                elif stage == 'vault':
                    assert spawn['cell'] == area['vault']['start']['cell']
                    quest(0, 7, 'Exodus')
                    inventory = until(peer, 0, 'inventory')['items']
                    assert glyph not in inventory and potion in inventory
                    at('shard')
                    until(peer, use('shard'), 'chat', lambda e:'Servitor Exodus' in str(e))
                    at('exodus')
                    mark = use('exodus')
                    dialogue(mark, 0x466b19fd)
                    quest(mark, 8, 'Shard')
                    reward(mark, 120, 65)
                    at('shard')
                    mark = use('shard')
                    arrive(mark, area['overworld'], 'shard')
                    peer.send('story_scene_complete', id=0x40000067)
                    quest(mark, 0, 'left the Tower')
                    started = referral(mark)
                else:
                    assert spawn['cell'] == (area['overworld'] if stage=='world' else actors['explorer'])['cell']
                    quest(0, 0, 'left the Tower')
                    reward(0, 120)
                    saved = until(peer, 0, 'inventory')['items']
                    assert all(saved.count(p)==1 for p in potions)
                    assert not set(saved).intersection((heart, eye, glyph))
                    assert referral(0, stage=='explored') == started
                    if stage=='world':
                        at('explorer')
                        mark = use('explorer')
                        assert referral(mark, True) == started
                        until(peer, mark, 'quests', lambda e: any(q['id']==0x40000016 and q['phase']==1 for q in e['items']))
                mark = len(peer.events)
                peer.send('logout', id=owner)
                until(peer, mark, 'selection')
                assert not [e for e in peer.events if e['event']=='error']
                receipts = [e for e in peer.events if e['event']=='chat' and e['text'].get('key')==0xdaa117f4]
                assert len(receipts)==int(stage in ('tower','vault')), receipts
            finally:
                (root/(stage+'.json')).write_text(json.dumps(peer.events), encoding='utf8')
                peer.close()
        log = (root/'server.log').read_text()
        assert 'application event rejected' not in log and 'script request rejected' not in log, log[-900:]
    print('PASS', version, 'fresh tower, both hand-ins, glyph, shard and saved world arrival')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--later', action='store_true')
    parser.add_argument('--client-data', default=str(DAT_DIRECTORY))
    parser.add_argument('--portal-capture', type=Path, help='Path to empyrian.starter.dungeon.first.portal.elog')
    args = parser.parse_args()
    run(args.later, args.client_data, args.portal_capture)
