"""Rebuild Order Cache evidence from AC2's two DAT editions and the local packet audits.

Run from the repository root with the patched Icefire and stock Legions folders.
The audit-final and loot-audit-v2 directories must refer to the same extracted corpus.
"""
import argparse
import collections
import json
from pathlib import Path
import struct

from capture_packets import reassemble
from import_loot_tables import templates

CONTENT = Path(__file__).resolve().parents[1] / 'content'
SITES = {0x05f9012f: 0x10, 0x07f30140: 0x21, 0x7cb9013b: 0x22,
         0x858d012a: 0x23, 0x70970119: 0x24, 0x9ab5012a: 0x25}
# Multiple editions can contain the same localized name and equipment masks.
# The 10-quality template is distinct from the level-one and 20-quality variants.
REVIEW = {0x0df6:0x100a, 0x1db9:0x0f15, 0x207f:0x10bd, 0x2092:0x0fec,
          0x2108:0x0f2d, 0x2142:0x0f10, 0x214c:0x0f1a, 0x2151:0x0f0f}

def iid(w, index):
    return w[index] | w[index+1] << 32

def openings(path, children, boxes):
    """Use the actual OpenContainerDone IID list, never proximity in time."""
    opened = {}
    prior = last = None
    sales = {}
    for index, message in enumerate(reassemble(path.read_bytes(), collections.Counter())):
        b = message.data
        if len(b) < 8:
            continue
        op, function = struct.unpack_from('<II', b)
        if len(b)>=12 and op == 0x10069 and function == 0xc1c:
            now = struct.unpack_from('<I', b, 8)[0]
            last = (index, now-prior) if prior is not None else None
            prior = now
        if function not in (0x820e005d, 0x820e0058, 0x820e006a):
            continue
        w = struct.unpack_from(f'<{len(b)//4}I', b)
        if function == 0x820e005d and len(w)>=24 and iid(w,-2) in boxes and w[18]==0xffff003b:
            n = w[19]
            if n==0 or n>32 or len(w)!=24+2*n:
                continue
            ids = [iid(w,20+2*i) for i in range(n)]
            assert len(set(ids)) == n and all(children[k]['container']==f'{iid(w,-2):016x}' for k in ids)
            # Keep CREATE order in the local container, preserving repeated definitions.
            opened[iid(w,-2)] = (index,sorted(ids),{})
        if function == 0x820e0058 and len(w)>=6 and last and last[0]==index-1 and last[1]>0:
            sales[iid(w,4)] = last[1]
        if function == 0x820e006a and len(w)>34 and 35+2*w[34]<=len(w) and w[10]==0x1b590000 and iid(w,20) in opened:
            _, ids, prices = opened[iid(w,20)]
            taken = [iid(w,35+2*i) for i in range(w[34])]
            if taken and len(set(taken))==len(taken) and all(k in ids and k in sales for k in taken) and sum(sales[k] for k in taken)==w[16]:
                prices.update({k:sales[k] for k in taken})
        # Return a reference to the price dictionary, filled only by a validated reply.
        if function == 0x820e005d and iid(w,-2) in opened and opened[iid(w,-2)][0]==index:
            yield boxes[iid(w,-2)], opened[iid(w,-2)]

def armor(mask):
    # Body locations and the shield slot. A two-handed weapon (C0) is not a shield.
    return mask is not None and (0 < mask < 0x40 or mask == 0x80)


def armor_counts(corpus, source):
    """Use only composition from the recorded sister armor hoard, never its items."""
    row, = [row for row in json.loads((corpus/'audit-final/summary.json').read_bytes())['sources']
            if any(p.endswith('_1485500185_log.pcap') for p in row['paths'])]
    path=next(corpus/'extracted'/p for p in row['paths'] if p.endswith('_1485500185_log.pcap'))
    objects=json.loads((corpus/'loot-audit-v2'/(row['sha256']+'.json')).read_bytes())['objects']
    boxes={int(o['source_iid'],16):1014 for o in objects if o['position']
           and source.get(o['entity'],{}).get('props',{}).get(0x4100001e)==1014}
    children={int(o['source_iid'],16):o for o in objects if o['container'] and int(o['container'],16) in boxes}
    rows=[]
    for _,(index,ids,_) in openings(path,children,boxes):
        items=[source[children[i]['entity']] for i in ids]
        assert items[0]['name'].startswith('Linvak ') and items[0]['name'].endswith(' Scroll')
        count=sum(armor(item['signature'][0]) for item in items[1:])
        assert len(ids)//2 < count < len(ids)
        rows.append([index,len(ids),count])
    assert len(rows)==9
    return rows


def recover(corpus, icefire, legions):
    ice, _, source = templates(icefire)
    stock, _, dest = templates(legions)
    names = collections.defaultdict(list)
    for did,r in dest.items():
        if r['signature'] is not None:
            names[r['name'],r['signature']].append(did)
    def resolve(did):
        r=source.get(did)
        # The name has three substitutions, excluded by the generic importer.
        # All qualities except the resource id and icon must match, as must
        # the parent entity, physical record and visual.
        if did==0x470011b4:
            stock_id=0x47000f1f
            a=ice.portal.read(0x810011b4)
            b=stock.portal.read(0x81000f1f)
            assert a[:4]+a[8:284]+a[288:]==b[:4]+b[8:284]+b[288:]
            assert ice.portal.read(did)[8:]==stock.portal.read(stock_id)[8:]
            assert ice.portal.read(0x4700030d)==stock.portal.read(0x4700030d)
            assert ice.visual(did)==stock.visual(stock_id)==0x1f00002c
            return stock_id
        if not r:
            return None
        candidates=names[r['name'],r['signature']]
        if did==0x47001de3:
            # Three quality-10 Mundane Celestrums share the name and icon art.
            # Compare the actual geometry, ignoring the remapped mesh and material IDs.
            def geometry(profile, visual):
                model=struct.unpack_from('<I',profile.portal.read(visual),41*4)[0]
                mesh=struct.unpack_from('<I',profile.portal.read(model),12)[0]
                data=profile.portal.read(mesh)
                assert model>>24==4 and mesh>>24==6 and len(data)>20
                return data[4:12]+data[20:]
            wanted=geometry(ice,r['visual'])
            candidates=[c for c in candidates if geometry(stock,dest[c]['visual'])==wanted]
            assert candidates==[0x47003791]
        if len(candidates)==1:
            return candidates[0]
        if (did&65535) not in REVIEW:
            return None
        chosen=0x47000000+REVIEW[did&65535]
        assert chosen in candidates
        def desc(p,d):
            return p.portal.read(0x81000000+(d&65535))[28:36]
        assert desc(stock,chosen)==desc(ice,did)==struct.pack('<II',0x4100034b,10)
        return chosen

    # Only static placements with a matching OpenOnUnlock lock and generator in both profiles.
    by_cell={}
    tables={}
    seen=set()
    used={}
    bundles=[]
    for row in json.loads((corpus/'audit-final/summary.json').read_bytes())['sources']:
        if not row['observations']:
            continue
        audit=json.loads((corpus/'audit-final'/(row['sha256']+'.json')).read_bytes())
        boxes={}
        for o in audit['actors']:
            if o['visual'] != 0x1f000862 or o['cell'] not in SITES:
                continue
            a=source[o['entity']]
            if a['props'].get(0x41000142)!=0x40000044:
                continue
            gp=a['props'][0x4100001e]
            stock_id,=[d for d,r in dest.items() if r['props'].get(0x4100001e)==gp and r['props'].get(0x41000142)==0x40000044]
            assert dest[stock_id]['name']==a['name']=='Order Cache'
            tables[gp]=[stock_id,o['entity'],dest[stock_id]['props'][0x41000143][1],a['props'][0x41000143][1]]
            cell=o['cell']
            if cell in by_cell:
                assert by_cell[cell][0]==gp
            by_cell[cell]=(gp,o)
            boxes[int(o['source_iid'],16)]=gp
        if not boxes:
            continue
        log=json.loads((corpus/'loot-audit-v2'/(row['sha256']+'.json')).read_bytes())
        children={int(x['source_iid'],16):x for x in log['objects'] if x['container'] and int(x['container'],16) in boxes}
        if not children:
            continue
        path=corpus/'extracted'/row['paths'][0]
        stamp=int(path.stem.split('_')[-2])
        for gp,(index,ids,sales) in list(openings(path,children,boxes)):
            assert (stamp,index) not in seen
            seen.add((stamp,index))
            mapped=[]
            for k in ids:
                x=children[k]
                did=x['entity']
                stock_id=resolve(did)
                if stock_id is None or x['quantity'] not in (1,None) or ice.visual(did)!=x['visual']:
                    print('Withheld entire bundle',stamp,index,hex(did))
                    break
                mapped.append([stock_id,did,stock.visual(stock_id),x['visual']])
            else:
                used.update({a[0]:a for a in mapped})
                bundles.append(dict(profile=gp,capture=stamp,opening=index,items=[a[0] for a in mapped],
                                    gold=[sales.get(k,0) for k in ids]))
    assert by_cell.keys()==SITES.keys()
    result=dict(sites=[],items=sorted(used.values()),bundles=sorted(bundles,key=lambda b:(b['profile'],b['capture'],b['opening'])))
    # These sets select only items already observed in an Order Cache. Each
    # captured occurrence supplies one ticket, including repeated definitions.
    result['armor']=[]
    result['trinkets']=[]
    for did,patched,_,_ in result['items']:
        if did==0x47000f1f:
            result['trinkets'].append(did)
            continue
        mask=dest[did]['signature'][0]
        assert mask==source[patched]['signature'][0]
        if armor(mask):
            result['armor'].append(did)
        elif mask in (0x300,0x400):
            result['trinkets'].append(did)
    result['armor_samples']=armor_counts(corpus,source)
    tsv=['pyrealium-world-v4','# Order Cache locations. See recover_order_caches.py for profile and capture checks.']
    for cell,no in SITES.items():
        gp,o=by_cell[cell]
        did,patched,table,local=tables[gp]
        instance=0x8140d50100000000+no
        result['sites'].append([instance,gp,did,patched,table,local])
        tsv.append('\t'.join([f'{instance:016x}',f'{did:08x}','1f000dd5',f'{cell:08x}',
                              *(f'{v:.9g}' for v in o['position']+o['orientation']),'-','Order Cache']))
    print('Verified',len(result['sites']),'locations,',len(used),'item pairs and',len(bundles),'of',len(seen),'bundles')
    return result,tsv

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('icefire',type=Path)
    p.add_argument('legions',type=Path)
    p.add_argument('--corpus',type=Path,default=Path('Saved/PacketCorpus'))
    p.add_argument('--output',type=Path,default=CONTENT)
    args=p.parse_args()
    data,rows=recover(args.corpus,args.icefire,args.legions)
    text='{\n'+',\n'.join('  "'+k+'": [\n    '+',\n    '.join(map(json.dumps,v))+'\n  ]' for k,v in data.items())+'\n}\n'
    (args.output/'order-caches-v1.json').write_text(text,encoding='utf8',newline='\n')
    (args.output/'order-caches-v1.tsv').write_text('\n'.join(rows)+'\n',encoding='utf8',newline='\n')
