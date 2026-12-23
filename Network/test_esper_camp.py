"""Esper starter route over real UDP using production camp/NPC placements.

Isolated encounters are weakened for a quick kill; no production stats/stores
are changed. Materials come from actual butchery and the existing supplier.
"""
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
from test_professions import owned as find_owned, execute
from test_gameplay import status_grant, panel_text, until
from test_network import ROOT, SERVER, DAT_DIRECTORY
from prepare_content import prepare

WARDER, CADRE = 0x470015c2, 0x470015bd
BONE, MATERIAL, GLYPH, SWORD = 0x470015b8, 0x47001400, 0x470010a1, 0x470015b7
RECIPE, QUEST = 0x6f001f14, 0x400000d0
VERMIN = str(0x8140000000030b10)

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--later',action='store_true')
    parser.add_argument('--client-data',default=str(DAT_DIRECTORY))
    parser.add_argument('--turn-in-level',type=int,choices=[20])
    args=parser.parse_args()
    patched=not Path(args.client_data).samefile(DAT_DIRECTORY)
    local={0x470010f5:0x470006c7,MATERIAL:0x470006c8,0x47002de8:0x47000cbb,
           SWORD:0x47000b2f,BONE:0x470013fb,GLYPH:0x470010b1,CADRE:0x4700238e,WARDER:0x47002fa9,
           0x470015c0:0x47002f7e,0x470015c6:0x47002fd0,0x470015cc:0x470033cc} if patched else {}
    def owned(p,did):return find_owned(p,local.get(did,did))
    def buy(p,did):
        time.sleep(.4);mark=len(p.events);p.send('use',item=craft.VENDOR,target='0')
        offer=next(o for o in until(p,mark,'shop')['offers'] if o['entity']==did)
        time.sleep(.4);p.send('shop_buy',vendor=craft.VENDOR,offer=offer['id'])
        until(p,mark,'object',lambda e:e.get('entity')==local.get(did,did) and e.get('container')==p.id)
        p.send('shop_close',vendor=craft.VENDOR);time.sleep(1.1)
    def heart(p,mark):
        did=0x6f001b0f if args.later else 0x6f000223
        buff = status_grant(p, mark, did, 15)
        assert buff['duration'] == 10800 and buff['flags'] == 0x42, buff
        base=next(int(e['value']) for e in reversed(p.events) if e.get('event')=='quality'
                  and e['key']==0x100 and e['table']==4 and e.get('id') is None)
        until(p,mark,'quality',lambda e:e['key']==0x107 and e.get('id') is None and int(e['value'])==base+40)
        return buff['cast']
    craft.PORT=port_pair()
    run=ROOT/'Saved/AC2NetworkTests'/('esper-camp-'+uuid.uuid4().hex);run.mkdir(parents=True)
    print(run,flush=True)
    prepare(DAT_DIRECTORY,run/'prepared.tsv')
    rows=[l.split('\t') for l in (run/'prepared.tsv').read_text().splitlines() if l.startswith('8140')]
    warders=[r for r in rows if int(r[1],16)==WARDER];cadres=[r for r in rows if int(r[1],16)==CADRE]
    assert len(warders)==1 and len(cadres)==3,(warders,cadres)
    warder,mob=warders[0],cadres[0]
    referrals=json.loads((ROOT/'AC2E/emulator/content/warder-referrals-v1.json').read_text())['quests']
    contacts={q['recipient']:next(r for r in rows if int(r[1],16)==q['recipient']) for q in referrals}
    content,encounters=craft.fixture(run)
    content.write_text('pyrealium-world-v4\n'+''.join(l+'\t-\n' for l in content.read_text().splitlines()[1:])+''.join('\t'.join(r)+'\n' for r in [warder,*cadres,*contacts.values()]))
    with content.open('a') as f:
        f.write(f'{int(VERMIN):016x}\t47000f7e\t1f0004e0\t02990109\t60\t249\t-44.606205\t1\t0\t0\t0\t-\t-\n')
        for n,entity,visual in [(0,0x4700082c,0x1f00065a),(1,0x4700082d,0x1f00056a)]:
            f.write(f'{0x8140000000030B00+n:016x}\t{entity:08x}\t{visual:08x}\t02990109\t60\t240\t-44.606205\t1\t0\t0\t0\t-\t-\n')
    with encounters.open('a') as f:
        for entity in (0x47000f7e,CADRE):f.write(f'npc\t{entity:08x}\t20\t1\t1500\t3\t300000\t19\t2\n')
    peers=[];server=None
    def start(log):
        s=subprocess.Popen([str(SERVER),'serve','--bind',f'127.0.0.1:{craft.PORT}','--account','local','--data',str(run/'world'),
            '--game-data',str(DAT_DIRECTORY),'--content',str(content),'--encounters',str(encounters),'--initialize-ui','true',
            '--portals','false','--lifestones','false','--test-map-travel','true','--seconds','240'],
            env=dict(os.environ,PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1'),stdout=log,stderr=log,creationflags=0x08000000)
        time.sleep(1);assert s.poll() is None,(run/'server.log').read_text();return s
    def stop():
        if server and server.poll() is None:
            pending=run/'world/stop.pending'
            pending.write_text('stop\n')
            pending.replace(run/'world/stop.request')
            assert server.wait(timeout=30)==0
    def connect(character=None):
        p=craft.Peer();peers.append(p)
        p.send('connect',host='127.0.0.1',port=craft.PORT,account='local',version='7230' if args.later else '7148',
               dat_directory=args.client_data)
        p.wait('characters')
        if character is None:
            p.send('create',name='Esper Apprentice',start_area=0,race=1,sex=4096,physical=[[1,1],[2,1]])
            character=p.wait('created')['character']['id']
        p.id=character;p.send('enter',id=p.id);p.wait('player');p.send('ready')
        p.wait('status',lambda e:e['phase']=='world');until(p,0,'inventory')
        return p
    def leave(p):
        mark=len(p.events);p.send('logout',id=p.id);until(p,mark,'selection');p.close()
    def at(p,row,distance=.5):
        pos=list(map(float,row[4:7]));pos[0]+=distance;cell=int(row[3],16)
        dx,dy=math.floor(pos[0]/160),math.floor(pos[1]/160);pos[0]-=dx*160;pos[1]-=dy*160
        cell=(((cell>>24)+dx)<<24)|((((cell>>16)&255)+dy)<<16)|(int(pos[0]/20)*8+int(pos[1]/20)+1)
        p.send('move',cell=cell,position=pos,heading=0,motion=[0,0,0]);time.sleep(.3)
        obj=until(p,0,'object',lambda e:e['id']==str(int(row[0],16)))
        did=int(row[1],16)
        assert obj['entity']==local.get(did,did),obj
    def use(p,i,target='0'):
        time.sleep(1.6);mark=len(p.events);p.send('use',item=i,target=target);return mark
    def phase(p,mark,value,qid=QUEST):
        event=until(p,mark,'quests',lambda e:any(q['id']==qid and q['phase']==value for q in e['items']))
        return next(q for q in event['items'] if q['id']==qid)
    def peace(p):
        mark=len(p.events);p.send('combat',enabled=False);until(p,mark,'combat',lambda e:not e['enabled'])
    try:
        with (run/'server.log').open('w') as log:
            server=start(log);p=connect();character=p.id
            assert RECIPE not in until(p,0,'craft_registry')['recipes']
            craft.prepare_practice(p);buy(p,0x470010f5);buy(p,MATERIAL)
            _,reply=execute(p,RECIPE,0,{1:owned(p,MATERIAL)[0]['id']});assert reply['error']!=0
            for _ in range(12):
                _,reply=execute(p,0x6f002851,1,{2:owned(p,0x470010f5)[0]['id']})
                if reply['error']==0:break
            assert reply['error']==0;knife=owned(p,0x47002de8)[0]['id']
            craft.at(p,60,248)
            until(p,0,'object',lambda e:e['id']==VERMIN)
            mark=len(p.events);p.send('attack',id=VERMIN)
            until(p,mark,'quality',lambda e:e.get('id')==VERMIN and e['key']==0x102 and e['value']==0);peace(p)
            mark=use(p,knife,VERMIN);until(p,mark,'chat',lambda e:'Gathered ' in str(e))
            before=owned(p,MATERIAL)[0]['quantity'];assert 104<=before<=106,before
            # Allow for delayed delivery past the 1.5s gather cooldown.
            time.sleep(.6)
            mark=use(p,knife,VERMIN);until(p,mark,'chat',lambda e:'already been butchered' in str(e))
            at(p,warder,8);wid=str(int(warder[0],16));mark=use(p,wid);until(p,mark,'chat',lambda e:'four metres' in str(e))
            at(p,warder);mark=len(p.events);p.send('combat',enabled=True);until(p,mark,'combat',lambda e:e['enabled'])
            mark=use(p,wid);until(p,mark,'chat',lambda e:'out of combat' in str(e));peace(p)
            mark=use(p,wid);accepted=phase(p,mark,1)
            assert 86390<=accepted['remaining']<=86400,accepted
            recipes=[0x6f001f0f,0x6f001f13,0x6f001f14]
            for recipe in recipes:
                registry=until(p,mark,'craft_registry',lambda e:recipe in e['recipes'])
                assert any(r['id']==recipe and r['name'] for r in registry['catalog'])
            assert [i for e in p.events[mark:] if e.get('event')=='craft_registry' for i in e['recipes']
                    if 0x6f001f0f<=i<=0x6f001f14]==recipes
            assert owned(p,MATERIAL)[0]['quantity']==before,'NPC must not grant free material'
            mark,reply=execute(p,RECIPE,0,{1:owned(p,MATERIAL)[0]['id']});assert reply['error']==0;phase(p,mark,2)
            assert owned(p,MATERIAL)[0]['quantity']==before-25;sword=owned(p,SWORD)[0]['id']
            mark=len(p.events);p.send('examine',id=sword);panel=until(p,mark,'examination');assert 'Weapon damage: 22' in panel_text(panel) and 'Required level: 6' in panel_text(panel),panel
            leave(p);stop();server=start(log);p=connect(character);restored=phase(p,0,2)
            assert restored['remaining']<accepted['remaining'];assert RECIPE in until(p,0,'craft_registry')['recipes']
            at(p,mob);mid=str(int(mob[0],16));mark=len(p.events);p.send('attack',id=mid)
            until(p,mark,'quality',lambda e:e.get('id')==mid and e['key']==0x102 and e['value']==0);peace(p)
            mark=len(p.events);p.send('open_container',id=mid);corpse=until(p,mark,'container_state',lambda e:e['id']==mid and e['open'])
            bone=until(p,mark,'object',lambda e:e.get('entity')==local.get(BONE,BONE))
            assert len([e for e in p.events[mark:] if e.get('event')=='object' and e.get('entity')==local.get(BONE,BONE)])==1
            mark=len(p.events);p.send('take_item',container=mid,id=bone['id'],**{'from':corpse['items'].index(bone['id'])});phase(p,mark,3)
            until(p,mark,'object',lambda e:e.get('entity')==local.get(BONE,BONE) and e.get('container')==p.id)
            acquired=until(p,mark,'inventory_acquired',lambda e:e['owner']==p.id and e['from']==mid)
            assert acquired['id']==owned(p,BONE)[0]['id']
            leave(p);stop()
            if args.turn_in_level:
                subprocess.run([str(SERVER),'player-state','--data',str(run/'world'),'--account','local',
                    '--character-id',str(character),'--event','x,65193'],check=True,
                    env=dict(os.environ,PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1'),
                    stdout=subprocess.DEVNULL,creationflags=0x08000000)
            server=start(log);p=connect(character);phase(p,0,3)
            level=int(until(p,0,'quality',lambda e:e['key']==0x12e and e['table']==4)['value'])
            if args.turn_in_level:assert level==20
            award=176 if args.turn_in_level else 320
            points=int(until(p,0,'quality',lambda e:e['key']==0x7ac20003)['value'])
            before_xp=int(until(p,0,'quality',lambda e:e['key']==0x12c and e['table']==12)['value'])
            at(p,warder);mark=use(p,owned(p,SWORD)[0]['id'],wid);until(p,mark,'chat',lambda e:'Drudge Cadre Bone' in str(e));assert owned(p,BONE)
            def give(slot):
                time.sleep(1.6); mark=len(p.events)
                p.send('give_item',id=acquired['id'],target=wid,quantity=1,recipient_type=0x2004f,**{'from':slot})
                return mark
            mark=give(acquired['slot']+1)
            until(p,mark,'chat',lambda e:'Drudge Cadre Bone' in str(e))
            assert not owned(p,GLYPH) and owned(p,BONE)
            mark=give(acquired['slot']);finished=phase(p,mark,0)
            assert str(award)+' experience' in finished['journal']['literal']
            until(p,mark,'inventory_acquired',lambda e:e['id']==acquired['id'] and e['owner']==wid)
            referral=phase(p,mark,1,referrals[0]['id'])
            assert 172790<=referral['remaining']<=172800,referral
            until(p,mark,'quality',lambda e:e['key']==0x7ac20003 and int(e['value'])==points+150)
            cast=heart(p,mark)
            assert not finished['expires'] and finished['remaining']==-1
            until(p,mark,'quality',lambda e:e['key']==0x12c and int(e['value'])==before_xp+award)
            until(p,mark,'object',lambda e:e.get('entity')==local.get(GLYPH,GLYPH) and e.get('container')==p.id)
            assert [e['recipe'] for e in p.events[mark:] if e.get('event')=='craft_remove_recipe']==recipes
            assert not owned(p,BONE)
            until(p,mark,'inventory_acquired',lambda e:e['owner']==p.id and e['from']==wid)
            mark=use(p,wid);until(p,mark,'chat');assert len(owned(p,GLYPH))==1
            assert not any(e['event']=='quests' for e in p.events[mark:])
            for index,q in enumerate(referrals):
                row=contacts[q['recipient']];at(p,row);mark=use(p,str(int(row[0],16)));phase(p,mark,0,q['id'])
                if index+1<len(referrals):
                    intro=phase(p,mark,1,referrals[index+1]['id'])
                    assert 172790<=intro['remaining']<=172800,intro
            mark=use(p,str(int(contacts[referrals[-1]['recipient']][0],16)))
            if level<10:until(p,mark,'chat',lambda e:'level 10' in str(e))
            else:phase(p,0,1,0x400000c4)
            _,reply=execute(p,RECIPE,0,{1:owned(p,MATERIAL)[0]['id']});assert reply['error']!=0
            leave(p);stop();server=start(log);p=connect(character);phase(p,0,0)
            assert len(owned(p,GLYPH))==1 and not owned(p,BONE)
            assert int(until(p,0,'quality',lambda e:e['key']==0x12c and e['table']==12)['value'])==before_xp+award
            assert abs(heart(p,0)-cast)<2
            assert int(until(p,0,'quality',lambda e:e['key']==0x7ac20003)['value'])==points+150
            for q in referrals:phase(p,0,0,q['id'])
            assert RECIPE not in until(p,0,'craft_registry')['recipes'];leave(p)
        report={'result':'PASS','level':level,'award':award,'checks':['one production Warder and three captured Cadre placements','vermin butchery yields Bone once per corpse',
            'recipe entitlement, range/combat/wrong item rejection','25 Bone consumed and native weapon inspected','real Cadre kill and one owned quest bone',
            'Sound Heart, XP, glyph, recipe removal and three timed introductions','three server restarts preserve deadline, quest, material and rewards']}
        (run/'result.json').write_text(json.dumps(report,indent=2));print(json.dumps(report));print('Evidence:',run)
    finally:
        for n,p in enumerate(peers):(run/f'peer-{n}.json').write_text(json.dumps(p.events));p.close()
        stop()

if __name__=='__main__':main()
