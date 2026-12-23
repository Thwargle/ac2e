"""Recover target-class gates and their conditional hit children.

Usage: import_hit_combos.py GAME_DATA OUTPUT [--icefire]
The Icefire option verifies a client snapshot only. No server catalog uses it.
"""
import argparse
import hashlib
import json
from pathlib import Path

from ac2_dat import Dat
from import_skill_effects import objects, struct_fields, list_items, floating, REF, NODE

# Pairs selected by their skill text, then verified against the effect graph.
LINKS = [(0xa5, 0xa9), (0x310, 0x314), (0x2db, 0x2e3), (0x2e3, 0x2e5),
         (0x15e, 0x161), (0x2fe, 0x2fc),
         (0x14, 0x18), (0x2d, 0x29), (0x38, 0x33), (0x146, 0x14c)]
# Pin -> Localized Destruction -> Phantom Blow requires different casters.
SETUPS = ((0x319, 0x1ac, 0x2f65, 0x2f6c),
          (0x4b8, 0x61b, 0x2f66, 0x2f6d),
          (0x781, 0x839, 0x2f67, 0x2f6e))
EXPEL = 0x4f4  # the variant whose target mask includes monsters


def extract(portal, icefire):
    hashes = {}
    row_type = 0x1b8d0000 if icefire else 0x31ed0000

    class Record:
        def __init__(self, did):
            raw = portal.read(did)
            hashes[f'{did:08x}'] = hashlib.sha256(raw).hexdigest()
            self.w, self.g = objects(raw)
            self.f = struct_fields(self.w, self.g[0][1])

        def seq(self, idx, kind):
            if idx == 0xffffffff:
                return []
            tag, b = self.g[idx]
            if tag != NODE or self.w[b + 2] != kind:
                raise ValueError(f'wrong list kind for object {idx}')
            return list_items(self.w, b)

        def did(self, idx):
            tag, b = self.g[idx]
            if tag != REF:
                raise ValueError('missing effect reference')
            return self.w[b+1]

        def values(self, idx):
            points = []
            for item in self.seq(idx, 0xffff0061):
                value, rank = self.seq(item, row_type)
                points.append([floating(rank), floating(value)])
            return points

    w, g = objects(portal.read(0x700016e2))
    k = g[1][1]
    skills = {w[k+4+2*i]: w[g[w[k+5+2*i]][1]+1] for i in range(w[k+3] & 65535)}

    def verify_restraint(rec, stats):
        # Each child sets exactly one movement property to zero.
        if rec.seq(rec.f[30], 0xffff000a) != list(stats):
            raise ValueError('movement stat set changed')
        modifiers = rec.seq(rec.f[35], 0xffff0065)
        if len(modifiers) != len(stats):
            raise ValueError('movement modifier count')
        for ref, stat in zip(modifiers, stats):
            m = rec.seq(ref, 0x015e0000)
            if (m[3] != 9 or rec.seq(m[30], 0xffff000a) != [stat]
                    or rec.values(m[36]) != [[0., 0.]]):
                raise ValueError('unreviewed movement modifier')

    # Class 2ef4 is the same type-9 stat as Inflation, Lasting Inflation
    # and Ultimate Inflation (each says the victim is worth 3% more XP).
    # Export the factor as a whole percent to avoid float rounding on payout.
    kill_xp = None

    def compound(rec):
        nonlocal kill_xp
        # Follow the actual children, never an adjacent record or a shared
        # class number. Legions has this class elsewhere but not on this skill.
        parts = [Record(rec.did(r)) for r in rec.seq(rec.f[35], 0xffff0065)]
        if [(p.f[5], p.f[3]) for p in parts] != [(0x2ef3, 0), (0x2ef4, 9),
                                                   (0x2f01, 0x21), (0x2f00, 0x11)]:
            raise ValueError('unreviewed Phantom Blow children')
        hold, scalar, hit, dot = parts
        verify_restraint(hold, (0x30127, 0x30129))
        if (hold.values(hold.f[0]) != [[0., 2.5]] or scalar.values(scalar.f[0]) != [[0., 2.5]]
                or scalar.seq(scalar.f[30], 0xffff000a) != [0xc0138]
                or scalar.values(scalar.f[36]) != [[0., floating(0x3fa147ae)]]):
            raise ValueError('unexpected compound control')
        modifier = dict(effect_class=scalar.f[5], percent=round(scalar.values(scalar.f[36])[0][1] * 100))
        if kill_xp is not None and kill_xp != modifier:
            raise ValueError('conflicting kill XP modifiers')
        kill_xp = modifier
        direct = hit.values(hit.f[37])
        ticks = dot.values(dot.f[37])
        if (not direct or not ticks or any(y >= 0 for _, y in direct + ticks)
                or dot.values(dot.f[0]) != [[0., 30.]] or floating(dot.f[2]) != 1.):
            raise ValueError('unexpected compound damage')
        return dict(fx=rec.f[1], damage=direct, grant=hold.f[5], seconds=hold.values(hold.f[0]),
                    periodic=dict(effect=rec.did(rec.seq(rec.f[35], 0xffff0065)[3]),
                                  damage=ticks, fx=dot.f[1], seconds=dot.values(dot.f[0]),
                                  period=floating(dot.f[2])))

    def child(did):
        rec = Record(did)
        f = rec.f
        if f[3] == 0 and f[5] == 0x2eff:
            return compound(rec)
        if f[3] == 0x21:
            points = rec.values(f[37] if f[36] in (0, 0xffffffff) else f[36])
            if not points or any(y >= 0 for _, y in points):
                raise ValueError(f'invalid bonus health change {did:x}')
            return dict(damage=points, fx=f[1])
        if f[3] == 5:
            return marker(rec)
        raise ValueError(f'unreviewed child {did:x}')

    def marker(rec):
        f = rec.f
        rows = rec.values(f[0])
        if not rows or any(not 0 < y <= 60 for _, y in rows):
            raise ValueError('unbounded target mark')
        return dict(grant=f[5], seconds=rows, fx=f[1])

    # Decode independently of the training import. Runtime::load checks that
    # these hit hooks, damage curves and presentation agree with that catalog.
    team = {}
    def team_attack(skill, rec):
        from import_skill_presentation import presentation, missile_visual
        f = rec.f
        race = 8 if skill == 0x839 else 16
        if f[2] != race or f[23] != 0x41 or not f[44] & 0x80:
            raise ValueError('unexpected team skill entitlement or target')
        hooks = [list_items(rec.w, rec.g[j][1]) for j in rec.seq(f[65], 0xffff0061)]
        indices = {0x61b: [0, 1, 2], 0x781: [1], 0x839: [1, 2]}
        if [h[13] for h in hooks] != indices[skill]:
            raise ValueError('changed team skill timing')
        damage = [rec.values(h[31]) for h in hooks if h[13]]
        if not damage[0] or any(row != damage[0] for row in damage):
            raise ValueError('incompatible damage hooks')
        p = presentation(portal.read(skills[skill]))
        p['missile_visual'] = 0
        if p['missile_entity']:
            entity = p['missile_entity']
            raw = portal.read(entity)
            hashes[f'{entity:08x}'] = hashlib.sha256(raw).hexdigest()
            p['missile_visual'] = missile_visual(raw)
            portal.read(p['missile_visual'])
        team[skill] = dict(race=race, damage=damage[0], story=f[43], fx=hooks[-1][15],
                           targets=f[44], right=f[30], left=f[49], range=floating(f[69]),
                           vigor=abs(f[60] - 2**32), reset_ms=round(floating(f[34]) * 1000),
                           presentation=p)
        # Sneaky Assault also opens a distinct self combo. Pin the record
        # without applying it to the victim.
        for index in rec.seq(f[36], 0xffff0065):
            own = Record(rec.did(index))
            if skill != 0x839 or own.f[3] != 5 or own.f[5] != 0x2ffc:
                raise ValueError('unknown own effect')

    rules = {}
    openers = {n for setup in SETUPS for n in setup[:2]}
    for skill in sorted({n for pair in LINKS for n in pair} | openers | {EXPEL}):
        rec = Record(skills[skill])
        if rec.f[0] != skill:
            raise ValueError('wrong skill')
        if skill in (0x61b, 0x781, 0x839):
            team_attack(skill, rec)
        nodes = [(None, rec.f[58])]
        for index, ref in enumerate(rec.seq(rec.f[65], 0xffff0061)):
            hook = list_items(rec.w, rec.g[ref][1])
            if hook[24] not in (0, 0xffffffff):
                nodes.append((index, hook[24]))
        rules[skill] = out = []
        for index, slot in nodes:
            for ref in rec.seq(slot, 0xffff0065):
                did = rec.did(ref)
                effect = Record(did)
                f = effect.f
                if skill == EXPEL:
                    # Unlike later instant vitals, the Eff_Impulse magnitude
                    # remains at field 36 in every reviewed archive.
                    if (did != 0x70000862 or f[3] != 0x806 or f[5] != 0x279 or len(f) != 37
                            or not rec.f[44] & 0x80 or effect.values(f[36]) != [[1., 10.], [50., 40.]]):
                        raise ValueError('unreviewed Expel impulse')
                    out.append(dict(effect=did, hook=index, yes=dict(impulse=effect.values(f[36]), fx=f[1])))
                elif skill == 0x781 and f[3] == 0 and f[5] in (0x303d, 0x466):
                    if f[5] == 0x303d:
                        verify_restraint(effect, (0x30127, 0x30129))
                    out.append(dict(effect=did, hook=index, yes=marker(effect)))
                elif skill == 0x319 and f[3] == 0 and f[5] in (0x366, 0x465):
                    if f[5] == 0x366:
                        verify_restraint(effect, (0x30127,))
                    out.append(dict(effect=did, hook=index, yes=marker(effect)))
                elif f[3] == 5:
                    out.append(dict(effect=did, hook=index, yes=marker(effect)))
                elif f[3] == 6 and len(f) == 43 and f[39] != 0xffffffff:
                    required, = effect.seq(f[39], 0xffff000a)
                    rule = dict(effect=did, hook=index, requires=required, yes=child(effect.did(f[37])))
                    if f[42] != 0xffffffff:
                        rule['no'] = child(effect.did(f[42]))
                    out.append(rule)
    for a, b in LINKS:
        tags = {r['yes']['grant'] for r in rules[a] if 'grant' in r['yes'] and 'requires' not in r}
        if not any(rule.get('requires') in tags and 'damage' in rule['yes'] for rule in rules[b]):
            raise ValueError(f'unconfirmed link {a:x} -> {b:x}')
    if len(rules[EXPEL]) != 1:
        raise ValueError('expected one Expel impulse')
    if {r['yes']['grant'] for r in rules[0x319]} != {0x366, 0x465, 0x2f65}:
        raise ValueError('unconfirmed Pin effects')
    if {r['yes']['grant'] for r in rules[0x781]} != {0x303d, 0x466, 0x2f67}:
        raise ValueError('unconfirmed Blindside effects')
    for opener, follow, source, result in SETUPS:
        grants = {r['yes']['grant'] for r in rules[opener]}
        if source not in grants or [(r['requires'], r['yes']['grant']) for r in rules[follow]] != [(source, result)]:
            raise ValueError(f'unconfirmed Phantom Blow setup {opener:x} -> {follow:x}')
    gates = {r['requires']: r['yes'] for r in rules[0x146] if 'requires' in r}
    if set(gates) != {0x2f6c, 0x2f6d, 0x2f6e} or any(
            gates[k]['grant'] != k + 3 and 'periodic' not in gates[k] for k in gates):
        raise ValueError('unconfirmed Phantom Blow branch')
    if len({('periodic' in ch) for ch in gates.values()}) != 1:
        raise ValueError('mixed Phantom Blow gates')
    return dict(skills=rules, team_attacks=team, kill_xp=kill_xp, record_sha256=dict(sorted(hashes.items())))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--icefire', action='store_true')
    args = parser.parse_args()
    with Dat(args.directory / 'portal.dat') as archive:
        archive.index()
        catalog = extract(archive, args.icefire)
    args.output.write_text(json.dumps(catalog, indent=2, allow_nan=False)+'\n', encoding='utf8', newline='\n')
    print(f'{len(LINKS)} damage links plus three Phantom Blow chains, {len(catalog["record_sha256"])} pinned records')
