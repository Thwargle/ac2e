"""Loopback AC2E with two real bridge sessions. Replay the commands from the VR smoke test.

Set AC2_DAT_DIRECTORY to the server install. For 7230 use --later and
--client-data with the player's patched Icefire DAT directory.
"""
import argparse
import json
import math
import os
import subprocess
import time
import uuid

from test_expansion_characters import port_pair, tower_fixture
from test_gameplay import until
from test_network import DAT_DIRECTORY, ROOT, SERVER, Peer


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--orb', action='store_true', help='Exercise Empyrean Auto1 and Strike in the tower')
    parser.add_argument('--later', action='store_true')
    parser.add_argument('--client-data', default=str(DAT_DIRECTORY))
    args = parser.parse_args()
    version = '7230' if args.later else '7148'
    run = ROOT / 'Saved/AC2NetworkTests' / ('vr-' + version + '-' + uuid.uuid4().hex)
    run.mkdir(parents=True)
    print(run, flush=True)
    port = port_pair()
    content = run / 'world.tsv'
    fixture = ROOT / 'AC2E/emulator/tests/fixtures/human-practice-world.tsv'
    row = next(line for line in fixture.read_text().splitlines() if '\t470007d1\t' in line)
    target = str(int(row.split('\t')[0], 16))
    base = 'pyrealium-world-v3\n'
    if args.orb:
        area, entrance = tower_fixture(run)
        base = entrance.read_text().rstrip() + '\n'
        start = area['start']
        x, y, z = start['position']
        # A stationary practice target exactly 7 m down the tower passage.
        fields = row.split('\t')
        fields[3:7] = [f"{start['cell']:08x}", str(x), str(y+7), str(z)]
        if base.startswith('pyrealium-world-v4'):
            fields.append('-')  # optional v4 appearance
        row = '\t'.join(fields)
    else:
        base += next(s for s in fixture.read_text().splitlines() if '\t470007de\t' in s) + '\n'
    content.write_text(base + row + '\n')
    rules = run / 'encounters.tsv'
    # Keep one target alive through the whole test, with normal player recovery.
    rules.write_text((ROOT / 'AC2E/emulator/content/development-encounters.tsv').read_text().replace(
        'npc\t470007d1\t60\t6\t', 'npc\t470007d1\t500\t1\t'))
    peers = []
    results = {}
    with (run / 'server.log').open('w', encoding='utf-8') as log:
        server = subprocess.Popen([str(SERVER), 'serve', '--bind', f'127.0.0.1:{port}',
            '--account', 'local', '--data', str(run / 'world'), '--game-data', str(DAT_DIRECTORY),
            '--content', str(content), '--initialize-ui', 'true', '--encounters', str(rules),
            '--lifestones', 'false' if args.orb else 'true', '--portals', 'true' if args.orb else 'false', '--seconds', '150'],
            stdout=log, stderr=log, creationflags=0x08000000,
            env=dict(os.environ, PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1'))
        try:
            time.sleep(1)
            assert server.poll() is None, (run / 'server.log').read_text()[-650:]
            for name in ('Motion Tester', 'Motion Observer'):
                p = Peer()
                peers.append(p)
                p.send('connect', host='127.0.0.1', port=port, account='local',
                       version=version, dat_directory=args.client_data)
                p.wait('characters', timeout=40)
                p.send('create', name=name, start_area=0x40000007 if args.orb else 0,
                       race=16 if args.orb else 1, sex=4096, physical=[[1, 1], [2, 1], [4, .5]])
                p.id = p.wait('created')['character']['id']
                p.send('enter', id=p.id)
                p.wait('player')
                p.send('ready')
                p.wait('status', lambda e: e['phase'] == 'world')
                until(p, 0, 'inventory', lambda e: len(e['items']) >= 3)
                until(p, 0, 'object', lambda e: e['id'] == target)
            hero, remote = peers
            until(remote, 0, 'object', lambda e: e['id'] == hero.id)

            def move(x, heading, motion):
                mark = len(remote.events)
                hero.send('move', cell=0x02990109, position=[x, 241., -45.052765],
                          heading=heading, motion=motion)
                update = until(remote, mark, 'position', lambda e: e['id'] == hero.id and abs(e['position'][0]-x)<.01)
                # Native position events pack heading into one byte.
                assert abs(update['heading']-int(heading*255/360)*360/255)<.01, update
                assert all(abs(a-b)<.01 for a,b in zip(motion,update['motion'],strict=True)), update

            if not args.orb:
                move(57., 90., [0., 1., 0.])
                move(57.3, 135., [1., 0., 0.])
                move(57.5, 90., [0., 0., 0.])
                results['observer_movement_turn_strafe_stop'] = True

            def equip(definition):
                item = until(hero, 0, 'object', lambda e: e.get('container') == hero.id and e.get('entity') == definition)
                mark = len(hero.events)
                hero.send('use', item=item['id'], target='0')
                ack = until(hero, mark, 'inventory_result', lambda e: e['id'] == item['id'])
                assert ack['status'] == 0 and ack['equipped'] == 0x40, ack
                until(remote, 0, 'object', lambda e: e['id'] == item['id'] and e.get('parent') == hero.id and e.get('holding'))
                hero.send('target', id=target)
                hero.send('attack', id='0')

            def once(behavior, skill=None):
                start, observed = len(hero.events), len(remote.events)
                if skill:
                    hero.send('skill', skill=skill, target=target)
                    request = until(hero, start, 'skill_requested')['request']
                else:
                    hero.send('attack', id=target)
                    request = None
                def launch(e):
                    return e['id'] == hero.id and e['animated'] and e['attacker'] == hero.id
                story = until(hero, start, 'story', launch, timeout=5)
                launched = time.monotonic()
                launches.append(launched)
                hero.send('stop_target', id=target)
                assert story['basic'] == (not skill) and story['request'] == request, story
                assert until(remote, observed, 'story', launch)['request'] == request
                until(remote, observed, 'behavior', lambda e: e['id'] == hero.id and e['behavior'] == behavior)
                if skill:
                    assert story['skill'] == skill
                    reset = until(hero, start, 'skills', lambda e: any(
                        s['id']==skill and s.get('reset_started',-1)>=0 for s in e['items']))
                    used = next(s['reset_started'] for s in reset['items'] if s['id']==skill)
                    assert used >= 0
                    if skill == 0x60:
                        until(remote, observed, 'fx', lambda e: e['id'] == hero.id and e['fx'] == 0x810001cd)
                if behavior in (0x410000e2, 0x4100007a):
                    for peer, mark in [(hero,start),(remote,observed)]:
                        shot = until(peer, mark, 'missile', lambda e: e['target']==target, timeout=3)
                        released = time.monotonic()
                        until(peer, mark, 'remove', lambda e: e['id']==shot['id'])
                        if args.orb:
                            speed = math.hypot(*shot['velocity'])
                            assert 34.7 < speed < 35.3, shot
                            if peer is hero:
                                windup, flight = released-launched, time.monotonic()-released
                                expected_windup = .837 if skill else 1.134
                                assert expected_windup-.12 < windup < expected_windup+.35, windup
                                assert .12 < flight < .48, flight
                                results['strike' if skill else 'auto'] = [round(windup,3), round(flight,3), round(speed,2)]
                assert not any(e['event']=='quality' and e['table']==8 and e['key']==0x12f
                               for e in hero.events[start:])
                expected = skill or (0x5d3 if args.orb else 0xc7 if behavior == 0x410000e2 else 0x7a)
                for peer, mark in [(hero,start),(remote,observed)]:
                    until(peer, mark, 'story', lambda e: e['id']==target and e['attacker']==hero.id
                          and not e['animated'] and e['skill']==expected, timeout=3)
                elapsed = time.monotonic()-launched
                lower = {0x4100007a: .90, 0x41000089: .30, 0x410000e2: .70, 0x410000b9: .55}[behavior]
                assert lower < elapsed < 2.5, (behavior, elapsed)
                results.setdefault('launch_to_result_s', []).append(round(elapsed, 3))
                return start, observed

            def quiet(marks):
                time.sleep(1.6)
                for peer, mark in zip(peers, marks):
                    shots = [e for e in peer.events[mark:] if e['event']=='story' and e['id']==hero.id and e['animated']]
                    assert len(shots)==1, shots
                assert not any(e['event']=='combat' and not e['enabled'] for e in hero.events[marks[0]:])

            def peace():
                mark = len(hero.events)
                hero.send('combat', enabled=False)
                until(hero, mark, 'combat', lambda e: not e['enabled'])

            launches = []
            if args.orb:
                equip(0x47003855)
                quiet(once(0x410000e2))
                quiet(once(0x4100007a, 0x621))
                peace()
            else:
                equip(0x470007ee)
                once(0x41000089)
                marks = once(0x41000089)
                elapsed = launches[1] - launches[0]
                # The encounter tick is 100 ms and the two sockets poll independently.
                assert 1.20 < elapsed < 2.25, elapsed
                results['second_swing_wait_s'] = round(elapsed, 3)
                quiet(marks)
                peace()
                equip(0x470007ed)
                quiet(once(0x410000e2))
                results['one_arrow_both_peers'] = True
                peace()
                equip(0x470007e0)
                quiet(once(0x410000b9, 0x60))
                mark = len(hero.events)
                hero.send('skill', skill=0x60, target=target)
                rejected = until(hero, mark, 'skill_requested')['request']
                until(hero, mark, 'skill_finished', lambda e: e['request']==rejected, timeout=3)
                until(hero, mark, 'chat', lambda e: 'recovering' in str(e), timeout=2)
                assert not any(e['event']=='skills' for e in hero.events[mark:])
                time.sleep(3.0)
                quiet(once(0x410000b9, 0x60))
                results['single_spell_reject_early_recast_after_reset'] = True
                peace()
                # An ordinary spell has only its own reset. Successful travel
                # publishes a shared reset which must also block that spell.
                stone = until(hero, 0, 'object', lambda e: e.get('entity')==0x470007de)
                mark = len(hero.events)
                hero.send('use', item=stone['id'], target='0')
                until(hero, mark, 'chat', lambda e: 'bound' in str(e).lower())
                hero.send('recall')
                recall = until(hero, mark, 'skills', lambda e: any(
                    s['id']==0x343 and s.get('reset_started',-1)>=0 for s in e['items']), timeout=15)
                stamp = next(s['reset_started'] for s in recall['items'] if s['id']==0x343)
                def quality(table, key):
                    return until(hero, mark, 'quality', lambda e: e['table']==table and e['key']==key)['value']
                assert quality(8,0x12f)==stamp and quality(3,0xbb8)==30
                hero.send('ready')
                mark = len(hero.events)
                hero.send('recall')
                retry = until(hero, mark, 'skill_requested', lambda e: e['skill']==0x343)['request']
                until(hero, mark, 'skill_finished', lambda e: e['request']==retry, timeout=3)
                until(hero, mark, 'chat', lambda e: 'Skills are recovering' in str(e), timeout=3)
                mark = len(hero.events)
                hero.send('skill', skill=0x60, target=target)
                blocked = until(hero, mark, 'skill_requested')['request']
                until(hero, mark, 'skill_finished', lambda e: e['request']==blocked, timeout=3)
                until(hero, mark, 'chat', lambda e: 'Skills are recovering' in str(e), timeout=3)
                assert not any(e['event']=='skills' for e in hero.events[mark:])
                time.sleep(30.1)
                hero.send('target', id=target)
                hero.send('attack', id='0')
                quiet(once(0x410000b9, 0x60))
                results['recall_blocks_recall_and_spell_then_expires_s'] = 30
                peace()
            assert 'script request rejected' not in (run/'server.log').read_text()
            print('PASS', version, results)
            (run / 'result.json').write_text(json.dumps(results))
        finally:
            for i, peer in enumerate(peers):
                peer.close()
                (run / f'peer{i}.json').write_text(json.dumps(peer.events))
            if server.poll() is None:
                (run/'world/stop.request').write_text('stop\n')
                server.wait(timeout=12)


if __name__ == '__main__':
    main()
