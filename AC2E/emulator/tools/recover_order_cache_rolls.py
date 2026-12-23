"""Recover Order Cache item finishes from paired CREATE and Examine messages.

Run after recover_order_caches.py with the same corpus and DAT directories.
Only store typed attributes and names resolved from the installed DATs.
"""
import argparse
import collections
import json
import struct
from pathlib import Path

from recover_order_caches import CONTENT, iid, reassemble, templates
from import_audited_population import localized_name
from import_loot_tables import item_signature, Archive

LABELS = {0x8fc39362:'armor', 0x71ef5ccf:'shield', 0x157a4fea:'vigor',
          0x3b4d51ea:'delay', 0x4ed20478:'minimum', 0x416aff79:'spellcraft'}


def observations(corpus, data):
    for stamp in sorted({b['capture'] for b in data['bundles']}):
        wanted = {b['opening']:b for b in data['bundles'] if b['capture']==stamp}
        path = next((corpus/'extracted').rglob(f'*_{stamp}_log.pcap'))
        objects, created, examined = {}, {}, {}
        for i, m in enumerate(reassemble(path.read_bytes(), collections.Counter())):
            if len(examined)==len(objects) and i>max(wanted):
                break
            w = struct.unpack_from(f'<{len(m.data)//4}I', m.data)
            if i in wanted:
                assert w[1]==0x820e005d and w[19]==len(wanted[i]['items'])
                ids = sorted(iid(w,20+2*n) for n in range(w[19]))
                for n, key in enumerate(ids):
                    assert key not in objects
                    objects[key] = i,n
            if len(w)>=5 and w[0]==0x10058 and iid(w,1) in objects:
                created.setdefault(iid(w,1), (i,w))
            if len(w)>=13 and w[1]==0x820a0009 and iid(w,11) in created:
                examined.setdefault(iid(w,11), (i,w))
        assert len(objects)==len(examined)==sum(len(b['items']) for b in wanted.values())
        for key,(opening,slot) in objects.items():
            yield wanted[opening],slot,*created[key],*examined[key]


def panel(z):
    row = {}
    for j in range(1,len(z)-4):
        if z[j]!=0x25000011:
            continue
        k = z[j-1]
        if k in LABELS and z[j+2]==0x40000001:
            row[LABELS[k]] = z[j+5]
        if k==0xa8621b86:
            row['low'],row['high'] = z[j+4],z[j+7]
        if k in (0xd8fc509f,0xa828186c):
            row['slots' if k==0xd8fc509f else 'value'] = z[j+4]
    return row


def check_effects(archive, patched):
    """Check the singleton graphs, including the two different value-row layouts."""
    from import_skill_effects import objects, struct_fields, value_rows, floating
    effects = {
        # singleton: (locale table, type, duration, field 31, level/value pairs)
        0x979:(0x88d,6,0,1,[(0,1),(50,1)]),
        0x9ac:(0x128f if patched else 0x14b2,6,0,1,[(1,1),(50,20)]),
        0x98c:(0x89b,6,15,.1,[(0,-4)]),
        0x9a0:(0x8a5,5,15,.1,[(0,-5)]),
        0x9e7:(0x8cb,9,15,.1,[(0,.9)]),
        0xa00:(0x8df,17,120,1,[(1,5),(5,10)]),
        0xa18:(0x8f7,18,30,1,[(1,5),(10,50)]),
        0xa1c:(0x8fb,10,300,1,[(0,1.5),(100,2)]),
    }
    result=[]
    for key,(table,kind,duration,factor,values) in effects.items():
        raw,graph=objects(archive.read(0x70000000+key))
        w=list(raw)
        fields=struct_fields(w,graph[0][1])
        assert (0x25000000+table) in w and fields[3]==kind and floating(fields[2])==1.0
        # Only the row type code changed. Never rewrite an arbitrary scalar.
        for _,offset in graph:
            if offset+2<len(w) and w[offset+2]==0x1b8d0000:
                w[offset+2]=0x31ed0000
        assert value_rows(w,graph,fields[0])==([(0,duration)] if duration else [])
        assert value_rows(w,graph,fields[31])==[(0,factor)]
        magnitude = 36 if len(fields)==39 else (37 if patched else 38)
        levels=value_rows(w,graph,fields[magnitude])
        assert levels==values
        if key in (0x98c,0x9a0,0x9e7):
            # The outer wrapper is unconditional. Its effect reference is
            # edition-specific but the applied child matches the singleton.
            parent={0x98c:0x987,0x9a0:0x99b,0x9e7:0x9e2}[key]
            u,nodes=objects(archive.read(0x70000000+parent))
            child,=[x for x in u if x>>24==0x6f]
            assert archive.read(child)[4:]==archive.read(0x70000000+key)[4:]
            u=list(u)
            for _,off in nodes:
                if off+2<len(u) and u[off+2]==0x1b8d0000:
                    u[off+2]=0x31ed0000
            assert value_rows(u,nodes,struct_fields(u,nodes[0][1])[31])==[(0,1)]
        # Store the singleton rather than an edition-specific 6F reference.
        result.append(dict(effect=0x70000000+key, seconds=duration,
                           factor=value_rows(w,graph,fields[31])[0][1], levels=levels))
        for effect,stat in [(0x979,0x40262),(0x9ac,0x800002),(0x9e7,0x30129),(0xa1c,0x30107)]:
            if key==effect:
                assert stat in w
    return result


def recover(data, corpus, icefire, legions):
    stock, _, items = templates(legions)
    from import_creature_combat import SKILL_TYPES
    patched, _, other_items=templates(icefire)
    source=patched.portal
    # Verify the four creature profiles used to resolve magic defense.
    for base,other in [(0x817,0x22ea),(0x819,0x22ef),(0x81b,0x22f1),(0x81c,0x22f0)]:
        a,b=items[0x47000000+base],other_items[0x47000000+other]
        assert a['name']==b['name']
        assert 0x1e7 in [a['props'].get(k) for k in SKILL_TYPES]
        assert 0x730 in [b['props'].get(k) for k in SKILL_TYPES]
    effects=check_effects(stock.portal,False)
    assert effects==check_effects(source,True)
    locales = [Archive(path/'local_English.dat') for path in (icefire,legions)]
    pairs = {a:(b,y) for a,b,x,y in data['items']}
    rows = []
    for bundle,slot,index,w,examine,z in observations(corpus,data):
        did = bundle['items'][slot]
        entity,visual = pairs[did]
        assert entity in w and visual==w[4]
        row = dict(opening=bundle['opening'], slot=slot, create=index, examine=examine, definition=did)
        row.update(panel(z))
        assert row['value']>0 and bundle['gold'][slot] in (0,row['value'])
        if did!=0x47000f1f:
            sig = item_signature(stock.portal,did,include_implement=True)
            assert sig==item_signature(source,entity,include_implement=True)
            row['mask'] = sig[0] or 0
            row['implement'] = sig[-1] or 0
        base = items[did]['name'] if did!=0x47000f1f else 'Potion'
        if 0x7556141b in w:
            def part(tag):
                j = w.index(tag,w.index(0x7556141b))
                assert w[j+1]==9
                key,table = w[j+2:j+4]
                return table,localized_name(locales[0],dict(table=table,key=key))
            _,label = part(0x9d066c50)
            assert label==base,(label,base)
            prefix,pre = part(0xa14a2800)
            suffix,post = part(0xa13e9d40)
            for tag,table,text in [(0xa14a2800,prefix,pre),(0xa13e9d40,suffix,post)]:
                if table:
                    key = w[w.index(tag)+2]
                    # Preservation uses different locales on singleton 700009ac.
                    other = 0x250014b2 if table==0x2500128f else table
                    assert localized_name(locales[1],dict(table=other,key=key))==text
                    if tag==0xa14a2800:
                        row['prefix_key'] = key
                    else:
                        row['suffix'] = table
                        assert post!='-' and table in z
            base = ' '.join(p for p in (pre,base,post) if p!='-')
        row['name'] = base
        rows.append(row)
    assert len(rows)==len({r['create'] for r in rows})==66
    return effects,sorted(rows,key=lambda r:(r['opening'],r['slot']))


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('corpus','icefire','legions'):
        p.add_argument(arg,type=Path)
    p.add_argument('--output',type=Path,default=CONTENT)
    args=p.parse_args()
    data=json.loads((args.output/'order-caches-v1.json').read_bytes())
    effects,rolls=recover(data,args.corpus,args.icefire,args.legions)
    (args.output/'order-cache-effects-v1.json').write_text(
        '[\n  '+',\n  '.join(map(json.dumps,effects))+'\n]\n',encoding='utf8',newline='\n')
    text='[\n  '+',\n  '.join(map(json.dumps,rolls))+'\n]\n'
    (args.output/'order-cache-rolls-v1.json').write_text(text,encoding='utf8',newline='\n')
