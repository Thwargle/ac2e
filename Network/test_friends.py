"""Check that unavailable retail friends use no custom world traffic or roster writes."""
import json
import os
import socket
import subprocess
import time
import urllib.request
import uuid

from test_gameplay import until
from test_network import DAT_DIRECTORY, Peer, ROOT, SERVER


def port(kind=socket.SOCK_STREAM):
    while True:
        with socket.socket(type=kind) as first:
            first.bind(('127.0.0.1', 0))
            result = first.getsockname()[1]
            if kind == socket.SOCK_STREAM:
                return result
            if result < 65535:
                with socket.socket(type=kind) as second:
                    try:
                        second.bind(('127.0.0.1', result + 1))
                    except OSError:
                        continue
                    return result


def stop(process, marker):
    if process and process.poll() is None:
        marker.write_text('stop\n')
        try:
            assert process.wait(timeout=10) == 0
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()


def main():
    run = ROOT / 'Saved/AC2NetworkTests' / ('friends-' + uuid.uuid4().hex)
    run.mkdir(parents=True)
    auth, world = run / 'accounts', run / 'world'
    game_port, web_port = port(socket.SOCK_DGRAM), port()
    origin = f'http://127.0.0.1:{web_port}'
    secret = 'AC2e-' + uuid.uuid4().hex
    peers = []
    game = None

    def login(account):
        request = urllib.request.Request(origin + '/api/login',
            data=json.dumps({'account': account, 'password': secret}).encode(),
            headers={'Content-Type': 'application/json'})
        with urllib.request.urlopen(request, timeout=5) as response:
            return json.load(response)

    def enter(peer, character):
        mark = len(peer.events)
        peer.send('enter', id=character)
        until(peer, mark, 'player')
        peer.send('ready')
        until(peer, mark, 'status', lambda e: e['phase'] == 'world')
        assert not any(e.get('event')=='friends' for e in peer.events[mark:])

    def join(account, name):
        token = login(account)
        peer = Peer()
        peers.append(peer)
        peer.send('connect', host='127.0.0.1', port=game_port, account=token['account'], ticket=token['ticket'])
        listing = peer.wait('characters')['characters']
        existing = next((row for row in listing if row['name'] == name), None)
        if not existing:
            peer.send('create', name=name, race=1, sex=4096, start_area=0, physical=[[1, 1], [2, 1]])
            existing = peer.wait('created')['character']
        peer.id = existing['id']
        enter(peer, peer.id)
        return peer

    def command(peer, action, event, **fields):
        mark = len(peer.events)
        peer.send('friends', action=action, **fields)
        return until(peer, mark, event)

    with (run / 'server.log').open('w') as log:
        def launch(*args):
            return subprocess.Popen([str(SERVER), *map(str, args)], stdout=log, stderr=log,
                env=dict(os.environ, PYREALIUM_UNREAL_LEGIONS_DATA='1'), creationflags=subprocess.CREATE_NO_WINDOW)

        def start_game(*extra):
            proc = launch('serve', '--bind', f'127.0.0.1:{game_port}', '--auth-data', auth, '--data', world,
                '--game-data', DAT_DIRECTORY, '--content', 'none', '--encounters', 'none', '--seconds', '150', *extra)
            time.sleep(1)
            assert proc.poll() is None, run
            return proc

        web = launch('account-web', '--auth-data', auth, '--data', world, '--web-bind', f'127.0.0.1:{web_port}',
            '--public-origin', origin, '--public-host', '127.0.0.1', '--public-port', game_port)
        try:
            time.sleep(.7)
            assert web.poll() is None, run
            game = start_game()
            peer = join('friend_alpha', 'Aster Watcher')
            for action in ('list', 'add', 'mode', 'remove'):
                result = command(peer, action, 'friend_error', name='Birch Walker')
                assert 'unavailable' in result['message'], result
            assert not (world / 'gun-users.json').exists()
            print('PASS: friends unavailable without a custom world request or roster write.', run)
        finally:
            for peer in peers:
                peer.close()
            stop(game, world / 'stop.request')
            stop(web, auth / 'account-stop.request')


if __name__ == '__main__':
    main()
