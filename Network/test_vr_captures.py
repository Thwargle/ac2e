"""Verify combat wire fixtures directly from the private retail recordings.

python -B Network/test_vr_captures.py [path-to-extracted-packets]
No player credentials or capture files are needed by the Rust fixture tests.
"""
import argparse
import collections
import json
import math
from pathlib import Path
import struct
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'AC2E/emulator/tools'))
from capture_packets import reassemble


def records(path):
    for msg in reassemble(path.read_bytes(), collections.Counter(), track_streams=True):
        if msg.time is None or len(msg.data) < 12:
            continue
        op = struct.unpack_from('<I', msg.data)[0]
        if op in (0x10053, 0x10066, 0x1006d, 0x10077, 0x10086, 0x100a8) and len(msg.data) % 4 == 0:
            yield round(msg.time * 1000), struct.unpack(f'<{len(msg.data)//4}I', msg.data)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('directory', type=Path, nargs='?', default=ROOT / 'Saved/PacketCorpus/extracted')
    directory = parser.parse_args().directory

    catalogs = [json.loads((ROOT/'AC2E/emulator/content'/branch/'skill-presentation.json').read_text())['skills']
                for branch in ('', '7230')]

    def check_flight(name, story, skill, target, cues, hits, distance):
        # Last observed CPositionPacks at animation start. All three examples
        # share one block, so no world-origin conversion is necessary.
        ids = (story[1:3], (target,0x81300000))
        poses = {}
        for t,w in records(next(directory.rglob(name))):
            if w == story:
                break
            if w[0] == 0x10086 and len(w) == 14 and w[1:3] in ids:
                poses[w[1:3]] = (t,w[6]>>16,struct.unpack('<fff',struct.pack('<III',*w[7:10])))
        else:
            raise AssertionError('Missing animation')
        a,b = (poses[i] for i in ids)
        assert a[1] == b[1] and t-min(a[0],b[0]) < 4000
        metres = math.dist(a[2],b[2])
        assert abs(metres-distance)<.01
        rate, = struct.unpack('<f',struct.pack('<I',story[9]))
        for catalog in catalogs:
            speed = catalog[f'{skill:x}']['missile_speed']
            assert speed == (20 if skill==0x59 else 35)
            flight = 1000*metres/speed
            residual = [round(t-cue/rate) for t,cue in zip(hits,cues,strict=True)]
            # Arrival includes frame batching, target motion and network delay.
            assert all(abs(ms-flight)<100 for ms in residual), (skill,flight,residual)
            assert max(residual)-min(residual)<30
        print(f'{skill:#x} at {metres:.2f}m, predicted flight {flight:.0f}ms, observed after scaled cues {residual}ms')

    def window(name, first):
        path = next(directory.rglob(name))
        events = iter(records(path))
        start = next(t for t, w in events if w == first)
        for time, words in events:
            if time > start + 20000:
                break
            yield time - start, words

    def load(name, request):
        return window(name, (0x10053, *request))

    melee = load('combat.log.entering.combat.and.mob.out.of.range.elog',
                 (0x82040008, 12, 2, 0x51b47d3f, 0x81200000))
    swing = next(t for t, w in melee if w[:3] == (0x100a8, 0xaebf, 0x21200000)
                 and w[4] == 0x36 and w[8] == 0x41000089 and 0x51b47d3f in w[13:])
    assert swing == 199
    assert next(t for t, w in melee if w == (0x10053, 0x82040010, 0)) > swing

    bow = load('pkt_2017-1-22_1485085945_log.pcap',
               (0x82040008, 12, 2, 0x890db6f1, 0x81300000))
    launch = next(t for t, w in bow if w == (
        0x100a8, 0xe237, 0x21300000, 0x2ca0002, 0x36, 0xe237, 0x21300000,
        0x625, 0x410000e2, 0x3f9086a9, 1, 1, 0, 0xc7, 2, 2, 0x323, 0x890db6f1, 0x81300000,
        0x890db4b5, 0x81300000, 1))
    repeat = next(t for t, w in bow if w[:3] == (0x100a8, 0xe237, 0x21300000)
                  and w[4] == 0x36 and w[8] == 0x410000e6 and 0x890db6f1 in w[13:])
    impact = next(t for t, w in bow if w[:3] == (0x100a8, 0x890db6f1, 0x81300000)
                  and w[4:8] == (0x32, 0xe237, 0x21300000, 0xc7))
    assert (launch, repeat, impact) == (397, 1982, 2928)
    assert next(t for t, w in bow if w == (0x10053, 0x82040020, 12, 2, 0x890db6f1, 0x81300000)) > impact
    old_stop = load('ac2_linvak_winterhollows_entrance.portal.elog',
                    (0x82040025, 12, 2, 0x51bc5ee5, 0x81200000))
    list(old_stop)  # advancing the generator requires finding the exact request
    print(f'Melee +{swing}ms, bow launch +{launch}ms, repeat +{repeat}ms, impact +{impact}ms, both targeted stops')

    for name, counter, skill, target, high, behavior, delay in [
        ('brieft.fight.and.loot.elog', 4, 0x60, 0x51b3ecc3, 0x81200000, 0x410000b9, 2100),
        ('pkt_2017-1-29_1485732337_log.pcap', 17, 0x59, 0x89313326, 0x81300000, 0x410000b6, 260),
    ]:
        observed = list(load(name, (0x8204000b, 28, 1, counter, 1, skill, 2, target, high)))
        events = iter(observed)
        cast = next(t for t, w in events if w[0]==0x100a8 and w[4]==0x1e and w[8]==behavior
                    and w[1:3]==w[5:7] and (w[12:14]==(counter,skill) or w[13:15]==(counter,skill))
                    and target in w[15:])
        assert cast == delay
        reset = next(t for t, w in events if w[:2]==(0x10066,0x8214000d) and len(w)==29
                     and w[8:10]==(0x02310000,15) and w[24]==skill and w[17]&0x20
                     and struct.unpack('<d',struct.pack('<II',*w[10:12]))[0]>0)
        assert cast < reset
        if skill == 0x59:
            impact = next(t for t,w in events if w[:3]==(0x100a8,target,high)
                          and w[4:8]==(0x12,0xdfd,0x21300000,skill))
            assert (reset, impact-cast) == (2023,2075)
            assert not any(w[:2]==(0x10077,0x12f) for t,w in observed if t <= impact)
            story = next(w for t,w in observed if t==cast and w[0]==0x100a8 and w[1]==0xdfd and len(w)>8 and w[8]==behavior)
            check_flight(name,story,skill,target,[1042],[impact-cast],24.14)
        print(f'Skill {skill:#x} counter {counter}, animation +{cast}ms, server reset +{reset}ms')

    # The recorded 0x5d7 and starter 0x5d3 use the same E2 animation and projectile hook.
    # The recording measures animation to hit, not a separate missile launch.
    for name, start, target, skill, cues, times in [
        ('pkt_2017-1-22_1485116763_log.pcap',
         (0x100a8,0xddae,0x21300000,0x7d0096,0x36,0xddae,0x21300000,0x625,0x410000e2,
          0x3f8d27bd,1,1,0,0x5d7,2,2,0x323,0x89110bb5,0x81300000,0x88e73285,0x81300000,1),
         0x89110bb5,0x5d7,[1134],[1174]),
        ('quest bestow.pcapng',
         (0x100a8,0x2fe,0x21300000,0x2e70026,0x1e,0x2fe,0x21300000,0x625,0x410000f2,
          0x3f89a108,1,1,0,0x44,0x61b,4,2,0x1a0,0x5fefdff,0x81300000,0x5b010db,0x81300000,
          0x40000008,0x723,0x5fefdff,0x81300000,0x5ade8b1,0x81300000,1,1,
          0x723,0x5fefdff,0x81300000,0x5ade8b1,0x81300000,2,2),
         0x5fefdff,0x61b,[350,671],[989,1299]),
    ]:
        hits = (t for t,w in window(name,start) if w[:3]==(0x100a8,target,0x81300000)
                and len(w)>=8 and w[4] in (0x12,0x32) and w[5:8]==(*start[1:3],skill))
        assert [next(hits) for _ in times] == times
        check_flight(name,start,skill,target,cues,times,5.38 if skill==0x5d7 else 21.18)

    # The travel timer and SkillInfo use the same server clock.
    name = 'pkt_2017-1-22_1485084091_log.pcap'
    stamp = (0x10077,0x12f,0x1c227513,0x419ee025)
    batch = [w for t,w in records(next(directory.rglob(name))) if t==1485084109630]
    assert stamp in batch and (0x1006d,0xbb8,0x41f00000) in batch  # 30.0 seconds
    assert any(w[:2]==(0x10066,0x8214000d) and len(w)==29 and w[24]==0x343
               and w[10:12]==stamp[2:] for w in batch)
    print('Lifestone Recall and shared recovery start together for 30s')

    rejected = load('pkt_2017-1-22_1485104472_log.pcap',
                    (0x8204000b, 28, 1, 1, 1, 0xcf, 2, 0x890eafb5, 0x81300000))
    assert next(t for t,w in rejected if w==(0x10066,0x82040019,8,1,1)) == 377
    assert next(t for t,w in rejected if w==(0x10066,0x8204001a,28,1,0xcf,2,0x890eafb5,0x81300000,1,0x7542)) == 377
    print('PASS rejected skill ends request without a successful animation')


if __name__ == '__main__':
    main()
