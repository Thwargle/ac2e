"""Isolated native UDP checks. Use real DATs, production placements and fresh stores.
Test travel shortens walks. Only XP and encounter difficulty are fixtures.
"""
from test_professions import execute
import argparse
from pathlib import Path
from test_expansion_characters import port_pair
import json
import math
import os
import subprocess
import time
import uuid
import test_crafting as craft
from test_professions import owned
from test_gameplay import status_grant, until, panel_text
from test_network import ROOT, SERVER, DAT_DIRECTORY
from prepare_content import prepare

SCOUT, BANDIT, CAPTAIN = 0x470015cc, 0x470015be, 0x470015c8
NOTEBOOK, QUEST, REFERRAL = 0x470015b1, 0x400000c4, 0x400000c5
REWARDS = (0x4700156d, 0x470010b9, 0x470010a2)

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--later',action='store_true')
    parser.add_argument('--client-data',default=str(DAT_DIRECTORY))
    parser.add_argument('--route',choices=['raid','fort','vault','library','party','returns','cache21','cache22','cache23','cache24','cache25'],required=True)
    parser.add_argument('--opening',type=int,help='Replay a specific Low opening with cache21 and Take All')
    parser.add_argument('--mix',action='store_true',help='Verify a recombined Standard sale or Weapons pickup')
    args=parser.parse_args()
    if args.mix and (args.route not in ('cache21','cache22') or args.opening is not None):
        parser.error('--mix requires cache21 or cache22 and no --opening')
    patched=not Path(args.client_data).samefile(DAT_DIRECTORY)
    local={NOTEBOOK:0x47001b8d, REWARDS[0]:0x4700111c, REWARDS[1]:0x470010b7, REWARDS[2]:0x470010bc,
           SCOUT:0x470033cc, BANDIT:0x470023b9, CAPTAIN:0x470033c8} if patched else {}
    if patched:
        local.update({0x47000000+d:0x47000000+v for d,v in (
            (0x079a,0x1bff),(0x1552,0x0f58),(0x156d,0x111c),(0x15d0,0x239b),(0x15d2,0x080e),
            (0xff9,0x1c32),(0x1006,0xdf4),(0x10d3,0x10a4),(0x1008,0xded),(0x100a,0xdf6),
            (0x088a,0x332b),(0x127e,0x22b4),(0x109d,0x0620),(0x11b8,0x0621),(0x15ca,0x33ca),(0x15c0,0x2f7e),(0x15c6,0x2fd0),(0x15d1,0x2335),
            (0x15e5,0x23b8),(0x15d5,0xf4b),(0x15e1,0x14a7),(0x15b9,0x1337),
            (0x15d9,0xb22),(0x15dd,0xb23),(0x15db,0xb24),(0x15d4,0xb25),
            (0x15ee,0x1b8a),(0x15e2,0x1b8c),(0x15e3,0x1b8f),(0x15e4,0x1b91),
            (0x156c,0x111a),(0x10a7,0x10af),(0x10bb,0x10b0),(0x15c2,0x2fa9),
            (0x15bd,0x238e),(0x15b8,0x13fb),(0x10a1,0x10b1),(0x7a1,0x2397),
            (0x15bc,0x238d),(0x15bb,0x238b),(0x15d3,0x238c))})
    caches=json.loads((ROOT/'AC2E/emulator/content/order-caches-v1.json').read_bytes())
    if patched:
        local.update({d:v for _,_,d,v,_,_ in caches['sites']})
        local.update({d:v for d,v,_,_ in caches['items']})
    seed={'raid':'11536','cache21':'251139','cache22':'106991268'}.get(args.route,'61')
    if args.mix:
        seed='76' if args.route=='cache21' else '7'
    if args.opening is not None:
        standard=[b for b in caches['bundles'] if b['profile']==(1013 if args.route=='cache22' else 1008)]
        if args.route not in ('cache21','cache22') or args.opening not in {b['opening'] for b in standard}:
            parser.error('Choose an opening matching this cache.')
        # Each seed draws one archived opening's row for every slot in its size group.
        picks=[106991268] if args.route=='cache22' else [18532,164932,16842,114329,141660,5056,251139,337,18524,1571,11536]
        assert len(picks)==len(standard)
        seed=str(next(n for n,b in zip(picks,standard) if b['opening']==args.opening))
    routes={int(l.split('\t')[0],16):l.split('\t') for l in
            (ROOT/'AC2E/emulator/content/portal-routes.tsv').read_text().splitlines() if l.startswith('8140')}
    craft.PORT=port_pair()
    run = ROOT/'Saved/AC2NetworkTests'/('missions-'+args.route+'-'+uuid.uuid4().hex)
    run.mkdir(parents=True)
    print(run,flush=True)
    prepare(DAT_DIRECTORY, run/'prepared.tsv')
    rows = [l.split('\t') for l in (run/'prepared.tsv').read_text().splitlines() if l.startswith('8140')]
    evidence = json.loads((ROOT/'AC2E/emulator/content/warder-notebook-v1.json').read_text())
    contacts = {int(p['row'].split('\t')[1],16):p['row'].split('\t') for p in evidence['placements']}
    for row in contacts.values(): assert row in rows, row
    def one(d,block=None):
        return next(r for r in rows if int(r[1],16)==d and (not block or r[3].startswith(block)))
    for d,block in [(0x088a,None),(0x127e,'9683'),(0x15c0,None),(0x15c6,None),(0x15c2,None),(0x15ca,None),(0x15bd,'67aa'),
                    (0x15e5,'9a98'),(0x7a1,'01af')]:
        contacts[0x47000000+d]=one(0x47000000+d,block)
    for row in rows:
        if row[0].startswith(('8140d501','8140d970000001','8140d980000001')) or row[0] in ('81409716421427a3','8140d42ccf270c40','8140a0b0f886ea41','8140fc1000aea451','8140e8f462e0303f','8140fa3d4b34de61'):
            contacts[int(row[0],16)]=row
    excavation=[r for r in rows if r[3].startswith('05f9') and int(r[1],16) in (0x470015bc,0x470015bb,0x470015d3)]
    content, encounters = craft.fixture(run)
    content.write_text('pyrealium-world-v4\n'+''.join(l+'\t-\n' for l in content.read_text().splitlines()[1:])
                       +''.join('\t'.join(r)+'\n' for r in [*contacts.values(),*excavation]))
    # Test movement goes directly to the recorded home. An aggroed mob
    # can move off that point while the client finishes loading the room.
    encounters.write_text(encounters.read_text().replace('player\t20\t2\t1000\t3','player\t20\t2\t1000\t12'))
    with encounters.open('a') as out:
        for d in (0x127e,0x15be,0x15d0,0x15d2,0x15d1,0x15e5,0x7a1,0x15bd,0x15bc,0x15bb,0x15d3):
            out.write(f'npc\t4700{d:04x}\t20\t1\t1500\t3\t300000\t31\t2\n')
    peers, server = [], None
    def start(log):
        # Use only this boot's output. Large concurrent DAT loads can take
        # longer than the old sleep and the first UDP datagram then gets lost.
        log.flush()
        offset=(run/'server.log').stat().st_size
        s=subprocess.Popen([str(SERVER),'serve','--bind',f'127.0.0.1:{craft.PORT}','--account','local','--data',str(run/'world'),
            '--game-data',str(DAT_DIRECTORY),'--content',str(content),'--encounters',str(encounters),'--initialize-ui','true',
            '--portals','true','--lifestones','false','--test-map-travel','true','--seconds','240'],
            env=dict(os.environ,AC2_TEST_LOOT_SEED=seed,PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1'),stdout=log,stderr=log,creationflags=0x08000000)
        ready=f'Listening on 127.0.0.1:{craft.PORT} and '.encode()
        deadline=time.monotonic()+45
        while s.poll() is None and time.monotonic()<deadline:
            if ready in (run/'server.log').read_bytes()[offset:]:
                return s
            time.sleep(.1)
        if s.poll() is None:
            s.terminate()
            s.wait(timeout=10)
        raise AssertionError((run/'server.log').read_bytes()[offset:].decode(errors='replace'))
    def stop():
        if server and server.poll() is None:
            pending=run/'world/stop.pending'
            pending.write_text('stop\n')
            pending.replace(run/'world/stop.request')
            assert server.wait(timeout=30)==0
    def connect(character=None,name='Notebook Apprentice'):
        p=craft.Peer();peers.append(p)
        p.send('connect',host='127.0.0.1',port=craft.PORT,account='local',version='7230' if args.later else '7148',
               dat_directory=args.client_data)
        p.wait('characters')
        if character is None:
            p.send('create',name=name,start_area=0,race=1,sex=4096,physical=[[1,1],[2,1]])
            character=p.wait('created')['character']['id']
        p.id=character;p.send('enter',id=p.id);p.wait('player');p.send('ready')
        p.wait('status',lambda e:e['phase']=='world');until(p,0,'inventory')
        return p
    def leave(p):
        mark=len(p.events);p.send('logout',id=p.id);until(p,mark,'selection');p.close()
    def at(p,entity,distance=.5):
        row=entity if isinstance(entity,list) else contacts[entity];entity=int(row[1],16);pos=list(map(float,row[4:7]));pos[0]+=distance;cell=int(row[3],16)
        if cell&65535<256:
            dx,dy=math.floor(pos[0]/160),math.floor(pos[1]/160);pos[0]-=dx*160;pos[1]-=dy*160
            cell=(((cell>>24)+dx)<<24)|((((cell>>16)&255)+dy)<<16)|(int(pos[0]/20)*8+int(pos[1]/20)+1)
        p.send('move',cell=cell,position=pos,heading=0,motion=[0,0,0]);time.sleep(.3)
        iid=str(int(row[0],16))
        obj=until(p,0,'object',lambda e:e['id']==iid)
        if entity in (0x47001451,0x4700079d):
            expected = {0x47001451:0x47001154,0x4700079d:0x4700114c}[entity] if patched else entity
            assert obj['entity']==expected and obj['visual']['did']==0x1f00031e,obj
        elif entity!=0x4700084d: assert obj['entity']==local.get(entity,entity),obj
        return iid
    def use(p,i,target='0'):
        time.sleep(1.6);mark=len(p.events);p.send('use',item=i,target=target);return mark
    def phase(p,mark,value,qid=QUEST):
        event=until(p,mark,'quests',lambda e:any(q['id']==qid and q['phase']==value for q in e['items']))
        return next(q for q in event['items'] if q['id']==qid)
    def xp(p):
        return int(next(e['value'] for e in reversed(p.events) if e.get('event')=='quality' and e.get('id') is None and e['key']==0x12c))
    def check(m,q,stage):
        x=phase(p,m,stage,q)
        print(f'{q:x} {stage}',flush=True)
        if stage==0:
            cooldown=259200 if q==0x4000002b else 72000
            assert cooldown-int(time.time()-x['done'])-2<=x['retry']<=cooldown,x
        return x
    def get(d):return owned(p,local.get(d,d))
    def take(d,mark):
        return until(p,mark,'object',lambda e:e.get('entity')==local.get(d,d) and e.get('container')==p.id)
    def talk(who):return use(p,at(p,who))
    def offer(who,d):
        iid=at(p,who)
        item=get(d)[0]['id']
        receipt=next(e for e in reversed(p.events) if e['event']=='inventory_acquired' and e['id']==item and e['owner']==p.id)
        time.sleep(1.6);mark=len(p.events)
        p.send('give_item',id=item,target=iid,quantity=1,recipient_type=0x2004f,**{'from':receipt['slot']})
        return mark
    def unlock(target,defn):
        iid=at(p,target)
        return use(p,get(defn)[0]['id'],iid)
    def inspect(iid,record):
        time.sleep(.17)  # Observe the server's 100 ms Examine cooldown.
        k=len(p.events)
        p.send('examine',id=iid)
        panel=until(p,k,'examination',lambda e:e['id']==iid)
        body=panel_text(panel)
        assert record['name'] in body,(record,body)
        for field,label in [('value','Value'),('minimum','Minimum level'),('armor','Armor rating'),
                            ('shield','Shield rating'),('vigor','Vigor cost'),('delay','Combat delay'),
                            ('spellcraft','Spellcraft'),('slots','Available enchantment slots')]:
            if field in record:
                assert f"{label}: {record[field]}" in body,(record,body)
        detail={110020:'Preservation: +4 magic defense while worn.',
                113507:'recover 9 health per second for 120 seconds',
                113815:'recover 50 vigor per second for 30 seconds',
                113940:'increase vigor regeneration by 94.5% for 300 seconds'}.get(record['create'])
        if detail:
            assert detail in body,(record,body)
        if 'low' in record:
            assert f"Damage: {record['low']} - {record['high']}" in body,(record,body)
    def portal(target,cell):
        time.sleep(3.6);m=talk(target)
        exits={0x8140d50100000027:'Exit to Surface from Warder Cache',
               0x8140d42ccf270c40:'Exit to the Isle of Tears',0x8140d5010000000b:'Surface Exit'}
        if target in exits:
            obj=next(e for e in reversed(p.events) if e['event']=='object' and e['id']==str(target))
            assert obj['name']['literal']==exits[target],obj
        until(p,m,'portal_space',lambda e:e['active'],timeout=22)
        if target==0x8140fc1000aea451:
            scene,=until(p,m,'story_scenes')['scenes']
            assert scene['id']==0x4000000b and scene['act']==0x40000005 and scene['playable'],scene
            fs=scene['frames']
            assert [f['tracks'] for f in fs]==[5,17,1,17,1,17,1,1,17,17,16,17,16,17,1]
            assert fs[0]['voice']==(0x2c00018b if patched else 0x2c000168),fs[0]
            assert fs[0]['video']==(0x410049e6 if patched else 0x4100497d),fs[0]
            assert all(f['text'].get('resolved') or f['text'].get('literal') for f in fs if f['tracks']&16),fs
            p.send('story_scene_complete',id=scene['id'])
        until(p,m,'portal_space',lambda e:not e['active'])
        landed=until(p,m,'position',lambda e:e['id']==p.id and e['cell']==cell)
        row=routes[target]
        assert math.dist(landed['position'],list(map(float,row[7:10])))<.003,landed
        assert round(landed['heading']*255/360)%255==int(row[10])%255 and landed['contact'],landed
        p.send('ready');time.sleep(.5)
        print('arrival',hex(cell),flush=True)
    def defeat(who,drop=None):
        mid=at(p,who);m=len(p.events);p.send('attack',id=mid)
        until(p,m,'quality',lambda e:e.get('id')==mid and e['key']==0x102 and e['value']==0)
        mark=len(p.events);p.send('combat',enabled=False);until(p,mark,'combat',lambda e:not e['enabled'])
        if drop:
            mark=len(p.events);p.send('open_container',id=mid)
            corpse=until(p,mark,'container_state',lambda e:e['id']==mid and e['open'])
            time.sleep(.3)
            obj=next((e for e in p.events[mark:] if e.get('event')=='object' and e.get('entity')==local.get(drop,drop) and e.get('id') in corpse['items']),None)
            if not obj:return None
            p.send('take_item',container=mid,id=obj['id'],**{'from':corpse['items'].index(obj['id'])})
            take(drop,mark)
        return m
    def recover_potion():
        m=talk(base+6);until(p,m,'chat',lambda e:'Key' in str(e))
        m=unlock(base+6,0x470015e2);until(p,m,'chat',lambda e:'unlocked' in str(e))
        m=talk(base+6)
        chest=until(p,m,'container_state',lambda e:e['open'] and e['id']==str(base+6))
        potion,=chest['items']
        p.send('take_item',container=str(base+6),id=potion,**{'from':0})
        check(m,raid,4);take(0x470015e3,m)
    def restart():
        nonlocal server,p
        leave(p);stop();server=start(log);p=connect(character)
    base=0x8140d50100000000
    crag,fort,raid,seek,book,vault=0x400000d3,0x400000d4,0x400000c6,0x400000cd,0x400000d5,0x40000038
    try:
        with (run/'server.log').open('w') as log:
            server=start(log);p=connect();character=p.id
            leave(p)
            player_ids=[character]
            if args.route=='party':
                fellow=connect(name='Notebook Fellow');partner=fellow.id;leave(fellow)
                distant=connect(name='Far Warder');remote=distant.id;leave(distant)
                player_ids.extend([partner,remote])
            stop()
            for player_id in player_ids:
                subprocess.run([str(SERVER),'player-state','--account','local','--data',str(run/'world'),
                    '--character-id',player_id,'--event','x,100000'],check=True,stdout=log,stderr=log,creationflags=0x08000000)
            server=start(log);p=connect(character)
            if args.route=='party':
                q=connect(partner)
                p.send('fellowship',action='create',name='Warder Test')
                p.wait('fellowship')
                m=len(q.events);p.send('fellowship',action='invite',id=q.id)
                until(q,m,'fellowship_invitation')
                q.send('fellowship',action='accept',id=p.id)
                for client in (p,q):
                    until(client,0,'fellowship',lambda e:len(e['members'])==2)
                    phase(client,use(client,at(client,SCOUT)),1)
                distant=connect(remote)
                m=len(distant.events)
                p.send('fellowship',action='invite',id=distant.id)
                until(distant,m,'fellowship_invitation')
                distant.send('fellowship',action='accept',id=p.id)
                until(distant,m,'fellowship',lambda e:len(e['members'])==3)
                phase(distant,use(distant,at(distant,SCOUT)),1)
                at(distant,BANDIT,65)
                far_mark=len(distant.events)
                at(q,BANDIT,61)
                k=len(q.events)
                check(defeat(BANDIT,NOTEBOOK),QUEST,3)
                phase(q,k,2)
                assert not owned(q,local.get(NOTEBOOK,NOTEBOOK))
                at(q,SCOUT,2)
                k=len(q.events);previous=xp(q)
                # Talking with the notebook and explicitly giving it must both share.
                check(talk(SCOUT) if patched else offer(SCOUT,NOTEBOOK),REFERRAL,1)
                phase(q,k,0)
                pending=phase(q,k,1,0x4000010b)
                assert 3595<=pending['remaining']<=3600 and pending['retry']==0,pending
                assert xp(q)==previous+800
                assert not any(owned(q,local.get(d,d)) for d in REWARDS)
                assert not any(e['event']=='quests' and any(x['id'] in (QUEST,0x4000010b) for x in e['items'])
                               for e in distant.events[far_mark:])
                leave(distant)
                print('shared kill, hand-in, XP and pending Scout reward',flush=True)
                leave(q);restart();q=connect(partner)
                phase(q,0,1,0x4000010b)
                m=use(q,at(q,SCOUT))
                phase(q,m,0,0x4000010b)
                for d in REWARDS:
                    until(q,m,'object',lambda e:e['entity']==local.get(d,d) and e.get('container')==q.id)
                first=[owned(q,local.get(d,d))[0]['id'] for d in REWARDS]
                m=use(q,at(q,SCOUT));until(q,m,'chat')
                assert [[x['id'] for x in owned(q,local.get(d,d))] for d in REWARDS]==[[i] for i in first]
                assert xp(q)==previous+800
                leave(q);restart();q=connect(partner)
                phase(q,0,0,0x4000010b)
                assert [[x['id'] for x in owned(q,local.get(d,d))] for d in REWARDS]==[[i] for i in first]
                assert xp(q)==previous+800
                # Re-form after restarting both clients and follow both sides of
                # 1484775789 / 1484774003 through the book and the separate claim.
                p.send('fellowship',action='create',name='Manuscript Test')
                p.wait('fellowship')
                m=len(q.events);p.send('fellowship',action='invite',id=q.id)
                until(q,m,'fellowship_invitation')
                q.send('fellowship',action='accept',id=p.id)
                for client in (p,q):
                    until(client,0,'fellowship',lambda e:len(e['members'])==2)
                    phase(client,use(client,at(client,CAPTAIN)),1,raid)
                at(q,0x470015e5,2)
                k=len(q.events)
                check(defeat(0x470015e5,0x470015e2),raid,3)
                phase(q,k,2,raid)
                assert not owned(q,local.get(0x470015e2,0x470015e2))
                recover_potion()
                at(q,CAPTAIN,2)
                k=len(q.events)
                check(offer(CAPTAIN,0x470015e3),raid,0)
                phase(q,k,0,raid);phase(q,k,1,seek);phase(q,k,1,0x4000010c)
                phase(q,use(q,at(q,CAPTAIN)),0,0x4000010c)
                dantry,manuscript,sigil=0x470015ca,0x470015ee,0x4700156c
                at(q,dantry,2)
                k=len(q.events)
                check(talk(dantry),book,1)
                phase(q,k,0,seek);phase(q,k,1,book)
                at(q,base+7,2)
                k=len(q.events)
                check(talk(base+7),book,2)
                phase(q,k,2,book)
                assert not owned(q,local.get(manuscript,manuscript))
                at(q,dantry,2)
                k=len(q.events)
                m=offer(dantry,manuscript)
                check(m,book,0);phase(p,m,0,0x4000010d)
                take(sigil,m)
                phase(q,k,1,0x4000010d);phase(q,k,0,book)
                phase(q,k,1,0x400000d6)
                assert not owned(q,local.get(sigil,sigil))
                k=use(q,at(q,dantry))
                phase(q,k,0,0x4000010d)
                until(q,k,'object',lambda e:e['entity']==local.get(sigil,sigil) and e.get('container')==q.id)
                assert len(owned(q,local.get(sigil,sigil)))==len(get(sigil))==1
                print('shared book, one carrier Sigil and one helper claim',flush=True)
                leave(q);before=xp(p);expected=0;last=QUEST
            elif args.route=='returns':
                # Follow the cache room from the far end of Warder's Hideout.
                # Use each alternate exit with a real Use and a scene-ready receipt.
                check(talk(SCOUT),QUEST,1)
                before=xp(p);expected=0;last=QUEST
                for target,cell in [
                    (0x8140d97000000102,0x07f30105),(base+0x26,0x07f3013c),(base+0x27,0x91990017),
                    (0x8140d97000000100,0x91990017),(0x8140d97000000101,0x91990017),
                    (base+0x28,0x76b80027),(base+11,0x62a1002d),
                    (0x8140d98000000102,0x05f90101),(0x8140d98000000100,0x76a80025),
                    (0x8140d98000000101,0x78a5001e)]:
                    portal(target,cell)
            elif args.route.startswith('cache'):
                check(talk(SCOUT),QUEST,1)
                check(defeat(BANDIT,NOTEBOOK),QUEST,3)
                check(offer(SCOUT,NOTEBOOK),REFERRAL,1)
                cache=base+int(args.route[-2:],16)
                profile=next(x[1] for x in caches['sites'] if x[0]==cache)
                m=unlock(cache,REWARDS[0])
                chest=until(p,m,'container_state',lambda e:e['open'] and e['id']==str(cache))
                records=json.loads((ROOT/'AC2E/emulator/content/order-cache-rolls-v1.json').read_bytes())
                definitions=[]; selected={}
                for j,item in enumerate(chest['items']):
                    obj=until(p,m,'object',lambda e:e['id']==item)
                    definitions.append(obj['entity'])
                    choices=[r for r in records if local.get(r['definition'],r['definition'])==obj['entity']
                             and (obj.get('name') or {}).get('literal')==r['name']]
                    assert choices,obj
                    if args.opening is not None or (profile==1013 and not args.mix):
                        choices=[r for r in choices if r['opening']==(args.opening or 174639) and r['slot']==j]
                    elif profile==1013 and args.mix:
                        sources=[(113810,2),(113500,3),(119268,4),(119449,1),(174639,3),(119449,2),(174639,6)]
                        choices=[r for r in choices if (r['opening'],r['slot'])==sources[j]]
                    if len(choices)==1:
                        selected[item]=choices[0]
                if profile==1013 or args.opening is not None:
                    assert len(selected)==len(definitions)
                    for iid,record in selected.items():
                        inspect(iid,record)
                if args.opening is not None:
                    sample=next(b for b in standard if b['opening']==args.opening)
                    assert definitions==[local.get(x,x) for x in sample['items']],definitions
                assert len(set(chest['items']))==len(definitions)
                if profile in (1001,1009,1010):
                    focus={local.get(d,d) for d in caches['armor' if profile==1001 else 'trinkets']}
                    n=sum(d in focus for d in definitions)
                    assert [len(definitions),n] in [r[1:] for r in caches['armor_samples']]
                    assert len(definitions) in {1001:(5,6,7),1009:(7,),1010:(5,)}[profile]
                    assert len(definitions)//2<n<len(definitions)
                    assert set(definitions)<={local.get(d,d) for b in caches['bundles'] for d in b['items']}
                assert not get(REWARDS[0])
                print('cache',profile, list(map(hex,definitions)),flush=True)
                before=xp(p);last=QUEST;expected=0
                if profile in (1008,1013) and args.opening is None and not (profile==1013 and args.mix):
                    sample=next(b for b in caches['bundles'] if b['opening']==(119449 if profile==1008 else 174639))
                    if args.mix:
                        # Seed 76 mixes two rows. The two Stump Drums have different prices.
                        sources={r['opening']:r for r in caches['bundles']}
                        slots=(119767,119767,119767,119562,119562,119767,119562)
                        sample={k:[sources[row][k][j] for j,row in enumerate(slots)] for k in ('items','gold')}
                        assert sample['items'][3:5]==[0x47000eff]*2 and sample['gold'][3:5]==[3,6]
                        assert all(r['items']!=sample['items'] for r in caches['bundles'])
                    assert definitions==[local.get(x,x) for x in sample['items']],definitions
                    p.send('transmute_loot',id=str(cache))
                    result=until(p,m,'inventory_bulk',lambda e:e['transmute'] and e['id']==str(cache))
                    assert result['gold']==sum(sample['gold']) and not result['remaining'],result
                else:
                    p.send('loot',id=str(cache))
                    result=until(p,m,'inventory_bulk',lambda e:not e['transmute'] and e['id']==str(cache))
                    assert len(result['items'])==len(definitions) and not result['remaining'],result
                p.send('close_container',id=str(cache))
                until(p,m,'container_state',lambda e:e['id']==str(cache) and not e['open'])
                m=talk(cache);until(p,m,'chat',lambda e:'Emblem of Order' in str(e))
            elif args.route=='raid':
                check(talk(SCOUT),QUEST,1)
                m=defeat(BANDIT,NOTEBOOK);check(m,QUEST,3)
                check(offer(SCOUT,NOTEBOOK),REFERRAL,1)
                cache=base+16
                m=talk(cache);until(p,m,'chat',lambda e:'Emblem of Order' in str(e))
                m=unlock(cache,REWARDS[1]);until(p,m,'chat',lambda e:'Emblem of Order' in str(e))
                assert get(REWARDS[1])
                m=unlock(cache,REWARDS[0])
                chest=until(p,m,'container_state',lambda e:e['open'] and e['id']==str(cache))
                assert len(set(chest['items']))==5
                for item,d in zip(chest['items'],[0x47000ff9,0x47001006,0x470010d3,0x47001008,0x4700100a]):
                    until(p,m,'object',lambda e:e['id']==item and e['entity']==local.get(d,d))
                assert not get(REWARDS[0])
                p.send('take_item',container=str(cache),id=chest['items'][2],**{'from':2})
                take(0x470010d3,m)
                p.send('transmute_loot',id=str(cache))
                response=until(p,m,'inventory_bulk',lambda e:e['transmute'] and e['id']==str(cache))
                assert response['gold']==33 and len(response['items'])==4 and not response['remaining'],response
                p.send('close_container',id=str(cache))
                until(p,m,'container_state',lambda e:e['id']==str(cache) and not e['open'])
                m=talk(cache);until(p,m,'chat',lambda e:'Emblem of Order' in str(e))
                check(talk(CAPTAIN),raid,1)
                m=defeat(0x470015e5,0x470015e2);check(m,raid,2);check(m,raid,3)
                recover_potion()
                before=xp(p);m=offer(CAPTAIN,0x470015e3);check(m,raid,0);check(m,seek,1)
                take(0x470015e4,m);take(0x470010a7,m)
                restart();check(0,seek,1)
                m=talk(0x470015ca);check(m,seek,0);check(m,book,1)
                m=talk(base+7);check(m,book,2);take(0x470015ee,m)
                m=offer(0x470015ca,0x470015ee);check(m,book,0);check(m,0x4000010d,1)
                phase(p,m,0,0x4000010d);take(0x4700156c,m)
                counselors,head=0x400000d6,0x4000002b
                check(m,counselors,1)
                m=talk(0x4700088a);check(m,counselors,2);check(m,head,1)
                m=defeat(0x4700127e,0x4700109d);check(m,head,2);check(m,head,3)
                restart();check(0,head,3)
                counselor=at(p,0x4700088a)
                head_item=get(0x4700109d)[0]['id']
                slot=until(p,0,'inventory')['items'].index(head_item)
                m=len(p.events)
                p.send('give_item',id=head_item,target=counselor,quantity=1,recipient_type=0x2004f,**{'from':slot})
                until(p,m,'inventory_acquired',lambda e:e['owner']==counselor and e['id']==head_item)
                check(m,head,0);take(0x470011b8,m)
                check(talk(0x470015ca),counselors,0)
                expected=6100+31+13000+5000;last=counselors
            elif args.route=='fort':
                check(talk(0x470015c6),fort,1)
                watch=0x8140e8f462e0303f
                at(p,watch)
                assert not any(e.get('event')=='object' and e.get('id') in [str(base+i) for i in range(17,21)] for e in p.events)
                m=defeat(watch)
                for i in [17,18]:
                    until(p,m,'object',lambda e:e['id']==str(base+i) and e['entity']==local.get(0x470015d2,0x470015d2))
                assert not any(e.get('event')=='object' and e.get('id') in [str(base+19),str(base+20)] for e in p.events[m:])
                m=defeat(0x8140fa3d4b34de61)
                for i in [19,20]:
                    until(p,m,'object',lambda e:e['id']==str(base+i) and e['entity']==local.get(0x470015d2,0x470015d2))
                m=talk(base+5);check(m,fort,2);take(0x470015e1,m)
                m=offer(0x470015c6,0x470015e1);until(p,m,'chat',lambda e:'objective' in str(e))
                portal(base+4,0x00a70102)
                check(defeat(base+12),fort,3)
                portal(0x8140d42ccf270c40,0x80a1001c)
                before=xp(p);m=offer(0x470015c6,0x470015e1);check(m,fort,0);take(0x470010bb,m)
                expected=1700;last=fort
            elif args.route=='vault':
                check(talk(0x470015c2),0x400000d0,1)
                defeat(0x470015bd,0x470015b8)
                m=offer(0x470015c2,0x470015b8);take(0x470010a1,m)
                entrance=0x8140a0b0f886ea41
                check(unlock(entrance,0x470010a1),vault,1)
                portal(entrance,0x01ac019c);portal(base+9,0x01af0132)
                before=xp(p);check(defeat(0x470007a1),vault,0)
                portal(base+10,0x01ad0100)
                portal(0x8140fc1000aea451,0x62a1002d)
                expected=831;last=vault
            else:
                check(talk(0x470015c0),crag,1)
                ids={}
                for n,(mob,defn) in enumerate([(0x15bc,0x15d9),(0x15d3,0x15dd),(0x15bb,0x15db)],1):
                    for row in excavation:
                        if int(row[1],16)==0x47000000+mob and defeat(row,0x47000000+defn) is not None:break
                    else:raise AssertionError('No fragment dropped for '+hex(mob))
                    ids[n]=get(0x47000000+defn)[0]['id']
                check(0,crag,2);restart()
                assert 0x6f001f15 in until(p,0,'craft_registry')['recipes']
                m,reply=execute(p,0x6f001f15,0,ids);assert reply['error']==0,reply
                check(m,crag,3);take(0x470015d4,m)
                check(unlock(base+1,0x470015d4),crag,4)
                portal(base+1,0x05f9014e)
                m=talk(base+3);check(m,crag,5);take(0x470015b9,m)
                portal(0x81409716421427a3,0x78a5001e)
                before=xp(p)
                mark=offer(0x470015c0,0x470015b9)
                check(mark,crag,0)
                flurry=0x6f001a9f if args.later else 0x6f00020b
                grant=status_grant(p,mark,flurry,27)
                assert grant['flags']==0x42 and grant['duration']==10800,grant
                expected=1000;last=crag
            restart();check(0,last,1 if args.route=="returns" else 0)
            if args.route=='library':
                restored=status_grant(p,0,flurry,27)
                assert restored['flags']==0x42 and abs(restored['cast']-grant['cast'])<2,restored
            if args.route.startswith('cache'):
                assert not get(REWARDS[0])
                if args.opening is not None or profile==1013 and args.mix:
                    for old,record in selected.items():
                        dest,={e['id'] for e in peers[1].events if e['event']=='inventory_acquired' and e.get('source_item')==old}
                        inspect(dest,record)
                if not result['transmute']:
                    for d in set(definitions):
                        assert len({x['id'] for x in owned(p,d)})==definitions.count(d),hex(d)
                if args.opening==110012:
                    talisman,=get(0x470010d3)
                    iid=talisman['id']
                    def active(mark):
                        buff = status_grant(p, mark, 0x700009ac, 5009)
                        assert buff['flags']==0xc1 and buff['duration']>1e35,buff
                        return buff['eid']
                    def bonus(expected):
                        time.sleep(.2)
                        start=len(p.events)
                        p.send('examine',id=p.id)
                        text=panel_text(until(p,start,'examination',lambda e:e['id']==p.id))
                        assert ('Preservation: +4 magic defense.' in text)==expected,text
                    bonus(False)
                    mark=use(p,iid)
                    until(p,mark,'inventory_result',lambda e:e.get('equipped')==0x400 and e['id']==iid)
                    active(mark)
                    bonus(True)
                    restart()
                    assert {'id':iid,'slot':0x400} in until(p,0,'inventory')['equipment']
                    eid=active(0)
                    bonus(True)
                    mark=use(p,iid)
                    until(p,mark,'inventory_result',lambda e:e.get('equipped')==0 and e['id']==iid)
                    until(p,mark,'status_effects',lambda e:e.get('remove')==eid)
                    bonus(False)
                    print('Preservation equipped, restored and removed',flush=True)
                # Exercise all three recorded potions after loading the journal.
                effect={113500:(0x70000a00,120),113810:(0x70000a18,30),113934:(0x70000a1c,300)}.get(args.opening)
                if effect:
                    potion,=get(0x47000f1f)
                    mark=use(p,potion['id'])
                    until(p,mark,'inventory_remove',lambda e:e['id']==potion['id'])
                    did,seconds=effect
                    until(p,mark,'status_effects',lambda e:any(x['did']==did and x['duration']==seconds
                           for x in e.get('effects',[])))
                    assert not get(0x47000f1f)
                    print('Consumed one potion',hex(did),seconds,flush=True)
            assert xp(p)==before+expected,(xp(p),before,expected)
            leave(p)
        report={'result':'PASS','route':args.route,'xp_delta':expected}
        if args.mix:report['mix']=True
        if args.opening is not None:report['opening']=args.opening
        (run/'result.json').write_text(json.dumps(report,indent=2));print(json.dumps(report));print(run)
    finally:
        for i,p in enumerate(peers):(run/f'peer-{i}.json').write_text(json.dumps(p.events));p.close()
        stop()

if __name__=='__main__':main()
