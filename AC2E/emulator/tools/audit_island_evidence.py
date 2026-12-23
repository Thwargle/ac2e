"""Correlate island travel, Minor results and effect references per recording.

Pass the loot-audit-v2 summary.json produced from the shutdown corpus. This
reads only local captures. Never carry a player's IIDs or effect handles from
one recording to another. A handle reference alone doesn't imply priority.
"""
import argparse
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from functools import partial
import hashlib
import json
import math
from statistics import median
from pathlib import Path
import struct

from recover_kill_loot import MINOR, reassemble

# Burning and Insulting effects in stock and patched DATs. These are
# effect DIDs (70), distinct from the skills (6f) that can apply effects.
DAMAGE = {0x700026ea, 0x70002718, 0x70002142, 0x70002160}


def modifier_candidates(directory):
    """Find graphs sharing a category and stat with any supported compound."""
    from dat_probe import Archive
    from import_skill_effects import objects, struct_fields

    spells = json.loads((Path(__file__).resolve().parents[1]/'content/armor-skills.json').read_bytes())
    keys = {(s['category'], row[0]) for s in spells.values() for row in s['modifiers']}
    tags = {struct.pack('<I', category) for category, _ in keys}
    ids = {}
    dat = Archive(directory / 'portal.dat')
    try:
        for did, *_ in dat.entries():
            if did >> 24 not in (0x6f, 0x70):
                continue
            blob = dat.read(did)
            if not any(tag in blob for tag in tags):
                continue
            try:
                raw, nodes = objects(blob)
                parent = struct_fields(raw, nodes[0][1])
            except ValueError:
                continue
            if len(parent) <= 34:
                continue
            category = parent[34]
            # Equilibrium stores its component curves on two child graphs.
            graphs = [(raw, nodes)]
            if did in (0x6f004394, 0x6f002785) and category == 2502:
                graphs.extend(objects(dat.read(v)) for v in raw if v >> 24 == 0x6f and v != did)
            for words, graph in graphs:
                for _, off in graph:
                    if off + 43 > len(words) or words[off+2] & 65535 or words[off+3] != 39:
                        continue
                    ref = struct_fields(words, off)[30]
                    if ref < len(graph):
                        index = graph[ref][1] + 4
                        if index < len(words) and (category, words[index]) in keys:
                            ids.setdefault(did, set()).add((category, words[index]))
    finally:
        dat.file.close()
    return ids


def story(w):
    """PhysicsStory and StoryHookData, using the native bit order (ac2-net)."""
    mask = w[4]
    i = 5 + (2 if mask & 2 else 0)
    if mask & 4:
        behavior = w[i]
        i += 1 + (behavior & 0x101017).bit_count()
        if behavior & 0x2000:
            i += 2
        if behavior & 0x200000:
            i += 3
        if behavior & 0x10000:
            i += 3 + 2*(w[i+2] & 0xffffff)
        if behavior & 0x4000:
            i += 3
        i += (behavior & 0xce8fe8).bit_count()
    i += int(bool(mask & 8))
    skill = w[i] if mask & 16 else 0
    i += int(bool(mask & 16))
    count = w[i]
    i += 1
    hooks = []
    for _ in range(count):
        bits = w[i]
        i += 1 + (2 if bits & 0x100 else 0)
        weapon = None
        if bits & 0x20:
            weapon = w[i:i+2]
            i += 2
        i += (bits & 0x280).bit_count()
        index = w[i] if bits & 0x400 else None
        i += (bits & 0x7c00).bit_count()
        if bits & 15 == 1:
            hooks.append((index,weapon))
    if i != len(w):
        raise ValueError('unrecognized story layout')
    return skill, hooks


def timing_report(recordings):
    """Collapse byte-identical stories, including overlapping capture files.

    Actors are grouped within a recording only. Use the local median to
    reduce the influence of different permanent equipment and stat bonuses.
    Report tails as well as the center, without fitting temporary effects.
    """
    seen, normalized, gaps = set(), [], [[], []]
    groups = 0
    periods = {s: [] for s in (0x330, 0x331, 0x332)}
    for actors in recordings:
        for swings in actors.values():
            unique, positions = [], set()
            for i, (digest, _, rate, _) in enumerate(swings):
                if digest not in seen:
                    seen.add(digest)
                    positions.add(i)
                    unique.append(rate)
            if len(unique) < 100:
                continue
            groups += 1
            base = median(unique)
            normalized.extend(r / base for r in unique)
            # Use only adjacent observations whose first story was counted
            # here. Never measure across a deleted duplicate or a file edge.
            for i, ((_, t, r, skill), (_, end, _, _)) in enumerate(zip(swings, swings[1:])):
                if i in positions and 0 < end - t <= 4:
                    gaps[int(r >= base)].append(end - t)
                    periods[skill].append((end - t) * r)
    for skill, values in periods.items():
        if values:
            print(f'auto {skill:x} rate times gap <=4s: {len(values)} median {median(values):.4f}s')
    print('unique auto stories', len(seen), 'normalized sample', len(normalized), 'groups', groups)
    if normalized:
        normalized.sort()
        for q in (.005, .25, .5, .75, .995):
            print(f'auto relative rate p{100*q:g}: {normalized[int(q*(len(normalized)-1))]:.5f}')
    for key, values in zip(('below median', 'at or above median'), gaps):
        if values:
            print(f'auto gap <=4s {key}: {len(values)} median {median(values):.4f}s')


def registry_effects(data, replays=None):
    """Decode the login EffectRegistry, including shared singleton refs.

    These packets use native reference values (5), packed heaps and hashes.
    Validate the record map against the handle stored in each record. An
    unknown layout contributes no evidence, even if it contains a known DID.
    """
    words = struct.unpack_from(f'<{len(data)//4}I', data)
    root = words.index(0x014f0000)
    if words[root-2:root+2] != (0x44000100, 0, 0x014f0000, 14):
        raise ValueError('registry root')
    start = root - 2
    headers = [i for i in range(0, start-1) if words[i] == 5 and words[i+1] == start-i-2]
    if len(headers) != 1:
        raise ValueError('registry reference header')
    table = words[headers[0]+2:start]
    identities = []
    objects = {}
    pos = start
    for ref in table:
        if words[pos] == 0x64000100:
            objects[ref] = words[pos+1]
            pos += 2
            continue
        if words[pos:pos+2] != (0x44000100, 0):
            raise ValueError('registry entry')
        kind, size = words[pos+2:pos+4]
        pos += 4
        if kind in (0x014e0000, 0x014f0000):
            if size != (26 if kind == 0x014e0000 else 14):
                raise ValueError('effect slots')
            if kind == 0x014e0000:
                identities.extend(pos + offset for offset in (4, 15, 18))
            objects[ref] = words[pos:pos+size]
            pos += size + (size+3)//4
        elif kind in (0xffff0001, 0xffff0011, 0xffff0003, 0xffff0006):
            count = size & 0xffffff
            end = pos + count * (1 if kind == 0xffff0006 else 2)
            if words[end]:
                raise ValueError('registry native tail')
            if kind in (0xffff0001, 0xffff0011):
                objects[ref] = dict(zip(words[pos:end:2], words[pos+1:end:2]))
            pos = end + 1
        else:
            raise ValueError(f'registry package {kind:x}')
    registry = objects[table[0]]
    def lookup(ref):
        return {} if ref == 0xffffffff else objects[ref]
    ids, by_category = lookup(registry[4]), lookup(registry[11])
    if not isinstance(ids, dict) or not isinstance(by_category, dict):
        raise ValueError('missing registry hashes')
    effects, records = {}, {}
    for handle, ref in ids.items():
        record = objects[ref]
        if len(record) != 26 or handle != record[23]:
            raise ValueError('registry handle')
        did = objects[record[14]]
        if not isinstance(did, int):
            raise ValueError('registry singleton')
        effects[handle] = did
        records[handle] = record
    if replays is not None:
        # Isolate argument 6. Exclude character, caster and item identities,
        # keeping graph references and per-registry handles for the decoder.
        first = headers[0]
        graph = bytearray(data[first*4:pos*4])
        for offset in identities:
            struct.pack_into('<Q', graph, (offset-first)*4, 0)
        visible = [[handle, effects[handle], category, records[handle][20]]
                   for category, handle in by_category.items()]
        replays.append({'graph': list(graph), 'visible': sorted(visible)})
    return effects, by_category, records


# Icefire skill 67 and 280 grant distinct category-23 effects. Count
# overlapping ADD lifetimes only when BOTH matched removes are within a
# second of their respective 180 s expirations. This tests coexistence, not
# which effect modified the stat. Reset handles at every new owner registry.
# Only compare 2017 effects whose skill paths were resolved in the patched
# client. Reusing the same numeric IDs for a different release is unsafe.
VIGOR = {0x6f0010f2, 0x6f00114d}
TIMED_2017 = {
    int(row.split()[3], 16)
    for row in (Path(__file__).resolve().parents[1]/'content/buff-priority.tsv').read_text().splitlines()
    if row and not row.startswith('#')
}


def aura_paths():
    content = Path(__file__).resolve().parents[1]/'content'
    def rows(name):
        for line in (content/name).read_text().splitlines():
            if line and not line.startswith('#'):
                yield line.split()
    aliases = {int(d, 16): int(p, 16) for d, _, _, p in rows('buff-priority.tsv')}
    return {int(parent, 16): (int(source, 16), {aliases[int(x, 16)] for x in children})
            for _, _, _, source, parent, *children in rows('buff-auras.tsv')}


AURAS = aura_paths()


def buff_overlaps(events):
    live, recent = {}, []
    pairs = Counter()
    for time, handle, grant in events:
        if handle is None:
            live.clear()
            recent.clear()
        elif grant is not None:
            live[handle] = (time, *grant)
        elif handle in live:
            start, effect, caster, rank, cast, item, flags = live.pop(handle)
            if abs(time - start - 180) <= 1:
                recent = [row for row in recent if row[1] > time - 181]
                for other, end, peer, source, level, first_cast, first_item, first_handle, first_flags in recent:
                    if min(time, end) - max(start, other) <= 1:
                        continue
                    if effect != peer:
                        if effect in VIGOR and peer in VIGOR:
                            pairs['2017 overlapping vigor pairs with independent expirations'] += 1
                        continue
                    if source and caster and source != caster and effect in VIGOR:
                        label = 'equal ranks' if level == rank else 'different ranks'
                        pairs[f'2017 same vigor effect, distinct casters, {label}'] += 1
                    if not source or source != caster:
                        continue
                    if effect in VIGOR:
                        pairs['2017 same vigor effect and caster'] += 1
                    # Separate recasts from duplicate delivery, item effects
                    # and handle reuse. Compare server and capture time deltas.
                    if (handle != first_handle and cast != first_cast and rank == level
                            and not item and not first_item
                            and abs((cast - first_cast) - (start - other)) <= 1):
                        pairs['2017 verified same-caster 180s recasts'] += 1
                        pairs[f'2017 recast pairs for {effect:08x}'] += 1
                        pairs[f'2017 recast flags {first_flags:x} to {flags:x}'] += 1
                        if 120 <= abs(cast - first_cast) < 130:
                            pairs['2017 recasts 120 to under 130 seconds apart'] += 1
                        if effect in VIGOR:
                            pairs['2017 verified same-caster vigor recasts'] += 1
                recent.append((start, time, effect, caster, rank, cast, item, handle, flags))
    return pairs


def charge_suffixes(panel):
    """Only count unambiguous, repeated suffix references per spellcraft row."""
    if len(panel) % 4:
        return ()
    words = struct.unpack(f'<{len(panel)//4}I', panel)
    markers = [i for i, v in enumerate(words) if v == 0x414c08b6]
    suffixes = []
    for i, stop in zip(markers, markers[1:] + [len(words)]):
        refs = [v for v in words[i:min(i+26, stop)] if v >> 24 == 0x25 and v != 0x25000011]
        if len(refs) != 2 or refs[0] != refs[1]:
            return ()
        suffixes.append(refs[0])
    return tuple(suffixes)


def inspect(record, candidates=(), profiles=(), replay=False):
    replays = [] if replay else None
    raw = Path(record['path']).read_bytes()
    if hashlib.sha256(raw).hexdigest() != record['sha256']:
        raise ValueError(f"Capture changed: {record['path']}")
    counts = Counter()
    era = '2017' if Path(record['path']).name.startswith('pkt_2017-') else 'other'
    buffs, suffixes, children = {}, {}, {}
    pending_minor = None
    active, panels, exit_ids = {}, {}, set()
    summit_ids, minor_inputs, max_markers = set(), [], {}
    previous_auto, swings, requests = {}, {}, set()
    additions, unmatched = {}, Counter()
    for msg in reassemble(raw, Counter(), track_streams=True):
        data = msg.data
        if len(data) < 8:
            continue
        op, fn = struct.unpack_from('<II', data)
        if (op, fn) == (0x10066, 0x82120027):
            buffs.setdefault(msg.stream, []).append((msg.time, None, None))
            children.pop(msg.stream, None)
            suffixes.clear()
            pending_minor = None
            counts['login profiles'] += 1
            active.clear()
            try:
                active, selected, records = registry_effects(data, replays)
            except (ValueError, KeyError, IndexError, TypeError) as exc:
                counts[f'unresolved registry {exc if isinstance(exc, ValueError) else type(exc).__name__}'] += 1
                continue
            counts['empty registries'] += int(not active)
            for handle in active.keys() - set(selected.values()):
                did = active[handle]
                peers = [(key, h) for key, h in selected.items() if active.get(h) == did]
                if len(peers) != 1:
                    counts['unindexed records without one indexed peer'] += 1
                    continue
                category, peer = peers[0]
                a, b = records[peer], records[handle]
                rank = lambda slots: struct.unpack('<f', struct.pack('<I', slots[8]))[0]
                cast = lambda slots: struct.unpack('<d', struct.pack('<II', *slots[2:4]))[0]
                if a[20] == b[20] == 0xc1 and rank(a) == rank(b):
                    sources = 'distinct items' if a[18:20] != b[18:20] else 'same item'
                    stamp = 'newer' if cast(a) > cast(b) else 'other'
                    counts[f'{era} equipment equal rank {sources} selected {stamp}'] += 1
                group = f'{era} shared effect {did:x} key {category}'
                age = 'same' if cast(a) == cast(b) else 'older' if cast(a) < cast(b) else 'newer'
                counts[f'{group} indexed/other flags {a[20]:x}/{b[20]:x} ranks {rank(a):g}/{rank(b):g} indexed {age}'] += 1
            counts['login effects'] += len(active)
            counts['login category entries'] += len(selected)
            counts['missing category handles'] += sum(h not in active for h in selected.values())
            for profile, effects in enumerate(profiles):
                matches = Counter()
                for handle, effect in active.items():
                    for category, stat in effects.get(effect, ()):
                        label = f'{era} profile {profile}'
                        matches[category, stat] += 1
                        counts[f'{label} login modifier stat matches'] += 1
                        if selected.get(category) == handle:
                            counts[f'{label} login matches indexed by category'] += 1
                        if matches[category, stat] > 1:
                            counts[f'{label} login overlaps {category}/{stat:x}'] += 1
        if op == 0x100a8:
            try:
                if len(data) % 4:
                    raise ValueError('unaligned story')
                w = struct.unpack_from(f'<{len(data)//4}I',data)
                skill, contacts = story(w)
            except (IndexError,ValueError):
                counts['unresolved stories'] += 1
                continue
            counts['decoded stories'] += 1
            if contacts:
                counts['damage stories'] += 1
                if skill in (0x2db,0x2e3,0x2de,0x2d9,0x330,0x331,0x332,0x57a,0x57b,0x57c):
                    counts[f'Zealot skill {skill:x} hooks {len(contacts)}'] += 1
                    counts[f'Zealot {skill:x} story {w[4]:x} behavior {(w[8] if w[4]&6 == 6 and w[7]&1 else 0):x}'] += 1
                    if 0x330 <= skill <= 0x332:
                        counts[f'auto damage ordinals {tuple(idx or 0 for idx,_ in contacts)}'] += 1
                        if w[4] == 0x36:
                            counts[f'auto behavior flags {w[7]:x}'] += 1
                            if w[7] & 4:
                                # BehaviorParams::time_scale follows the optional behavior, before mode.
                                start = (8 + int(bool(w[7] & 1))) * 4
                                rate, = struct.unpack_from('<f', data, start)
                                if not math.isfinite(rate) or rate <= 0:
                                    raise ValueError('invalid behavior time scale')
                                swings.setdefault(w[1:3], []).append((hashlib.sha256(data).digest(), msg.time, rate, skill))
                                band = 'faster' if rate > 1 else 'slower' if rate < 1 else 'unity'
                                counts[f'auto explicit time scale {band}'] += 1
                        owner = w[1:3]
                        if owner in previous_auto:
                            counts[f'auto {previous_auto[owner]:x} to {skill:x}'] += 1
                        previous_auto[owner] = skill
                counts['damage hooks with weapon'] += sum(weapon is not None for _,weapon in contacts)
        # Check other message families too. Object stamps can happen to
        # equal a cell ID, so keep byte offsets for manual classification.
        if b'\x01\xf1\x0b' in data:
            for j in range(0,len(data)-3,4):
                if 0x0bf10100 <= int.from_bytes(data[j:j+4],'little') <= 0x0bf10120:
                    counts[f'room-like word in {op:x} at offset {j}'] += 1
        if (op, fn) == (0x10066, 0x82080017):
            counts[f'effect add bytes {len(data)}'] += 1
        if (op, fn) == (0x10066, 0x82130024) and len(data) >= 84:
            quest, status = struct.unpack_from('<I28xI',data,44)
            if quest in (0x800000c8, 0x800000c9, 0x8000037b, 0x8000035e, 0x8000038e, 0x8000038f):
                counts[f'quest {quest:08x} status {status:08x}'] += 1
        if op == 0x10058 and len(data) >= 108:
            ident = data[4:12]
            if pending_minor is not None:
                pending_minor[2].append((msg.stream, data))
            exit_ids.discard(ident)
            summit_ids.discard(ident)
            visual, cell, template = struct.unpack_from('<I28xI44xI', data, 16)
            if (visual,cell,template) == (0x1f00089b,0xde95001d,0x47001176):
                counts['summit Door creates'] += 1
                summit_ids.add(ident)
            if cell >> 16 in (0xbf0,0xbf1):
                counts['possible lighthouse interior creates'] += 1
            if struct.unpack_from('<II', data, 100) == (0x6d3a5847, 0x25001b44):
                counts['exit creates'] += 1
                exit_ids.add(ident)
        elif op == 0x10086 and len(data) >= 40 and struct.unpack_from('<I',data,24)[0] >> 16 in (0xbf0,0xbf1):
            counts['possible lighthouse interior movements'] += 1
        elif (op, fn) == (0x10053, 0x82160016) and data[52:60] in summit_ids:
            counts['summit Door uses'] += 1
        elif (op, fn) == (0x10053, 0x82160016) and data[52:60] in exit_ids:
            counts['exit uses'] += 1
        elif (op, fn) == (0x10066, 0x820a0009):
            ident = data[44:52]
            panels[ident] = data.count(struct.pack('<I', 0x414c08b6))
            if panels[ident]:
                suffixes[ident] = (msg.stream, charge_suffixes(data))
            else:
                suffixes.pop(ident, None)
            max_markers[ident] = max(max_markers.get(ident, 0), panels[ident])
        elif (op, fn) in ((0x10053, 0x82060012), (0x10066, 0x8206001c)):
            recipe, = struct.unpack_from('<I', data, len(data)-4)
            # Flag possible alternate layouts separately, without interpreting
            # unrelated numeric references as confirmed extraction attempts.
            words = struct.unpack_from(f'<{len(data)//4}I', data)
            if any(v >> 24 == 0x6f and v & 65535 in MINOR for v in words[:-1]):
                counts['crafts with non-final Minor recipe candidates'] += 1
            if op == 0x10053 and recipe >> 24 == 0x6f:
                # The first slot is the extraction input for Minor. This wider
                # check does not classify arbitrary recipes as extractions.
                markers = panels.get(data[56:64], 0)
                if markers > 1:
                    counts['all crafts with multiple first-slot markers'] += 1
                    counts[f'{era} multiple-marker recipe {recipe:08x}'] += 1
                if recipe in (0x6f00603f, 0x6f0020c8):
                    counts[f'{era} Tachi numeric recipe matches'] += 1
            if recipe >> 24 == 0x6f and recipe & 65535 in MINOR:
                if op == 0x10053:
                    counts['Minor requests'] += 1
                    requests.add(hashlib.sha256(data).digest())
                    minor_inputs.append(data[56:64])
                    stream, charges = suffixes.get(data[56:64], (None, ()))
                    pending_minor = (recipe, charges, [], stream)
                    count = panels.get(data[56:64])
                    counts[f'Minor inputs with {count} Examine markers'] += 1
                else:
                    counts['Minor replies'] += 1
                    if pending_minor and pending_minor[0] == recipe and len(data) >= 28:
                        _, charges, candidates_seen, stream = pending_minor
                        outputs = [raw for source, raw in candidates_seen if source == msg.stream]
                        if stream != msg.stream:
                            counts['Minor unresolved cross-stream panel'] += 1
                            charges = ()
                        status, = struct.unpack_from('<I', data, 24)
                        counts[f'Minor resolved charges {len(charges)} status {status}'] += 1
                        # A successful, single distinct output must identify
                        # just one input suffix. Positions refer to Examine
                        # display order, not inferred internal server slots.
                        if not status and len(outputs) == 1 and charges:
                            words = struct.unpack_from(f'<{len(outputs[0])//4}I', outputs[0])
                            matches = [i for i, code in enumerate(charges) if code in words]
                            if len(matches) == 1:
                                if len(charges) == 2:
                                    counts[f'Minor matched pair selection {matches[0]}'] += 1
                                elif len(charges) == 1:
                                    counts['Minor single suffix matches on same stream'] += 1
                    pending_minor = None
        elif (op, fn) == (0x10066, 0x82080017) and len(data) == 192:
            effect, _, handle = struct.unpack_from('<3I', data, 180)
            if effect in candidates:
                # DIDs get reused across releases. A match is only a lead.
                counts[f'{era} numeric damage match {effect:08x}'] += 1
            if effect in DAMAGE:
                counts['damage adds'] += 1
                # Only an upper bound. A second handle could belong to a
                # different target or be removed by a missing update.
                if any(e in DAMAGE and h != handle for h, e in active.items()):
                    counts['potential damage overlaps'] += 1
            if era == '2017':
                # 1485732337: children are allocated after the parent handle
                # but arrive before it. Match actual source, rank and time.
                key = data[52:68], data[76:80]
                flags, = struct.unpack_from('<I', data, 124)
                if (flags == 0xc52 and data[60:68] == data[104:112]
                        and struct.unpack_from('<f', data, 68)[0] == 180.0):
                    children.setdefault(msg.stream, {}).setdefault(key, {})[handle] = effect
                if effect in AURAS:
                    counts['2017 known aura parent adds'] += 1
                    source, targets = AURAS[effect]
                    grants = children.get(msg.stream, {}).pop(key, {})
                    if (flags == 0x251 and struct.unpack_from('<I', data, 68)[0] == 0x7f7fffff
                            and struct.unpack_from('<I', data, 112)[0] == source
                            and struct.unpack_from('<II', data, 136) == (handle, 33)
                            and set(grants.values()) == targets
                            and set(grants) == set(range(handle+1, handle+1+len(targets)))):
                        counts['2017 matched aura parents with preceding hidden children'] += 1
            if era == '2017' and effect in TIMED_2017:
                if struct.unpack_from('<f', data, 68)[0] == 180.0:
                    caster, = struct.unpack_from('<Q', data, 60)
                    rank, = struct.unpack_from('<f', data, 76)
                    cast, = struct.unpack_from('<d', data, 52)
                    item, = struct.unpack_from('<Q', data, 116)
                    flags, = struct.unpack_from('<I', data, 124)
                    record_handle, = struct.unpack_from('<I', data, 136)
                    if handle == record_handle and math.isfinite(cast) and math.isfinite(rank):
                        grant = (effect, caster, rank, cast, item, flags)
                        buffs.setdefault(msg.stream, []).append((msg.time, handle, grant))
            additions.setdefault(handle, set()).add(effect)
            active[handle] = effect
            counts['effect adds'] += 1
        elif (op, fn) == (0x10066, 0x82080016) and len(data) == 20:
            handle, = struct.unpack_from('<I', data, 16)
            active.pop(handle, None)
            if era == '2017':
                buffs.setdefault(msg.stream, []).append((msg.time, handle, None))
        elif (op, fn) == (0x10066, 0x8208002e):
            # One or two handles followed by a zero. Do not interpret the
            # order as a winner or assume handles absent from the capture.
            if len(data) < 44 or len(data) % 4:
                counts['other reference layouts'] += 1
                continue
            words = struct.unpack('<%dI' % (len(data)//4), data)
            if words[8] != 0xffff000a or words[9] != len(words)-11 or words[-1]:
                counts['other reference layouts'] += 1
                continue
            counts['reference messages'] += 1
            # Require two different handles in one notice, with a common
            # category/stat in ONE profile. Cross-version DID reuse is common.
            matched = set()
            for handle in set(words[10:-1]):
                effect = active.get(handle)
                for profile, effects in enumerate(profiles):
                    for category, stat in effects.get(effect, ()):
                        key = (profile, category, stat)
                        if key in matched:
                            counts[f'{era} profile {profile} co-references {category}/{stat:x}'] += 1
                        matched.add(key)
            if matched:
                counts['supported modifier reference messages'] += 1
            for handle in words[10:-1]:
                counts['handles'] += 1
                if handle in active:
                    counts['resolved'] += 1
                    if active[handle] in candidates:
                        counts['category 5007 numeric references'] += 1
                    if active[handle] in DAMAGE:
                        counts['damage candidates'] += 1
                else:
                    unmatched[handle] += 1
    # A delayed addition cannot prove priority. Check whether even allowing
    # retired, recycled and out-of-order handles could yield a candidate.
    for handle, n in unmatched.items():
        effects = additions.get(handle, set())
        if effects:
            counts['unmatched with addition elsewhere in recording'] += n
        if any(e in profile for e in effects for profile in profiles):
            counts['unmatched with possible modifier addition'] += n
    counts['distinct Minor input IIDs within recordings'] += len(set(minor_inputs))
    # Upper bound only. Another Examine might be late or for a recycled IID.
    for iid in minor_inputs:
        counts[f'Minor input max markers {max_markers.get(iid, 0)} across recording'] += 1
    # A recording can contain several simultaneous player connections.
    for events in buffs.values():
        counts.update(buff_overlaps(events))
    if counts['2017 verified same-caster vigor recasts']:
        counts['2017 recordings with same-caster vigor recasts'] += 1
    if counts['2017 verified same-caster 180s recasts']:
        counts['2017 recordings with same-caster 180s recasts'] += 1
    return counts, swings, requests, replays


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('index', type=Path)
    parser.add_argument('--workers', type=int, default=4)
    parser.add_argument('--effect-replay', type=Path, help='Write isolated login registries for AC2_EFFECT_REPLAY')
    parser.add_argument('--damage-data', nargs='+', type=Path, metavar='DAT_DIRECTORY')
    args = parser.parse_args()
    candidates = set()
    profiles = []
    for directory in args.damage_data or []:
        modifiers = modifier_candidates(directory)
        ids = {did for did, keys in modifiers.items() if (5007, 0x40127) in keys}
        print('profile', len(profiles), directory.name, len(modifiers), 'modifier graphs,', len(ids), 'category 5007 damage records')
        profiles.append(modifiers)
        candidates.update(ids)
    records = json.loads(args.index.read_bytes())
    records.sort(key=lambda r: -Path(r['path']).stat().st_size)
    total = Counter()
    timings, requests = [], set()
    replays = []
    scan = partial(inspect, candidates=candidates, profiles=profiles, replay=bool(args.effect_replay))
    with ProcessPoolExecutor(args.workers) as pool:
        for counts, swings, inputs, snapshots in pool.map(scan, records):
            if snapshots:
                replays.extend(snapshots)
            total.update(counts)
            timings.append(swings)
            requests.update(inputs)
    if args.effect_replay:
        if (not replays or len(replays) != total['login profiles']
                or total['unindexed records without one indexed peer'] or total['missing category handles']):
            raise ValueError('Cannot build a complete indexed login replay from this corpus')
        args.effect_replay.write_text(json.dumps(replays, separators=(',', ':')), encoding='utf8')
    for pos in (0, 1):
        total.setdefault(f'Minor matched pair selection {pos}', 0)
    total.setdefault('crafts with non-final Minor recipe candidates', 0)
    total['byte-distinct Minor requests'] = len(requests)
    timing_report(timings)
    print(len(records), 'verified recordings')
    if args.damage_data:
        total.setdefault('category 5007 numeric references', 0)
    total.setdefault('all crafts with multiple first-slot markers', 0)
    total.setdefault('2017 Tachi numeric recipe matches', 0)
    for label in ('unresolved stories', 'damage hooks with weapon',
                  'unmatched with addition elsewhere in recording', 'unmatched with possible modifier addition',
                  'summit Door creates', 'summit Door uses', 'possible lighthouse interior creates',
                  'possible lighthouse interior movements', 'supported modifier reference messages',
                  'exit uses', 'damage candidates', 'damage adds', 'potential damage overlaps', 'other reference layouts'):
        total.setdefault(label, 0)
    for label, count in sorted(total.items()):
        print(f'{label}: {count}')


if __name__ == '__main__':
    main()
