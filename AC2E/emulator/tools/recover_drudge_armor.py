"""Recover Drudge armor from complete, deduplicated corpse observations.
Usage: python .../recover_drudge_armor.py <loot-audit-v2> <patched-client> <stock-7230>
"""
import collections
import json
import sys
from pathlib import Path
from import_loot_tables import templates, semantic_key, localized_name

def recover(audit, patched, stock):
    _, local, source = templates(patched)
    _, _, target = templates(stock)
    by_identity = collections.defaultdict(set)
    for d, row in target.items():
        if row['ai']:
            by_identity[semantic_key(row)].add(d)
    monsters = collections.defaultdict(set)
    armor = {}
    for d,row in source.items():
        if row['ai']:
            monsters[row['name'],row['visual']].update(by_identity[semantic_key(row)])
        elif row['signature']:
            for k in range(0x47003dfe,0x47003e0a):
                if (row['name'],row['signature'])==(target[k]['name'],target[k]['signature']):
                    armor[d]=k
    assert len(armor)==12,armor
    seen=set()
    counts=collections.defaultdict(collections.Counter)
    for fp in sorted(audit.glob('*.json')):
        if len(fp.stem)!=64:
            continue
        raw=json.loads(fp.read_bytes())['objects']
        corpses={o['source_iid']:o for o in raw if o['corpse']}
        stacks=collections.defaultdict(dict)
        for o in raw:
            if o['container'] in corpses:
                stacks[o['container']][o['source_iid']]=o
        for key,bag in stacks.items():
            corpse=corpses[key]
            names=(corpse.get('name') or {}).get('children',[])
            if len(names)!=1:
                continue
            ids=monsters[localized_name(local,names[0]),corpse['visual']]
            if len(ids)!=1:
                continue
            signature=(corpse['message_sha256'],tuple(sorted(o['message_sha256'] for o in bag.values())))
            if signature in seen:
                continue
            seen.add(signature)
            items=[armor[o['entity']] for o in bag.values() if o['entity'] in armor]
            assert len(items)<=1
            counts[next(iter(ids))][items[0] if items else 0]+=1
    for creature,table in sorted(counts.items()):
        for d,n in sorted(table.items()):
            if d:
                print(f'{creature:08x}\t{d:08x}\t{n}\t{sum(table.values())}')

if __name__=='__main__':
    recover(*map(Path,sys.argv[1:]))
