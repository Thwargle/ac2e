"""Estimate equipment rolls from witnessed deaths and first corpse openings.

Use the v2 loot audit and its original recording paths. Only aggregate
outcomes leave this tool. A death without a complete opening is censored.
"""
import argparse
import collections
import hashlib
import json
import struct
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from capture_packets import reassemble
from import_loot_tables import localized_name, semantic_key, templates

ARMOR = {1, 2, 8, 16, 32}
DRUDGE = range(0x47003dfe, 0x47003e0a)
# Patched and stock root packages 1b08 / 368b. Include the shorter
# template in the search, but do not infer a completed craft from a request.
MINOR = {0xef8, 0x56b7, 0xfe04, 0x5c64, 0x58ce, 0x2903,
         *range(0x1081, 0x108f, 2), *range(0x2906, 0x2911, 2)}


def iid(words, offset):
    return words[offset] | words[offset+1] << 32


def actor_reference(words):
    candidates = [i for i, value in enumerate(words) if value >> 24 == 0x47]
    if len(candidates) == 1:
        return words[candidates[0]]
    # 1484455493 contains Sable Carenzi in cell 47950013. The cell and
    # entity both start with 47. Only use the marked class/definition pair
    # if the caller can also confirm its base class and visual in the DAT.
    marked = [(words[i], words[i-1], words[4]) for i in candidates
              if i > 6 and words[i-2] == 0x021f8001]
    return marked[0] if len(marked) == 1 else None


def verified_actor(reference, source):
    if not isinstance(reference, tuple):
        return reference
    definition, base, visual = reference
    row = source.get(definition)
    if row and (row['base'], row['visual']) == (base, visual):
        return definition
    return None


def initial_open(use, flag, reply):
    # A replicated 2be=true can precede the contents of *this* Use.
    # Across the captures the lag is at most 118 ms, and movement to
    # the corpse can take up to 4.9 s. Keep missing timestamps censored.
    return (use is not None and flag is not None and reply is not None
            and 0 <= flag - use <= 5 and 0 <= reply - flag <= 0.25)


def scan(task):
    audit, record = task
    digest = record['sha256']
    data = Path(record['path']).read_bytes()
    assert hashlib.sha256(data).hexdigest() == digest
    report = json.loads((audit / (digest + '.json')).read_bytes())
    assert report.get('format', 2) == 2 and report['sha256'] == digest
    corpses, items = {}, {}
    for obj in report['objects']:
        key = int(obj['source_iid'], 16)
        if obj['corpse'] and obj['entity'] == 0x47000539:
            corpses.setdefault(key, obj)
        elif obj['container']:
            items[key] = obj
    actors, deaths, bodies, opens, magic = {}, {}, {}, {}, {}
    uses, opening = {}, {}
    invalid, unpaired = set(), set()
    minor = collections.Counter()
    for message in reassemble(data, collections.Counter()):
        b = message.data
        if len(b) < 8:
            continue
        op, fn = struct.unpack_from('<II', b)
        if (op, fn) == (0x10053, 0x82060012):
            recipe = struct.unpack_from('<I', b, len(b)-4)[0]
            if recipe >> 24 == 0x6f and recipe & 65535 in MINOR:
                minor[recipe] += 1
        if (op, fn) == (0x10053, 0x820e000c) and len(b) == 24:
            # Closing a known body before its first recorded list means the
            # beginning of that interaction is missing from this recording.
            body, = struct.unpack_from('<Q', b, 16)
            if body in corpses and body not in opens:
                invalid.add(body)
            continue
        if (op, fn) == (0x10053, 0x82160016) and len(b) == 172:
            w = struct.unpack('<43I', b)
            if w[2:5] == (160, 5, 2) and w[9:11] == (0x02450000, 20):
                body = iid(w, 13)
                if body in bodies:
                    uses.setdefault(body, message.time)
            continue
        if not corpses or (op not in (0x10058, 0x1006a, 0x1006c) and fn != 0x820e005d):
            continue
        w = struct.unpack_from('<%dI' % (len(b)//4), b)
        if len(w) < 6:
            continue
        key = iid(w, 1)
        if op == 0x1006a and w[4:6] == (3, 0x400030):
            deaths[key] = message.time
        elif op == 0x1006c and w[4] == 0x2be and key in corpses and key not in opens:
            if w[5] != 1 or key in opening or key not in uses:
                invalid.add(key)
            else:
                opening[key] = message.time
        elif op == 0x10058:
            if key in corpses:
                if key in bodies or len(w) < 20 or w[-6] != 0x30:
                    continue
                # The final identity fields mirror 0x141 (defeated object)
                # and 0x140 (owner). The corpse gets a new instance ID.
                victim = iid(w, -13)
                death = deaths.get(victim)
                actor = actors.get(victim)
                if death is not None and message.time is not None and 0 <= message.time-death < 1 and actor:
                    bodies[key] = actor
                elif death is None:
                    # A recording can start after a victim died. Keep these
                    # opens separate from the witnessed-kill denominator.
                    bodies[key] = actor
                    unpaired.add(key)
                else:
                    invalid.add(key)
            elif key in items:
                magic.setdefault(key, any(w[j] == 0x5a43338d and w[j+1] >> 24 == 0x25
                                         for j in range(15, len(w)-1)))
            elif w[2] == 0x81300000:
                actors[key] = actor_reference(w)
        elif (op, fn) == (0x10066, 0x820e005d):
            body = iid(w, -2)
            if body not in bodies or body in opens:
                continue
            # A failed, previously viewed or unfamiliar list is never a miss.
            if body in opening and not initial_open(uses[body], opening[body], message.time):
                invalid.add(body)
                continue
            if (len(w) < 24 or w[4] or w[11] or w[18] != 0xffff003b
                    or len(w) != 24+2*w[19] or w[-4:-2] != (0, 2)):
                invalid.add(body)
                continue
            opens[body] = tuple(iid(w, i) for i in range(20, len(w)-4, 2))
    result = []
    for body, ids in opens.items():
        if body in invalid or len(set(ids)) != len(ids):
            continue
        if any(k not in magic or int(items[k]['container'], 16) != body for k in ids):
            continue
        corpse = corpses[body]
        names = (corpse.get('name') or {}).get('children', [])
        if len(names) == 1:
            result.append((body, bodies[body], names[0], corpse['visual'],
                           [(items[k]['entity'], magic[k]) for k in ids], body in unpaired))
    return digest, result, minor


# These cross-version references can have different IDs. Preserve their
# presence and compare stable inherited properties, including loot
# profile, combat attributes, quest actions and quantity controls.
VERSION_REFS = {0x41000143, 0x41000144, 0x4100020b, 0x410002ce}
PROFILE = 0x410001a6


# NPC_TrophyDrop1..4 and their rates are a separate stream from
# NPC_DeathLootProfile. Never import a trophy as equipment to bridge a
# difference in that stream. A missing profile must agree on both sides.
TROPHIES = set(range(0x410002fc, 0x41000304))


def equipment_variant(a, b):
    left, right = a['props'], b['props']
    keys = left.keys() - TROPHIES
    return (keys == right.keys() - TROPHIES
            and all(k in VERSION_REFS or left[k] == right[k] for k in keys))


def class_records(portal, did):
    # Strip only the record identity (second word for CBaseQualities).
    parts = []
    for prefix, offset in ((0x71000000, 0), (0x81000000, 4)):
        key = prefix | (did & 0xffffff)
        raw = portal.read(key)
        if len(raw) <= offset + 4 or struct.unpack_from('<I', raw, offset)[0] != key:
            raise ValueError('invalid creature defaults')
        parts.append(raw[:offset] + raw[offset+4:])
    return tuple(parts)


def equivalent(ids, rows, portal):
    first, *rest = ids
    # Different stock IDs are usable as one group only if all inherited
    # properties, visuals AND class defaults agree within each edition.
    if any(rows[d] != rows[first] for d in rest):
        return False
    try:
        return len({class_records(portal, d) for d in ids}) == 1
    except (KeyError, ValueError):
        return False


def equipment_group(row, ids, target, legions, portals):
    # Preserve unique semantic matches across quest revisions. Ambiguous
    # names also require every non-trophy, non-versioned property to agree.
    candidates = tuple(sorted(d for d in ids if (len(ids) == 1 or equipment_variant(row, target[d]))
                              and row['props'].get(PROFILE) == target[d]['props'].get(PROFILE)))
    if not candidates:
        return ()
    for d in candidates:
        old = legions.get(d)
        if (not old or old['role'] != 'monster' or old['name'] != row['name']
                or old['visual'] != target[d]['visual']
                or old['props'].get(PROFILE) != row['props'].get(PROFILE)):
            return ()
    if len(candidates) > 1 and not (portals
            and equivalent(candidates, target, portals[0])
            and equivalent(candidates, legions, portals[1])):
        return ()
    return candidates


def mapping(source, target, legions, portals=None):
    creatures, armor = collections.defaultdict(set), collections.defaultdict(set)
    gear = collections.defaultdict(set)
    for d, row in legions.items():
        if not row['ai'] and row['signature']:
            gear[row['name'], row['signature']].add(d)
    for d, row in target.items():
        if row['ai'] and row['role'] == 'monster':
            creatures[semantic_key(row)].add(d)
        elif d in DRUDGE:
            armor[row['name'], row['signature']].add(d)
    mobs, pieces, preferred = {}, {}, {}
    for did, row in source.items():
        if row['ai']:
            group = equipment_group(row, creatures[semantic_key(row)], target, legions, portals)
            if group:
                mobs[did] = group
        elif row['signature']:
            key = row['name'], row['signature']
            if len(armor[key]) == 1:
                pieces[did], = armor[key]
            if len(gear[key]) == 1:
                preferred[did], = gear[key]
    assert len(pieces) == len(DRUDGE)
    return mobs, pieces, preferred


# Some 7230 templates refer to keys absent from stock local_English.
# Only accept one complete native variant. A shared profile or a common
# name key alone must never send the drops to a lookalike in Legions.
def later_only(row, unnamed, old_ids):
    props = row['props']
    name = props.get(0x41000143)
    if not name or not props.get(PROFILE) or row['role'] != 'monster':
        return None
    matches = [d for d, other in unnamed.items()
               if other['role'] == 'monster' and other['ai'] == row['ai']
               and other['props'].get(0x41000143, [None])[0] == name[0]
               and props.keys() == other['props'].keys() and equipment_variant(row, other)]
    if len(matches) == 1 and matches[0] not in old_ids:
        return matches[0]


MINIMUM, MAXIMUM = 0x410002f5, 0x410002f6


def qualified(outcomes):
    return len(outcomes) >= 10 and len({file for file, _ in outcomes}) >= 2


def stock_family(row):
    # Only pool ordinary equipment for matching native profiles with
    # identical quantity bounds, variance and level-relative quality.
    p = row['props']
    fields = [PROFILE, MINIMUM, MAXIMUM, 0x41000275, 0x41000276, 0x410002f9, 0x41000173]
    if not p.get(PROFILE) or not all(k in p for k in fields):
        return None
    return (p[PROFILE], p[MINIMUM], p[MAXIMUM], p[0x41000275] - 10 * p[0x41000173],
            p[0x41000276], p[0x410002f9])


# Extra, independently checked stock gear outside the Legions corpse catalog.
# Do not extend the Legions generator from a 7230-only observation.
STOCK_GEAR = {0x47000f38, 0x47000f27, 0x47003796, 0x47000ff1}


def stock_pairs(source, target, installed, preferred):
    result = dict(preferred)
    for item in STOCK_GEAR:
        row = target[item]
        if row != installed[item] or row['ai']:
            raise ValueError(f'unexpected stock gear {item:08x}')
        # Hook Sword and Tower Shield each have multiple same-name variants.
        # Require the unique matching gameplay base in both directions.
        if item in preferred.values():
            continue
        def matches(rows):
            return [did for did, r in rows.items() if not r['ai'] and
                    (r['name'], r['signature'], r['base']) ==
                    (row['name'], row['signature'], row['base'])]
        if matches(installed) != [item] or matches(target) != [item]:
            raise ValueError(f'ambiguous gameplay class {item:08x}')
        did, = matches(source)
        if result.setdefault(did, item) != item:
            raise ValueError(f'conflicting stock pair {item:08x}')
    return result


def stock_equipment(records, source, target, preferred, supported, out, aliases=None, sparse=()):
    # Retain unknowns as misses for this subset only. Reuse exact
    # independently mapped item pairs. Never use a generic substitution.
    art, tables = {}, []
    families = collections.defaultdict(list)
    for mob, outcomes in records.items():
        family = stock_family(target[mob])
        if family:
            families[family].extend((mob, file, items) for file, items in outcomes
                                    if family[1] <= len(items) <= family[2])
    for mob, outcomes in sorted(records.items()):
        donors = {mob}
        minimum_only = False
        if not qualified(outcomes):
            if mob not in sparse:
                continue
            family = stock_family(target[mob])
            group = families.get(family, [])
            donors = {d for d, _, _ in group}
            outcomes = [(f, items) for _, f, items in group]
            if not qualified(outcomes):
                # No estimate of the full bundle distribution. Sample only
                # the single guaranteed ordinary slot, preserving unknowns as
                # missed tickets. Never promote one observed item to certainty.
                if (not family or family[1] != 1 or len(outcomes) < 2
                        or (len(donors) < 2 and len({f for f, _ in outcomes}) < 2)):
                    print(f'{mob:08x} withheld for insufficient coverage')
                    continue
                minimum_only = True
        pooled = len(donors) > 1
        observations = len(outcomes)
        recordings = len({f for f, _ in outcomes})
        if minimum_only:
            outcomes = [(file, [pick]) for file, items in outcomes for pick in items]
        counts, pairs = collections.Counter(), {}
        for _, items in outcomes:
            picks = []
            trophies = {target[mob]['props'].get(k) for k in range(0x410002fc, 0x41000304, 2)}
            for d, _ in items:
                item = preferred.get(d)
                if item in trophies or ((pooled or minimum_only) and item in DRUDGE):
                    continue
                if item not in supported or item not in target:
                    continue
                old, patched = target[item], source[d]
                if (old['name'] != patched['name'] or old['signature'] != patched['signature']
                        or old['signature'][0] not in ARMOR | {64, 128, 192, 768, 1024}
                        or old['signature'][4] != 4):
                    continue
                pair = (item, d, old['visual'], patched['visual'])
                if pairs.setdefault(item, pair) != pair:
                    raise ValueError(f'ambiguous stock item {item:08x}')
                picks.append(item)
            counts[tuple(sorted(picks))] += 1
        if not pairs or (minimum_only and len(pairs) < 2):
            continue
        for item, pair in pairs.items():
            if art.setdefault(item, pair) != pair:
                raise ValueError(f'ambiguous stock item {item:08x}')
        # Keep the legacy leading Drudge tickets so a seeded Rags draw
        # remains reproducible. Co-drops use the same ticket.
        ordered = sorted(((n, ids) for ids, n in counts.items()),
                         key=lambda row: (not any(d in DRUDGE for d in row[1]), row))
        tables.append(dict(entity=mob, level=target[mob]['props'][0x41000173],
                           aliases=(aliases or {}).get(mob, ()), pooled=pooled,
                           minimum_only=minimum_only, donors=sorted(donors),
                           observations=observations, recordings=recordings, outcomes=ordered))
    def lines(records):
        return ',\n'.join('    ' + json.dumps(r) for r in records)
    out.write_text('{\n  "items": [\n' + lines(sorted(art.values()))
                   + '\n  ],\n  "tables": [\n' + lines(tables) + '\n  ]\n}\n',
                   encoding='utf8', newline='\n')
    print(len(tables), '7230 tables', len(art), 'exact equipment templates')


def recover(audit, icefire, legions, stock, output):
    records = json.loads((audit/'summary.json').read_bytes())
    assert len({r['sha256'] for r in records}) == len(records)
    tasks = [(audit, r) for r in sorted(records, key=lambda r: -Path(r['path']).stat().st_size)]
    seen, conflicts, minor = {}, set(), collections.Counter()
    extra = {}
    _, local, source = templates(icefire)
    with ProcessPoolExecutor(4) as pool:
        for key, rows, attempts in pool.map(scan, tasks):
            minor.update(attempts)
            for body, actor, name, visual, items, unpaired in rows:
                if actor is not None:
                    actor = verified_actor(actor, source)
                    if actor is None:
                        continue
                observation = (actor, name, visual, sorted(items))
                if unpaired:
                    if extra.setdefault(body, (key, observation))[1] != observation:
                        extra[body] = (None, None)
                    continue
                if seen.setdefault(body, (key, observation))[1] != observation:
                    conflicts.add(body)
    print('Minor requests', {hex(k): n for k, n in sorted(minor.items())})
    unnamed = {}
    new, _, target = templates(stock, unnamed_monsters=unnamed)
    old, _, installed = templates(legions)
    mobs, drudge, preferred = mapping(source, target, installed, (new.portal, old.portal))
    # Limit exact picks to the same validated item catalog loaded by Legions.
    catalog = Path(__file__).resolve().parents[1] / 'content' / 'loot-items.tsv'
    supported = {int(row.split()[0], 16) for row in catalog.read_text(encoding='utf8').splitlines()
                 if row.startswith('47')}
    counts = collections.defaultdict(collections.Counter)
    files = collections.defaultdict(set)
    incidence = collections.defaultdict(collections.Counter)
    sample = collections.Counter()
    old_ids = {d for d, *_ in old.portal.entries() if d >> 24 == 0x47}
    later, aliases = {}, {}
    stock_rows = collections.defaultdict(list)
    withheld = collections.Counter()
    for body, (file, (actor, name, visual, items)) in seen.items():
        row = source.get(actor)
        if body in conflicts or not row or row['name'] != localized_name(local, name) or row['visual'] != visual:
            continue
        mob = mobs.get(actor)
        if mob is None:
            if actor not in later:
                later[actor] = later_only(row, unnamed, old_ids)
            if later[actor] is None:
                withheld[actor] += 1
                continue
        else:
            aliases[mob[0]] = mob[1:]
        # Never substitute a generic equipment slot for a trophy. An exact
        # non-gear observation still goes through the normal area, species
        # and native trophy checks in the destination catalog.
        trophies = {row['props'].get(k) for k in range(0x410002fc, 0x41000304, 2)}
        stock_id = mob[0] if mob else later[actor]
        stock_rows[stock_id].append((file, [(d, e) for d, e in items if d not in trophies]))
        slots = []
        has_enchantment = False
        for d, enchanted in items:
            sig = source.get(d, {}).get('signature')
            if not sig or sig[4] != 4:
                continue
            mask = sig[0]
            if mask is None:
                # This is evidence of occurrence, not authorization to drop
                # a quest item. The runtime checks creature/area and trophies.
                if preferred.get(d) in supported:
                    slots.append((0, preferred[d]))
                continue
            if d in trophies:
                continue
            if mask in ARMOR and sig[3] == mask:
                incidence[mask][enchanted] += 1
                has_enchantment |= enchanted
            elif mask not in (64, 192, 128, 768, 1024):
                continue
            # A shield or jewelry slot must have an exact supported template.
            # Keep the mask alone for ambiguous ordinary armor and weapons.
            exact = drudge.get(d) or (preferred.get(d) if preferred.get(d) in supported else None)
            if exact or mask in ARMOR or mask in (64, 192):
                slots.append((mask, exact or 0))
        # 'other' records a complete nonempty list without a usable pick.
        pattern = ','.join(f'{s:x}:{d:08x}' if d else f'{s:x}' for s, d in sorted(slots)) or ('other' if items else 'empty')
        if mob is not None:
            files[mob].add(file)
            counts[mob][pattern] += 1
        sample['kills'] += 1
        sample['empty'] += not items
        sample['with_enchanted_armor'] += has_enchantment
        sample['with_armor'] += any(s in ARMOR for s, _ in slots)
    if not counts or not incidence:
        raise SystemExit('No matched kill and armor observations')
    output.mkdir(exist_ok=True)
    print(len(records), 'files', len(seen), 'first opens', len(conflicts), 'conflicts', sample)
    selected = {m: t for m, t in counts.items() if sum(t.values()) >= 10 and len(files[m]) >= 2}
    if not selected:
        raise SystemExit('No repeat observations')
    print('7230 only', len(set(later.values()) - {None}), 'definitions',
          sum(len(stock_rows[m]) for m in set(later.values()) if m), 'kills')
    # Keep qualified species on the stricter death-linked observations.
    # The additional opens can support sparse stock-only creatures, but
    # never change the shared Legions tables or enchantment incidence.
    sparse = {d for d in later.values() if d and not qualified(stock_rows[d])}
    by_name = collections.defaultdict(list)
    for actor, row in source.items():
        if row['role'] == 'monster':
            by_name[row['name'], row['visual']].append(actor)
    additions = collections.Counter()
    for body, (file, observed) in extra.items():
        if body in seen or observed is None:
            continue
        actor, name, visual, items = observed
        matches = by_name[localized_name(local, name), visual]
        if len(matches) != 1 or actor not in (None, matches[0]):
            continue
        mob = later.get(matches[0])
        if mob not in sparse:
            continue
        props = source[matches[0]]['props']
        trophies = {props.get(k) for k in range(0x410002fc, 0x41000304, 2)}
        ordinary = [(d, e) for d, e in items if d not in trophies]
        if not props.get(MINIMUM, 0) <= len(ordinary) <= props.get(MAXIMUM, 32):
            continue
        stock_rows[mob].append((file, ordinary))
        additions[mob] += 1
    print('Additional complete opens without a death event', sum(additions.values()))
    stock_equipment(stock_rows, source, target | unnamed,
                    stock_pairs(source, target, installed, preferred), supported | set(DRUDGE) | STOCK_GEAR,
                    output/'kill-equipment-7230.json', aliases, sparse)
    print('Withheld by patched ID', {f'{d:08x}': n for d, n in sorted(withheld.items())})
    print(len(selected), 'groups', sum(map(len, selected)), 'definitions',
          sum(sum(t.values()) for t in selected.values()), 'kills')
    with (output/'kill-equipment.tsv').open('w', newline='\n') as out:
        for mob, table in sorted(selected.items()):
            for pattern, n in sorted(table.items()):
                print(','.join(f'{d:08x}' for d in mob), n, pattern, sep='\t', file=out)
    with (output/'kill-enchantments.tsv').open('w', newline='\n') as out:
        for mask, table in sorted(incidence.items()):
            print(mask, table[True], sum(table.values()), sep='\t', file=out)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ('audit','icefire','legions','stock','output'):
        parser.add_argument(key, type=Path)
    recover(**vars(parser.parse_args()))
